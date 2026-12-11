//! Типы существ и отряды на поле боя.

use super::hex::Hex;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Side {
    Attacker,
    Defender,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct UnitType {
    pub name: &'static str,
    pub hp: u32,
    pub attack: u32,
    pub defense: u32,
    pub dmg_min: u32,
    pub dmg_max: u32,
    /// Дальность хода в гексах, она же определяет очерёдность хода.
    pub speed: u32,
    /// Цена одного существа: по ней считаются потери.
    pub cost: u32,
    /// Число выстрелов; 0 — не стрелок. В ближнем бою стрелок бьёт вдвое слабее.
    pub shots: u32,
    /// Разведчик: незаметен для врага (см. `Battle::update_concealment`), наводит стрелков.
    pub scout: bool,
    /// Крупное существо: занимает два соседних гекса по горизонтали, голову (`Stack::pos`) и хвост (`Stack::tail`).
    pub wide: bool,
}

pub const SPEARMAN: UnitType = UnitType {
    name: "Spearman",
    hp: 10,
    attack: 4,
    defense: 5,
    dmg_min: 1,
    dmg_max: 3,
    speed: 4,
    cost: 60,
    shots: 0,
    scout: false,
    wide: false,
};

pub const ARCHER: UnitType = UnitType {
    name: "Archer",
    hp: 10,
    attack: 6,
    defense: 3,
    dmg_min: 2,
    dmg_max: 4,
    speed: 4,
    cost: 100,
    shots: 12,
    scout: false,
    wide: false,
};

pub const KNIGHT: UnitType = UnitType {
    name: "Knight",
    hp: 35,
    attack: 10,
    defense: 9,
    dmg_min: 5,
    dmg_max: 10,
    speed: 7,
    cost: 300,
    shots: 0,
    scout: false,
    wide: false,
};

pub const GRYPHON: UnitType = UnitType {
    name: "Gryphon",
    hp: 25,
    attack: 8,
    defense: 8,
    dmg_min: 3,
    dmg_max: 6,
    speed: 6,
    cost: 200,
    shots: 0,
    scout: false,
    wide: false,
};

pub const ZEALOT: UnitType = UnitType {
    name: "Zealot",
    hp: 30,
    attack: 10,
    defense: 9,
    dmg_min: 6,
    dmg_max: 10,
    speed: 5,
    cost: 450,
    shots: 12,
    scout: false,
    wide: false,
};

pub const CHAMPION: UnitType = UnitType {
    name: "Champion",
    hp: 70,
    attack: 14,
    defense: 12,
    dmg_min: 12,
    dmg_max: 20,
    speed: 6,
    cost: 750,
    shots: 0,
    scout: false,
    wide: true,
};

pub const SERAPH: UnitType = UnitType {
    name: "Seraph",
    hp: 120,
    attack: 18,
    defense: 18,
    dmg_min: 25,
    dmg_max: 40,
    speed: 9,
    cost: 1500,
    shots: 0,
    scout: false,
    wide: true,
};

/// Разведчик: слабый, очень быстрый, почти невидимый. В список уровней не входит.
pub const SCOUT: UnitType = UnitType {
    name: "Scout",
    hp: 6,
    attack: 3,
    defense: 3,
    dmg_min: 1,
    dmg_max: 2,
    speed: 12,
    cost: 50,
    shots: 0,
    scout: true,
    wide: false,
};

/// Все виды существ по уровням: с 1-го по 7-й.
pub const ALL_UNITS: [UnitType; 7] = [SPEARMAN, ARCHER, GRYPHON, KNIGHT, ZEALOT, CHAMPION, SERAPH];

#[derive(Clone, Debug)]
pub struct Stack {
    pub kind: UnitType,
    pub side: Side,
    pub pos: Hex,
    /// Суммарное здоровье отряда. Число существ выводится из него.
    pub hp_pool: u32,
    pub initial_count: u32,
    /// От -3 до 3: шанс |luck|/24 удвоить (или вдвое уменьшить при минусе) урон.
    pub luck: i32,
    /// От -3 до 3: шанс |morale|/24 на дополнительный ход (или пропуск хода при минусе).
    pub morale: i32,
    /// Уже ответил контратакой с начала своего последнего хода.
    pub retaliated: bool,
    /// Момент следующего хода на шкале времени (см. `Battle::advance`): ходит тот, у кого он меньше.
    pub ready_at: u64,
    /// Оставшиеся выстрелы.
    pub shots_left: u32,
    /// Куда смотрит отряд: грань гекса 0..5 (см. `Hex::direction_to`).
    pub facing: usize,
    /// Сколько неожиданных ударов (фланг, тыл) отряд уже получил.
    pub surprise_hits: u32,
    /// Сколько ближайших ударов по отряду ещё идут как по ошеломлённому.
    pub stun_hits: u32,
    /// Отряд в засаде: враг его не видит, пока он не начал действовать.
    pub hidden: bool,
    /// Сторона хвоста крупного отряда: направление от головы к хвосту, 3 (хвост слева, отряд смотрит вправо)
    /// или 0 (хвост справа, смотрит влево). У обычных отрядов не используется.
    pub tail_dir: usize,
    /// Отряд уже деморализован потерями (срабатывает один раз).
    pub demoralized: bool,
    /// Разведчик сейчас не виден врагу (считается в `Battle::update_concealment`).
    pub concealed: bool,
    /// Последним действием отряд двигался (для разведчика: тогда его видно на расстоянии до 2).
    pub moved_last: bool,
    /// Предбоевой ход ещё не сделан: до начала боя отряд один раз бесплатно и незаметно для врага
    /// переставляется в пределах своей скорости (`Battle::advance`), это не раунд и времени не стоит.
    pub pre_battle_move: bool,
    /// Опыт в бою (стоимость убитых врагов, у разведчика ещё усиленный им урон) и уровень (`Battle::grant_xp`).
    pub xp: u32,
    pub level: u32,
    /// Улучшения за уровни (`Upgrade`): к атаке, защите, урону; разведчику ещё к невидимости и дальности наводки.
    pub atk_bonus: u32,
    pub def_bonus: u32,
    pub dmg_bonus: u32,
    pub vision: u32,
    pub spot_range: u32,
    /// Выпало ли разведчику, что враг рядом его заметил (шанс 20 %, бросок в начале хода разведчика).
    pub spotted_roll: bool,
    /// Выпало ли, что идущего разведчика видно с расстояния 2 (шанс 70 %, бросок в начале хода; вплотную видно всегда).
    pub seen_at_two: bool,
    /// Разведчика раскрыли (на его гекс наступил враг): виден до конца его следующего хода. Значение — номер хода.
    pub exposed_round: Option<u32>,
    /// Отряд обнаружил вражеского разведчика: до начала своего следующего хода он под двойным огнём
    /// стрелков стороны разведчика (множитель заменяет наводку, см. `Battle::spotter_permille`).
    pub marked: bool,
}

impl Stack {
    pub fn new(kind: UnitType, count: u32, side: Side, pos: Hex) -> Self {
        Stack {
            kind,
            side,
            pos,
            hp_pool: count * kind.hp,
            initial_count: count,
            luck: 0,
            morale: 0,
            retaliated: false,
            ready_at: 0,
            shots_left: kind.shots,
            facing: if side == Side::Attacker { 0 } else { 3 },
            tail_dir: if side == Side::Attacker { 3 } else { 0 },
            surprise_hits: 0,
            stun_hits: 0,
            hidden: false,
            demoralized: false,
            concealed: false,
            moved_last: false,
            pre_battle_move: false,
            xp: 0,
            level: 0,
            atk_bonus: 0,
            def_bonus: 0,
            dmg_bonus: 0,
            vision: 0,
            spot_range: 0,
            spotted_roll: false,
            seen_at_two: false,
            exposed_round: None,
            marked: false,
        }
    }

    /// Второй гекс крупного отряда: он всегда сбоку от головы `pos`.
    pub fn tail(&self) -> Option<Hex> {
        self.kind.wide.then(|| self.pos.neighbors()[self.tail_dir])
    }

    /// Гексы отряда: голова, затем хвост (если он есть).
    pub fn cells(&self) -> impl Iterator<Item = Hex> {
        std::iter::once(self.pos).chain(self.tail())
    }

    pub fn occupies(&self, hex: Hex) -> bool {
        self.cells().any(|c| c == hex)
    }

    /// Расстояние от гекса до ближайшего гекса отряда.
    pub fn distance_to(&self, hex: Hex) -> i32 {
        self.cells().map(|c| c.distance(hex)).min().expect("у отряда есть голова")
    }

    /// Расстояние между ближайшими гексами двух отрядов (1 — стоят рядом).
    pub fn distance_to_stack(&self, other: &Stack) -> i32 {
        other.cells().map(|c| self.distance_to(c)).min().expect("у отряда есть голова")
    }

    /// Гекс отряда, ближайший к `hex` (при равенстве — голова): с него считается, с какой стороны ударили.
    pub fn nearest_cell(&self, hex: Hex) -> Hex {
        self.cells().min_by_key(|c| c.distance(hex)).expect("у отряда есть голова")
    }

    /// Повернуть отряд к направлению `dir`. Крупный смотрит только вдоль своего тела: от хвоста к голове.
    pub fn face(&mut self, dir: usize) {
        self.facing = if self.kind.wide { (self.tail_dir + 3) % 6 } else { dir };
    }

    /// Отряд с предбоевым ходом (разведчик): см. `pre_battle_move`.
    pub fn with_pre_battle_move(mut self) -> Self {
        self.pre_battle_move = true;
        self
    }

    /// Отряд, спрятанный в засаде (действует, только если стоит рядом с препятствием).
    pub fn ambush(mut self) -> Self {
        self.hidden = true;
        self
    }

    /// Не виден врагу: в засаде или (разведчик) скрыт.
    pub fn invisible(&self) -> bool {
        self.hidden || self.concealed
    }

    /// Отряд потерял половину и более существ.
    pub fn lost_half(&self) -> bool {
        self.count() * 2 <= self.initial_count
    }

    /// Атака, защита и границы урона с учётом улучшений.
    pub fn attack(&self) -> u32 {
        self.kind.attack + self.atk_bonus
    }

    pub fn defense(&self) -> u32 {
        self.kind.defense + self.def_bonus
    }

    pub fn dmg_min(&self) -> u32 {
        self.kind.dmg_min + self.dmg_bonus
    }

    pub fn dmg_max(&self) -> u32 {
        self.kind.dmg_max + self.dmg_bonus
    }

    pub fn count(&self) -> u32 {
        self.hp_pool.div_ceil(self.kind.hp)
    }

    pub fn is_alive(&self) -> bool {
        self.hp_pool > 0
    }

    /// Применяет урон, возвращает число погибших существ.
    pub fn take_damage(&mut self, dmg: u32) -> u32 {
        let before = self.count();
        self.hp_pool = self.hp_pool.saturating_sub(dmg);
        before - self.count()
    }

    /// Потери в стоимости: цена погибших существ.
    pub fn loss_value(&self) -> u32 {
        (self.initial_count - self.count()) * self.kind.cost
    }
}

/// Улучшение за уровень отряда.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Upgrade {
    Attack,
    Defense,
    Damage,
    /// Идущий разведчик виден с расстояния 2 на 5 % реже.
    Vision,
    /// Наводка разведчика действует на клетку дальше.
    SpotRange,
}

