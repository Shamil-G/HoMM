//! Бот-решатель: на каждом ходу пробует все допустимые действия и оценивает каждое
//! розыгрышами боя до конца (обычный ИИ за обе стороны). Выбирает действие с лучшей средней
//! разницей потерь (потери врага минус свои). Так ищет лучшее действие каждая сторона, а не одна.
//! Слабость задаётся направленно: меньше розыгрышей (оценка шумнее) и доля случайных ошибок.
//! Засады поиск не видит: гекс спрятанного врага ему неизвестен, и в каждом розыгрыше такие
//! отряды расставляются случайно по свободным гексам с укрытием (усреднение по неизвестному).

use super::ai;
use super::rng::Rng;
use super::hex::{Hex, HEIGHT, WIDTH};
use super::unit::Side;
use super::{Action, Battle, Outcome};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Strength {
    pub name: &'static str,
    /// Розыгрышей на каждое действие.
    pub rollouts: u32,
    /// Шанс (в промилле) выбрать вместо лучшего случайное допустимое действие.
    pub blunder_permille: u32,
}

/// Уровни пока ориентировочные: их разведёт баланс симулятором.
pub const GOD: Strength = Strength { name: "God", rollouts: 32, blunder_permille: 0 };
pub const EXPERT: Strength = Strength { name: "Expert", rollouts: 8, blunder_permille: 100 };
pub const AVERAGE: Strength = Strength { name: "Average", rollouts: 2, blunder_permille: 300 };
pub const NOVICE: Strength = Strength { name: "Novice", rollouts: 1, blunder_permille: 600 };

pub struct Searcher {
    pub strength: Strength,
    rng: Rng,
}

impl Searcher {
    pub fn new(strength: Strength, seed: u64) -> Self {
        Searcher { strength, rng: Rng::new(seed) }
    }

    pub fn choose(&mut self, battle: &Battle) -> Action {
        let candidates = candidates(battle);
        if candidates.len() == 1 {
            return candidates[0];
        }
        if self.rng.chance(self.strength.blunder_permille, 1000) {
            return candidates[self.rng.range(0, candidates.len() as u32 - 1) as usize];
        }
        let side = battle.stacks[battle.current().expect("бой идёт")].side;
        let base = self.rng.next_u64();
        let worlds: Vec<Battle> = (0..u64::from(self.strength.rollouts))
            .map(|k| determinize(battle, side, base.wrapping_add(k)))
            .collect();
        race(&candidates, &worlds, base, side)
    }
}

/// Выбор действия «на выбывание»: всех кандидатов проверяют на малом числе миров, лучшая треть
/// идёт дальше на удвоенное число, и так до всех миров. Миры общие для всех кандидатов.
fn race(candidates: &[Action], worlds: &[Battle], base: u64, side: Side) -> Action {
    let n = worlds.len();
    let mut targets = vec![n];
    if n > 2 {
        targets = vec![(n / 8).max(1), (n / 4).max(1), (n / 2).max(1), n];
        targets.dedup();
    }
    let mut alive: Vec<usize> = (0..candidates.len()).collect();
    let mut sums = vec![0i64; candidates.len()];
    let mut done = 0;
    for (stage, &target) in targets.iter().enumerate() {
        for &c in &alive {
            for (k, world) in worlds.iter().enumerate().take(target).skip(done) {
                sums[c] += rollout(world, candidates[c], base.wrapping_add(k as u64), side);
            }
        }
        done = target;
        if stage + 1 < targets.len() {
            alive.sort_by_key(|&c| std::cmp::Reverse(sums[c]));
            alive.truncate((alive.len() / 3).max(1));
        }
    }
    let best = alive.iter().copied().max_by_key(|&c| (sums[c], std::cmp::Reverse(c))).unwrap();
    candidates[best]
}

/// Все осмысленные действия текущего отряда (видимых врагов бьёт или стреляет, ходит, пропускает).
fn candidates(battle: &Battle) -> Vec<Action> {
    let actor = battle.current().expect("бой идёт");
    let me = &battle.stacks[actor];
    let mut list = vec![Action::Pass];
    let targets: Vec<usize> = battle
        .stacks
        .iter()
        .enumerate()
        .filter(|(_, e)| e.is_alive() && !e.invisible() && e.side != me.side)
        .map(|(i, _)| i)
        .collect();
    if battle.can_shoot(actor) {
        list.extend(targets.iter().map(|&target| Action::Shoot { target }));
    }
    let reachable = battle.reachable_as_seen(actor);
    let strikes: Vec<Vec<Hex>> = targets.iter().map(|&t| battle.positions_to_strike(actor, t, &reachable, false)).collect();
    for &from in &reachable {
        if from != me.pos {
            list.push(Action::Move { to: from });
        }
        for (&target, positions) in targets.iter().zip(&strikes) {
            if positions.contains(&from) {
                list.push(Action::Attack { from, target });
            }
        }
    }
    list
}

