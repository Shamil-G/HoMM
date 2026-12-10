//! Боевая система: гексовое поле с препятствиями, отряды, очередь ходов по скорости,
//! атака с контратакой, выстрелы, удача и мораль. Всё случайное идёт через один seed.

pub mod ai;
pub mod damage;
pub mod difficulty;
pub mod hex;
pub mod records;
pub mod rng;
pub mod scenarios;
pub mod search;
pub mod surprise;
pub mod unit;

use hex::{Hex, CELLS};
use rng::Rng;
use surprise::Hit;
use unit::{Side, Stack, Upgrade};

/// Бой, не закончившийся за столько ходов (раунд = один ход любого отряда), считается ничьей.
pub const MAX_ROUNDS: u32 = 2000;

/// Опыт первого уровня (стоимость убитых врагов); каждый следующий шаг вдвое больше предыдущего.
const XP_BASE: u32 = 500;
/// Наибольший уровень отряда.
const MAX_LEVEL: u32 = 10;
/// Когда отряд стороны достигает этого уровня, вся её армия получает +1 к атаке и защите (один раз).
pub const ARMY_LEVEL: u32 = 3;

/// Накопленный опыт, с которого начинается уровень `level` (1, 2, 3, ...): 500, 1500, 3500, ...
pub fn xp_for_level(level: u32) -> u32 {
    XP_BASE * ((1u32 << level.min(MAX_LEVEL)) - 1)
}

/// Множитель выстрела по отряду, обнаружившему разведчика (`Stack::marked`): вдвое, вместо наводки.
const MARKED_PERMILLE: u32 = 2000;

/// Бонус наводки в тысячных по расстоянию до цели 1..=6 клеток (дальше четырёх — только с улучшением дальности).
const SPOT_BONUS: [u32; 6] = [1750, 1500, 1350, 1250, 1150, 1100];

/// Длина хода на шкале времени при скорости 1; ход отряда длится `TURN_TIME / скорость`.
const TURN_TIME: u64 = 1_000_000;
/// Пропуск хода укорачивает ожидание следующего хода на 25 %: он длится 75 % обычного.
const PASS_PERMILLE: u64 = 750;