impl Upgrade {
    /// Три варианта на выбор; первый ИИ берёт сам.
    pub fn options(kind: &UnitType) -> [Upgrade; 3] {
        if kind.scout {
            [Upgrade::Defense, Upgrade::Vision, Upgrade::SpotRange]
        } else {
            [Upgrade::Attack, Upgrade::Defense, Upgrade::Damage]
        }
    }

    pub fn apply(self, s: &mut Stack) {
        match self {
            Upgrade::Attack => s.atk_bonus += 1,
            Upgrade::Defense => s.def_bonus += 1,
            Upgrade::Damage => s.dmg_bonus += 1,
            Upgrade::Vision => s.vision += 1,
            Upgrade::SpotRange => s.spot_range += 1,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Upgrade::Attack => "+1 attack",
            Upgrade::Defense => "+1 defense",
            Upgrade::Damage => "+1 damage",
            Upgrade::Vision => "-5% seen at 2",
            Upgrade::SpotRange => "+1 spot range",
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn all_units_are_sane_and_ordered_by_cost() {
        for u in ALL_UNITS {
            assert!(u.hp > 0 && u.dmg_min <= u.dmg_max && u.speed > 0, "{}", u.name);
        }
        assert!(ALL_UNITS.windows(2).all(|w| w[0].cost < w[1].cost));
    }

    fn stack(count: u32) -> Stack {
        Stack::new(SPEARMAN, count, Side::Attacker, Hex::new(0, 0))
    }

    #[test]
    fn only_the_two_strongest_units_are_wide() {
        let wide: Vec<&str> = ALL_UNITS.iter().filter(|u| u.wide).map(|u| u.name).collect();
        assert_eq!(wide, ["Champion", "Seraph"]);
    }

    #[test]
    fn wide_stack_has_a_tail_beside_the_head_and_faces_along_its_body() {
        let mut s = Stack::new(SERAPH, 1, Side::Attacker, Hex::new(5, 4));
        assert_eq!(s.tail(), Some(Hex::new(4, 4)));
        assert_eq!(s.cells().collect::<Vec<_>>(), [Hex::new(5, 4), Hex::new(4, 4)]);
        assert!(s.occupies(Hex::new(4, 4)) && !s.occupies(Hex::new(6, 4)));
        assert_eq!((s.distance_to(Hex::new(2, 4)), s.nearest_cell(Hex::new(1, 4))), (2, Hex::new(4, 4)));
        s.face(2);
        assert_eq!(s.facing, 0, "смотрит от хвоста к голове");
        let d = Stack::new(SERAPH, 1, Side::Defender, Hex::new(9, 4));
        assert_eq!(d.tail(), Some(Hex::new(10, 4)));
        let small = Stack::new(SPEARMAN, 1, Side::Attacker, Hex::new(5, 4));
        assert_eq!((small.tail(), small.cells().count()), (None, 1));
    }

    #[test]
    fn count_follows_hp_pool() {
        let mut s = stack(5); // 50 хп
        assert_eq!(s.count(), 5);
        assert_eq!(s.take_damage(9), 0); // 41 хп: ещё 5 существ (верхнее ранено)
        assert_eq!(s.count(), 5);
        assert_eq!(s.take_damage(1), 1); // 40 хп: 4 существа
        assert_eq!(s.count(), 4);
    }

    #[test]
    fn overkill_kills_everyone() {
        let mut s = stack(3);
        assert_eq!(s.take_damage(1000), 3);
        assert!(!s.is_alive());
        assert_eq!(s.count(), 0);
    }

    #[test]
    fn loss_value_counts_dead_units() {
        let mut s = stack(10);
        s.take_damage(25); // 75 хп из 100: 8 существ, погибло 2
        assert_eq!(s.loss_value(), 2 * SPEARMAN.cost);
    }
}