/// Версия боя, какой её может представить `side`: спрятанные отряды врага стоят на случайных
/// свободных гексах с укрытием (где они на самом деле, поиск не знает).
fn determinize(battle: &Battle, side: Side, seed: u64) -> Battle {
    let mut world = battle.clone();
    let mut rng = Rng::new(seed);
    let hidden: Vec<usize> = (0..world.stacks.len())
        .filter(|&i| world.stacks[i].is_alive() && world.stacks[i].hidden && world.stacks[i].side != side)
        .collect();
    for i in hidden {
        // Свой гекс освобождаем, чтобы он тоже мог выпасть.
        let old = world.stacks[i].pos;
        world.stacks[i].pos = Hex::new(-1, -1);
        let free: Vec<Hex> = (0..HEIGHT)
            .flat_map(|row| (0..WIDTH).map(move |col| Hex::new(col, row)))
            .filter(|&h| !world.is_obstacle(h) && !world.is_occupied(h) && world.has_cover(h))
            .collect();
        world.stacks[i].pos = if free.is_empty() {
            old
        } else {
            free[rng.range(0, free.len() as u32 - 1) as usize]
        };
    }
    // скрытые разведчики врага: где они, неизвестно, ставим на случайные свободные гексы
    let scouts: Vec<usize> = (0..world.stacks.len())
        .filter(|&i| world.stacks[i].is_alive() && world.stacks[i].concealed && world.stacks[i].side != side)
        .collect();
    for i in scouts {
        let old = world.stacks[i].pos;
        world.stacks[i].pos = Hex::new(-1, -1);
        let free: Vec<Hex> = (0..HEIGHT)
            .flat_map(|row| (0..WIDTH).map(move |col| Hex::new(col, row)))
            .filter(|&h| !world.is_obstacle(h) && !world.is_occupied(h))
            .collect();
        world.stacks[i].pos = if free.is_empty() { old } else { free[rng.range(0, free.len() as u32 - 1) as usize] };
    }
    world.update_concealment();
    world
}

/// Разность потерь с точки зрения `side` после действия и доигрывания обычным ИИ.
fn rollout(battle: &Battle, action: Action, seed: u64, side: Side) -> i64 {
    let mut b = battle.clone();
    b.reseed(seed);
    // В угаданном мире действие может оказаться недопустимым (на пути стоит спрятанный враг).
    if b.apply(action).is_err() {
        b.apply(Action::Pass).expect("пропуск допустим");
    }
    ai::play_out(&mut b);
    let other = if side == Side::Attacker { Side::Defender } else { Side::Attacker };
    i64::from(b.loss_value(other)) - i64::from(b.loss_value(side))
}

/// Кто ходит за сторону: обычный ИИ или поиск.
pub enum Policy {
    Default,
    Search(Searcher),
}

impl Policy {
    fn choose(&mut self, battle: &Battle) -> Action {
        match self {
            Policy::Default => ai::choose_action(battle),
            Policy::Search(s) => s.choose(battle),
        }
    }
}