/// Через сколько времени отряд ходит снова после своего хода (`pass` — если он пропустил ход).
fn turn_interval(s: &Stack, pass: bool) -> u64 {
    let t = TURN_TIME / u64::from(s.kind.speed.max(1));
    if pass {
        t * PASS_PERMILLE / 1000
    } else {
        t
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Outcome {
    Ongoing,
    Winner(Side),
    Draw,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    /// Пропустить ход.
    Pass,
    /// Переместиться на гекс (в пределах скорости).
    Move { to: Hex },
    /// Встать на гекс `from` рядом с целью и ударить отряд `target`.
    Attack { from: Hex, target: usize },
    /// Выстрелить в отряд `target` с места (см. `Battle::can_shoot`), без контратаки.
    Shoot { target: usize },
    /// Выбрать улучшение (0..3) для отряда, получившего уровень (см. `Battle::pending_upgrade`).
    Choose { index: usize },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ActionError {
    BattleOver,
    Unreachable,
    InvalidTarget,
    NotAdjacent,
    /// Нет выстрелов, отряд не стрелок или рядом стоит враг.
    CannotShoot,
    /// Сначала надо выбрать улучшение за уровень.
    ChooseUpgrade,
}

/// Что произошло на поле и стоит показать игроку.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Notice {
    /// Засада раскрыта.
    Revealed(usize),
    /// Отряд деморализован потерями.
    Demoralized(usize),
    /// Отряд получил уровень.
    LevelUp(usize),
    /// Вся армия стороны отряда получила бонус за уровень.
    ArmyBoost(usize),
}

#[derive(Clone)]
pub struct Battle {
    pub stacks: Vec<Stack>,
    pub round: u32,
    rng: Rng,
    actor: Option<usize>,
    extra_turn_used: bool,
    /// Сторона, чьи улучшения выбирает человек (у остальных берётся первое); отряды в очереди ждут выбора.
    manual: Option<Side>,
    pending: Vec<usize>,
    army_boosted: [bool; 2],
    outcome: Outcome,
    /// Непроходимые гексы: на них нельзя стоять и через них нельзя идти.
    obstacles: [bool; CELLS],
    notices: Vec<Notice>,
}

impl Battle {
    pub fn new(stacks: Vec<Stack>, seed: u64) -> Self {
        Self::with_obstacles(stacks, &[], seed)
    }

    pub fn with_obstacles(mut stacks: Vec<Stack>, obstacles: &[Hex], seed: u64) -> Self {
        let mut blocked = [false; CELLS];
        for h in obstacles {
            blocked[h.index()] = true;
        }
        debug_assert!(
            stacks.iter().all(|s| !blocked[s.pos.index()]),
            "отряд стоит на препятствии"
        );
        // Спрятаться можно только вплотную к препятствию.
        for s in &mut stacks {
            if s.hidden && !s.pos.neighbors().iter().any(|n| n.in_bounds() && blocked[n.index()]) {
                s.hidden = false;
            }
        }
        for s in &mut stacks {
            s.ready_at = turn_interval(s, false);
        }
        let mut battle = Battle {
            notices: Vec::new(),
            obstacles: blocked,
            stacks,
            round: 0,
            rng: Rng::new(seed),
            actor: None,
            extra_turn_used: false,
            manual: None,
            pending: Vec::new(),
            army_boosted: [false; 2],
            outcome: Outcome::Ongoing,
        };
        battle.update_outcome();
        battle.advance();
        battle.update_concealment();
        battle
    }

    /// Заменяет генератор случайных чисел: нужен поиску, чтобы разыгрывать один бой по-разному.
    pub fn reseed(&mut self, seed: u64) {
        self.rng = Rng::new(seed);
    }

    pub fn outcome(&self) -> Outcome {
        self.outcome
    }

    /// Отряд, который ходит сейчас.
    pub fn current(&self) -> Option<usize> {
        self.actor
    }

    pub fn is_occupied(&self, hex: Hex) -> bool {
        self.stacks.iter().any(|s| s.is_alive() && s.pos == hex)
    }

    pub fn is_obstacle(&self, hex: Hex) -> bool {
        hex.in_bounds() && self.obstacles[hex.index()]
    }

    /// Может ли отряд выстрелить сейчас: он стрелок, есть выстрелы и рядом нет врага.
    pub fn can_shoot(&self, idx: usize) -> bool {
        let s = &self.stacks[idx];
        s.is_alive()
            && s.shots_left > 0
            && !self
                .stacks
                .iter()
                .any(|e| e.is_alive() && !e.invisible() && e.side != s.side && e.pos.distance(s.pos) == 1)
    }

    /// Живой отряд, стоящий на гексе.
    pub fn stack_at(&self, hex: Hex) -> Option<usize> {
        self.stacks.iter().position(|s| s.is_alive() && s.pos == hex)
    }

    /// Гексы, куда может дойти отряд за ход, включая текущий.
    pub fn reachable(&self, idx: usize) -> Vec<Hex> {
        self.reachable_with(idx, true)
    }

    /// То же, но как видит отряд: спрятанные враги ему не заметны, их гексы кажутся свободными.
    /// Заступить на такой гекс нельзя: засада раскроется, а ход пропадёт (см. `apply`).
    pub fn reachable_as_seen(&self, idx: usize) -> Vec<Hex> {
        self.reachable_with(idx, false)
    }

    /// Виден ли отряд стороне `viewer`: свои видны всегда, чужие — если не в засаде и не скрытый разведчик.
    pub fn is_visible_to(&self, viewer: Side, idx: usize) -> bool {
        let s = &self.stacks[idx];
        s.side == viewer || !s.invisible()
    }

    /// События с прошлого вызова (раскрытия засад, деморализация).
    pub fn take_notices(&mut self) -> Vec<Notice> {
        std::mem::take(&mut self.notices)
    }

    /// Есть ли рядом с гексом препятствие, за которым можно укрыться.
    pub fn has_cover(&self, hex: Hex) -> bool {
        hex.neighbors().iter().any(|n| self.is_obstacle(*n))
    }

    fn reachable_with(&self, idx: usize, know_hidden: bool) -> Vec<Hex> {
        let me = self.stacks[idx].side;
        let start = self.stacks[idx].pos;
        let speed = self.stacks[idx].kind.speed as i32;
        let mut blocked = self.obstacles;
        for s in self.stacks.iter().filter(|s| s.is_alive()) {
            if know_hidden || !s.invisible() || s.side == me {
                blocked[s.pos.index()] = true;
            }
        }
        // Обход в ширину: найденные гексы одновременно служат очередью.
        let mut dist = [-1i32; CELLS];
        dist[start.index()] = 0;
        let mut found = vec![start];
        let mut head = 0;
        while head < found.len() {
            let hex = found[head];
            head += 1;
            let d = dist[hex.index()];
            if d == speed {
                continue;
            }
            for n in hex.neighbors() {
                if n.in_bounds() && dist[n.index()] < 0 && !blocked[n.index()] {
                    dist[n.index()] = d + 1;
                    found.push(n);
                }
            }
        }
        found
    }

    /// Кратчайший путь отряда `idx` до `to` (гексы после стартового, включая `to`), в обход препятствий
    /// и отрядов. Пусто, если `to` недостижим или совпадает со стартом.
    fn path_to(&self, idx: usize, to: Hex) -> Vec<Hex> {
        let start = self.stacks[idx].pos;
        let mut blocked = self.obstacles;
        for s in self.stacks.iter().filter(|s| s.is_alive()) {
            blocked[s.pos.index()] = true;
        }
        let mut parent: [Option<Hex>; CELLS] = [None; CELLS];
        let mut seen = [false; CELLS];
        seen[start.index()] = true;
        let mut queue = std::collections::VecDeque::from([start]);
        while let Some(h) = queue.pop_front() {
            if h == to {
                break;
            }
            for n in h.neighbors() {
                if n.in_bounds() && !seen[n.index()] && !blocked[n.index()] {
                    seen[n.index()] = true;
                    parent[n.index()] = Some(h);
                    queue.push_back(n);
                }
            }
        }
        let mut path = Vec::new();
        let mut at = to;
        while at != start {
            let Some(prev) = parent[at.index()] else {
                return Vec::new();
            };
            path.push(at);
            at = prev;
        }
        path.reverse();
        path
    }

    /// Засада раскрывается, когда рядом с ней появляется или проходит вражеский отряд: каждый спрятанный
    /// отряд другой стороны, стоящий вплотную к любому гексу пути, становится виден.
    fn reveal_adjacent(&mut self, mover: usize, path: &[Hex]) {
        let side = self.stacks[mover].side;
        let found: Vec<usize> = (0..self.stacks.len())
            .filter(|&i| {
                let s = &self.stacks[i];
                s.is_alive() && s.hidden && s.side != side && path.iter().any(|h| h.distance(s.pos) == 1)
            })
            .collect();
        for i in found {
            self.reveal(i);
        }
    }

    /// Потери стороны в стоимости погибших существ.
    pub fn loss_value(&self, side: Side) -> u32 {
        self.stacks
            .iter()
            .filter(|s| s.side == side)
            .map(Stack::loss_value)
            .sum()
    }

    /// Действие текущего отряда. Ход переходит дальше, если не выпал дополнительный.
    pub fn apply(&mut self, action: Action) -> Result<(), ActionError> {
        let Some(actor) = self.actor else {
            return Err(ActionError::BattleOver);
        };
        if let Action::Choose { index } = action {
            if index >= 3 || self.pending.is_empty() {
                return Err(ActionError::InvalidTarget);
            }
            let idx = self.pending.remove(0);
            self.upgrade(idx, index);
            return Ok(());
        }
        if !self.pending.is_empty() {
            return Err(ActionError::ChooseUpgrade);
        }
        let mut moved = false;
        let pre_battle = self.stacks[actor].pre_battle_move;
        if pre_battle && !matches!(action, Action::Pass | Action::Move { .. }) {
            return Err(ActionError::InvalidTarget);
        }
        match action {
            Action::Pass => {}
            Action::Move { to } => {
                if self.bump_into_hidden(actor, to)? {
                    // уткнулись в засаду: она раскрыта, отряд остался на месте
                } else {
                    if !self.reachable(actor).contains(&to) {
                        return Err(ActionError::Unreachable);
                    }
                    let from = self.stacks[actor].pos;
                    let path = self.path_to(actor, to);
                    if from != to {
                        self.stacks[actor].facing = from.direction_to(to);
                    }
                    self.stacks[actor].pos = to;
                    if self.stacks[actor].hidden && !self.has_cover(to) {
                        self.reveal(actor);
                    }
                    self.reveal_adjacent(actor, &path);
                    moved = true;
                }
            }
            Action::Attack { from, target } => self.attack(actor, from, target)?,
            Action::Shoot { target } => self.shoot(actor, target)?,
            Action::Choose { .. } => unreachable!("выбор улучшения разобран выше"),
        }
        if pre_battle {
            // расстановка до боя: отряд после неё стоит на месте, невидимый, и времени она не стоит
            self.stacks[actor].pre_battle_move = false;
            self.stacks[actor].moved_last = false;
            self.advance();
            self.update_concealment();
            return Ok(());
        }
        self.stacks[actor].moved_last = moved;
        self.update_outcome();
        self.update_concealment();
        if self.outcome == Outcome::Ongoing && self.extra_turn_granted(actor) {
            return Ok(());
        }
        self.stacks[actor].ready_at += turn_interval(&self.stacks[actor], matches!(action, Action::Pass));
        self.stacks[actor].exposed_round = None; // раскрытие длится до конца следующего хода самого разведчика
        self.advance();
        self.update_concealment();
        Ok(())
    }

    /// Заступ на гекс спрятанного врага: засада раскрывается, ходящий остаётся на месте.
    /// `Ok(false)` — там нет спрятанного врага, ход обычный.
    fn bump_into_hidden(&mut self, actor: usize, to: Hex) -> Result<bool, ActionError> {
        let side = self.stacks[actor].side;
        let Some(h) = self
            .stacks
            .iter()
            .position(|s| s.is_alive() && s.invisible() && s.side != side && s.pos == to)
        else {
            return Ok(false);
        };
        if !self.reachable_as_seen(actor).contains(&to) {
            return Err(ActionError::Unreachable);
        }
        self.expose(h);
        Ok(true)
    }

    /// Раскрывает невидимый отряд: засада становится видна навсегда, разведчик — до конца его следующего хода.
    fn expose(&mut self, idx: usize) {
        if self.stacks[idx].hidden {
            self.reveal(idx);
        } else {
            self.stacks[idx].exposed_round = Some(self.round);
            self.notices.push(Notice::Revealed(idx));
        }
    }

    fn reveal(&mut self, idx: usize) {
        if self.stacks[idx].hidden {
            self.stacks[idx].hidden = false;
            self.notices.push(Notice::Revealed(idx));
        }
    }

    /// Удар по `target` с гекса `from`: сторона удара и засада меняют урон, потом потери
    /// могут деморализовать отряд. Возвращает нанесённый урон.
    fn strike(&mut self, attacker: usize, target: usize, from: Hex, dmg: u32) -> u32 {
        let ambush = self.stacks[attacker].hidden;
        let t = &self.stacks[target];
        let mut hit = surprise::classify(t.facing, t.pos.direction_to(from));
        let from_ambush = ambush || t.stun_hits > 0;
        if from_ambush {
            hit = hit.max(Hit::Flank);
        }
        let pm = surprise::strike_permille(hit, t.surprise_hits, from_ambush);
        let dmg = (u64::from(dmg) * u64::from(pm) / 1000) as u32;
        let t = &mut self.stacks[target];
        if hit != Hit::Front {
            t.surprise_hits += 1;
        }
        if ambush {
            t.stun_hits = 1;
        } else if t.stun_hits > 0 {
            t.stun_hits -= 1;
        }
        let killed = t.take_damage(dmg);
        let value = killed * t.kind.cost;
        if t.is_alive() && !t.demoralized && t.lost_half() {
            t.demoralized = true;
            t.morale = if t.morale > 0 { 0 } else { -3 };
            self.notices.push(Notice::Demoralized(target));
        }
        self.grant_xp(attacker, value);
        dmg
    }

    fn is_enemy_target(&self, actor: usize, target: usize) -> bool {
        target < self.stacks.len()
            && target != actor
            && !self.stacks[target].invisible()
            && self.stacks[target].is_alive()
            && self.stacks[target].side != self.stacks[actor].side
    }

    /// Множитель урона выстрела в тысячных из-за прикрытия цели: отряды на линии огня закрывают её,
    /// потеря равна 50 % × (число существ в прикрывающих / число существ в цели), не больше 50 %.
    /// Спрятанные отряды стрелку неизвестны и не считаются.
    pub fn cover_permille(&self, shooter: usize, target: usize) -> u32 {
        let (from, to) = (self.stacks[shooter].pos, self.stacks[target].pos);
        let line = from.between(to);
        let cover: u32 = self
            .stacks
            .iter()
            .enumerate()
            .filter(|(i, s)| *i != shooter && *i != target && s.is_alive() && !s.invisible() && line.contains(&s.pos))
            .map(|(_, s)| s.count())
            .sum();
        let ratio = (f64::from(cover) / f64::from(self.stacks[target].count().max(1))).min(1.0);
        1000 - (500.0 * ratio) as u32
    }

    /// Наводчик: живой разведчик стороны стрелка (не сам стрелок) усиливает выстрел по цели в зависимости
    /// от расстояния до неё: 1 клетка +75 %, 2 — +50 %, 3 — +35 %, 4 — +25 %, дальше нет. Берётся лучший разведчик.
    pub fn spotter_permille(&self, shooter: usize, target: usize) -> u32 {
        if self.stacks[target].marked {
            return MARKED_PERMILLE;
        }
        self.spotter(shooter, target).map_or(1000, |(_, permille)| permille)
    }

    /// Лучший наводчик выстрела: отряд разведчиков и его множитель в тысячных. Дальность 4 клетки плюс улучшения.
    fn spotter(&self, shooter: usize, target: usize) -> Option<(usize, u32)> {
        let side = self.stacks[shooter].side;
        let tpos = self.stacks[target].pos;
        self.stacks
            .iter()
            .enumerate()
            .filter(|(i, s)| *i != shooter && s.is_alive() && s.side == side && s.kind.scout)
            .filter_map(|(i, s)| {
                let d = s.pos.distance(tpos);
                let reach = 4 + s.spot_range as i32;
                (d >= 1 && d <= reach).then(|| (i, SPOT_BONUS[(d as usize - 1).min(SPOT_BONUS.len() - 1)]))
            })
            .max_by_key(|&(_, permille)| permille)
    }

    /// Начисляет опыт отряду; за каждый новый уровень отряд получает улучшение (человек выбирает из трёх,
    /// у остальных первое), а на `ARMY_LEVEL` вся армия стороны получает +1 к атаке и защите.
    fn grant_xp(&mut self, idx: usize, xp: u32) {
        if xp == 0 {
            return;
        }
        self.stacks[idx].xp += xp;
        while self.stacks[idx].level < MAX_LEVEL && self.stacks[idx].xp >= xp_for_level(self.stacks[idx].level + 1) {
            self.stacks[idx].level += 1;
            let (side, level) = (self.stacks[idx].side, self.stacks[idx].level);
            self.notices.push(Notice::LevelUp(idx));
            if self.manual == Some(side) {
                self.pending.push(idx);
            } else {
                self.upgrade(idx, 0);
            }
            if level == ARMY_LEVEL && !self.army_boosted[side as usize] {
                self.army_boosted[side as usize] = true;
                for s in self.stacks.iter_mut().filter(|s| s.is_alive() && s.side == side) {
                    s.atk_bonus += 1;
                    s.def_bonus += 1;
                }
                self.notices.push(Notice::ArmyBoost(idx));
            }
        }
    }

    fn upgrade(&mut self, idx: usize, choice: usize) {
        Upgrade::options(&self.stacks[idx].kind)[choice].apply(&mut self.stacks[idx]);
    }

    /// Отряд человека, ждущий выбора улучшения, и три варианта.
    pub fn pending_upgrade(&self) -> Option<(usize, [Upgrade; 3])> {
        self.pending.first().map(|&i| (i, Upgrade::options(&self.stacks[i].kind)))
    }

    /// За какую сторону улучшения выбирает человек (`None` — все автоматически; ждущие выбора берутся первыми вариантами).
    pub fn set_manual_side(&mut self, side: Option<Side>) {
        self.manual = side;
        if side.is_none() {
            for idx in std::mem::take(&mut self.pending) {
                self.upgrade(idx, 0);
            }
        }
    }

    /// Пересчитывает, видны ли разведчики врагу. Не двигавшийся разведчик заметен только с соседней
    /// клетки и лишь когда выпал шанс 20 % (бросок в начале его хода); двигавшийся заметен вплотную и на расстоянии 2 (с шансом 70 %, бросок в начале хода).
    /// Раскрытый (на его гекс наступили) разведчик виден до конца его следующего хода.
    pub fn update_concealment(&mut self) {
        for i in 0..self.stacks.len() {
            let s = &self.stacks[i];
            if !s.kind.scout || !s.is_alive() {
                self.stacks[i].concealed = false;
                continue;
            }
            let nearest = self
                .stacks
                .iter()
                .filter(|e| e.is_alive() && e.side != s.side)
                .map(|e| e.pos.distance(s.pos))
                .min();
            let seen = s.exposed_round.is_some()
                || match nearest {
                    None => true,
                    Some(d) if s.moved_last => d <= 1 || (d == 2 && s.seen_at_two),
                    Some(d) => d == 1 && s.spotted_roll,
                };
            let was_hidden = s.concealed;
            let (scout_side, pos, moved, at_two) = (s.side, s.pos, s.moved_last, s.seen_at_two);
            self.stacks[i].concealed = !seen;
            if was_hidden && seen {
                // разведчика только что обнаружили: заметившие его отряды попадают под двойной огонь
                for e in self.stacks.iter_mut().filter(|e| e.is_alive() && e.side != scout_side) {
                    let d = e.pos.distance(pos);
                    if d <= 1 || (d == 2 && moved && at_two) {
                        e.marked = true;
                    }
                }
            }
        }
    }

    fn shoot(&mut self, actor: usize, target: usize) -> Result<(), ActionError> {
        if !self.is_enemy_target(actor, target) {
            return Err(ActionError::InvalidTarget);
        }
        if !self.can_shoot(actor) {
            return Err(ActionError::CannotShoot);
        }
        let dmg = damage::roll_shot_damage(&self.stacks[actor], &self.stacks[target], &mut self.rng);
        let dmg = (u64::from(dmg) * u64::from(self.cover_permille(actor, target)) / 1000) as u32;
        let marked = self.stacks[target].marked;
        let spotter = if marked { None } else { self.spotter(actor, target) };
        let permille = if marked { MARKED_PERMILLE } else { spotter.map_or(1000, |(_, p)| p) };
        let boosted = (u64::from(dmg) * u64::from(permille) / 1000) as u32;
        let from = self.stacks[actor].pos;
        self.strike(actor, target, from, boosted);
        if let Some((scout, _)) = spotter {
            // разведчик получает опыт за весь усиленный им выстрел (в стоимости существ цели)
            let t = &self.stacks[target].kind;
            let xp = u64::from(boosted) * u64::from(t.cost) / u64::from(t.hp);
            self.grant_xp(scout, xp as u32);
        }
        self.stacks[actor].shots_left -= 1;
        self.stacks[actor].facing = from.direction_to(self.stacks[target].pos);
        self.reveal(actor);
        Ok(())
    }

    fn attack(&mut self, actor: usize, from: Hex, target: usize) -> Result<(), ActionError> {
        if !self.is_enemy_target(actor, target) {
            return Err(ActionError::InvalidTarget);
        }
        if from.distance(self.stacks[target].pos) != 1 {
            return Err(ActionError::NotAdjacent);
        }
        if self.bump_into_hidden(actor, from)? {
            return Ok(());
        }
        if !self.reachable(actor).contains(&from) {
            return Err(ActionError::Unreachable);
        }
        let path = self.path_to(actor, from);
        self.stacks[actor].pos = from;
        self.reveal_adjacent(actor, &path);
        let target_pos = self.stacks[target].pos;
        self.stacks[actor].facing = from.direction_to(target_pos);

        let dmg = damage::roll_damage(&self.stacks[actor], &self.stacks[target], &mut self.rng);
        self.strike(actor, target, from, dmg);
        self.reveal(actor);

        if self.stacks[target].is_alive() && !self.stacks[target].retaliated {
            self.stacks[target].retaliated = true;
            self.stacks[target].facing = target_pos.direction_to(from);
            let back =
                damage::roll_damage(&self.stacks[target], &self.stacks[actor], &mut self.rng);
            self.strike(target, actor, target_pos, back);
        }
        Ok(())
    }

    /// Хорошая мораль: шанс на один дополнительный ход подряд.
    fn extra_turn_granted(&mut self, actor: usize) -> bool {
        let s = &self.stacks[actor];
        if self.extra_turn_used || !s.is_alive() || s.morale <= 0 {
            return false;
        }
        let morale = s.morale as u32;
        if self.rng.chance(morale, 24) {
            self.extra_turn_used = true;
            return true;
        }
        false
    }

    fn update_outcome(&mut self) {
        let alive = |side: Side| self.stacks.iter().any(|s| s.is_alive() && s.side == side);
        self.outcome = match (alive(Side::Attacker), alive(Side::Defender)) {
            (true, true) => Outcome::Ongoing,
            (true, false) => Outcome::Winner(Side::Attacker),
            (false, true) => Outcome::Winner(Side::Defender),
            (false, false) => Outcome::Draw,
        };
    }

    /// Выбирает, кто ходит дальше: живой отряд с наименьшим временем следующего хода (при равенстве —
    /// атакующий, затем по номеру). Отряд с плохой моралью может потерять ход. Раунд — один ход любого отряда.
    fn advance(&mut self) {
        self.actor = None;
        if self.outcome != Outcome::Ongoing {
            return;
        }
        // Предбоевые ходы идут до боя: не раунд, времени не стоят, враг разведчика при этом не видит.
        if let Some(idx) = (0..self.stacks.len()).find(|&i| self.stacks[i].is_alive() && self.stacks[i].pre_battle_move) {
            self.actor = Some(idx);
            self.extra_turn_used = true;
            return;
        }
        loop {
            let next = (0..self.stacks.len())
                .filter(|&i| self.stacks[i].is_alive())
                .min_by_key(|&i| (self.stacks[i].ready_at, self.stacks[i].side as u8, i));
            let Some(idx) = next else {
                return;
            };
            let morale = self.stacks[idx].morale;
            if morale < 0 && self.rng.chance(morale.unsigned_abs(), 24) {
                self.stacks[idx].ready_at += turn_interval(&self.stacks[idx], false);
                continue;
            }
            if self.round >= MAX_ROUNDS {
                self.outcome = Outcome::Draw;
                return;
            }
            self.round += 1;
            let s = &mut self.stacks[idx];
            s.retaliated = false;
            s.marked = false; // «один ход» двойного огня кончается, когда отряд снова ходит
            if s.kind.scout {
                s.spotted_roll = self.rng.chance(1, 5);
                s.seen_at_two = self.rng.chance(70u32.saturating_sub(5 * s.vision).max(20), 100);
            }
            self.actor = Some(idx);
            self.extra_turn_used = false;
            return;
        }
    }
}