/// Играет бой до конца: `attacker` и `defender` выбирают действия своих отрядов.
pub fn play(battle: &mut Battle, attacker: &mut Policy, defender: &mut Policy) {
    while battle.outcome() == Outcome::Ongoing {
        let actor = battle.current().expect("бой идёт");
        let policy = if battle.stacks[actor].side == Side::Attacker { &mut *attacker } else { &mut *defender };
        let action = policy.choose(battle);
        // Поиск не знает о засадах и может выбрать невозможный шаг: тогда ход пропадает.
        if battle.apply(action).is_err() {
            battle.apply(Action::Pass).expect("пропуск допустим");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::battle::hex::Hex;
    use crate::battle::unit::{Stack, ARCHER, KNIGHT, SPEARMAN};

    fn stacks() -> Vec<Stack> {
        vec![
            Stack::new(KNIGHT, 6, Side::Attacker, Hex::new(0, 4)),
            Stack::new(ARCHER, 15, Side::Attacker, Hex::new(0, 6)),
            Stack::new(SPEARMAN, 30, Side::Defender, Hex::new(14, 4)),
            Stack::new(ARCHER, 15, Side::Defender, Hex::new(14, 6)),
        ]
    }

    /// Выигрыш атакующего (потери врага минус свои) за бой.
    fn edge(b: &Battle) -> i64 {
        i64::from(b.loss_value(Side::Defender)) - i64::from(b.loss_value(Side::Attacker))
    }

    /// Средний выигрыш атакующего уровня `a` против защитника уровня `d`.
    fn mean_edge(a: Strength, d: Strength, battles: u64) -> f64 {
        let total: i64 = (0..battles)
            .map(|seed| {
                let mut b = Battle::new(stacks(), seed);
                let mut pa = Policy::Search(Searcher::new(a, seed));
                let mut pd = Policy::Search(Searcher::new(d, seed + 1_000));
                play(&mut b, &mut pa, &mut pd);
                edge(&b)
            })
            .sum();
        total as f64 / battles as f64
    }

    /// Бой с засадой защитника в `hidden`; рядом с обоими вариантами есть препятствие.
    fn ambush_battle(hidden: Hex) -> Battle {
        let stacks = vec![
            Stack::new(KNIGHT, 6, Side::Attacker, Hex::new(2, 5)),
            Stack::new(SPEARMAN, 20, Side::Defender, hidden).ambush(),
            Stack::new(ARCHER, 10, Side::Defender, Hex::new(12, 5)),
        ];
        Battle::with_obstacles(stacks, &[Hex::new(8, 3), Hex::new(8, 7)], 5)
    }

    #[test]
    fn search_does_not_see_where_the_ambush_is() {
        let (a, b) = (Hex::new(9, 3), Hex::new(9, 7));
        let (one, two) = (ambush_battle(a), ambush_battle(b));
        assert!(one.stacks[1].hidden && two.stacks[1].hidden);
        assert_eq!(one.stacks[one.current().unwrap()].side, Side::Attacker);
        for seed in 0..5 {
            let x = Searcher::new(GOD, seed).choose(&one);
            let y = Searcher::new(GOD, seed).choose(&two);
            assert_eq!(x, y, "решение зависит от скрытой позиции (seed {seed})");
        }
    }

    #[test]
    fn racing_picks_nearly_the_best_action_of_a_full_evaluation() {
        for seed in 0..4 {
            let mut battle = Battle::new(stacks(), seed);
            for _ in 0..seed * 2 {
                let a = ai::choose_action(&battle);
                battle.apply(a).unwrap();
            }
            let side = battle.stacks[battle.current().unwrap()].side;
            let cands = candidates(&battle);
            let worlds: Vec<Battle> = (0..32).map(|k| determinize(&battle, side, 99 + k)).collect();
            let chosen = race(&cands, &worlds, 99, side);
            let mut scores: Vec<(i64, Action)> = cands
                .iter()
                .map(|&c| (worlds.iter().zip(0u64..).map(|(w, k)| rollout(w, c, 99 + k, side)).sum(), c))
                .collect();
            scores.sort_by_key(|s| s.0);
            let (best, median) = (scores.last().unwrap().0, scores[scores.len() / 2].0);
            let got = scores.iter().find(|s| s.1 == chosen).unwrap().0;
            assert!(got >= best - (best - median) / 4, "seed {seed}: выбрано {got}, лучшее {best}, медиана {median}");
        }
    }

    #[test]
    fn search_is_reproducible() {
        let run = || {
            let mut b = Battle::new(stacks(), 7);
            let mut a = Policy::Search(Searcher::new(GOD, 1));
            let mut d = Policy::Search(Searcher::new(GOD, 2));
            play(&mut b, &mut a, &mut d);
            (b.loss_value(Side::Attacker), b.loss_value(Side::Defender), b.round)
        };
        assert_eq!(run(), run());
    }

    #[test]
    fn stronger_level_beats_weaker_one() {
        assert!(mean_edge(GOD, NOVICE, 6) > mean_edge(NOVICE, GOD, 6));
    }

    #[test]
    fn god_is_not_worse_than_default_ai() {
        let (mut god, mut plain) = (0i64, 0i64);
        for seed in 0..6 {
            let mut b = Battle::new(stacks(), seed);
            play(&mut b, &mut Policy::Search(Searcher::new(GOD, seed)), &mut Policy::Default);
            god += edge(&b);
            let mut b = Battle::new(stacks(), seed);
            play(&mut b, &mut Policy::Default, &mut Policy::Default);
            plain += edge(&b);
        }
        assert!(god >= plain, "God {god} < ИИ {plain}");
    }
}
