//! Разведчик: почти невидим для врага, наводит стрелков (выстрел вдвое сильнее), ИИ ставит его вплотную к цели.

use homm::battle::ai;
use homm::battle::hex::Hex;
use homm::battle::search::{Searcher, GOD};
use homm::battle::unit::{Side, Stack, UnitType, SCOUT};
use homm::battle::{Action, ActionError, Battle};

fn kind(hp: u32, speed: u32, shots: u32) -> UnitType {
    UnitType { name: "Test", hp, attack: 5, defense: 5, dmg_min: 10, dmg_max: 10, speed, cost: 10, shots, scout: false, wide: false }
}

/// Бой разведчика атакующих (индекс 0) с одним вражеским отрядом (индекс 1) на `enemy`.
fn duel(scout: Hex, enemy: Hex) -> Battle {
    let stacks = vec![
        Stack::new(SCOUT, 4, Side::Attacker, scout),
        Stack::new(kind(1000, 3, 0), 3, Side::Defender, enemy),
    ];
    Battle::new(stacks, 1)
}

#[test]
fn standing_scout_is_seen_only_from_the_next_cell_and_only_when_the_roll_allows() {
    let mut b = duel(Hex::new(5, 5), Hex::new(6, 5)); // соседи
    b.stacks[0].spotted_roll = false;
    b.update_concealment();
    assert!(b.stacks[0].concealed && !b.is_visible_to(Side::Defender, 0), "в 80 % случаев с соседней клетки не видно");
    b.stacks[0].spotted_roll = true;
    b.update_concealment();
    assert!(!b.stacks[0].concealed && b.is_visible_to(Side::Defender, 0), "в 20 % случаев заметили");
    // свои видят его всегда
    b.stacks[0].spotted_roll = false;
    b.update_concealment();
    assert!(b.is_visible_to(Side::Attacker, 0));
    // не рядом (через клетку) стоячего не видно, даже если бросок удался
    let mut far = duel(Hex::new(4, 5), Hex::new(6, 5));
    far.stacks[0].spotted_roll = true;
    far.update_concealment();
    assert!(far.stacks[0].concealed);
}

#[test]
fn moving_scout_is_seen_within_two_cells_only() {
    let mut b = duel(Hex::new(4, 5), Hex::new(6, 5)); // расстояние 2
    b.stacks[0].moved_last = true;
    b.stacks[0].seen_at_two = true;
    b.update_concealment();
    assert!(!b.stacks[0].concealed, "идущего видно через одну клетку, когда выпало 70 %");
    b.stacks[0].seen_at_two = false;
    b.update_concealment();
    assert!(b.stacks[0].concealed, "в 30 % случаев идущего не видно и через одну клетку");
    let mut near = duel(Hex::new(5, 5), Hex::new(6, 5)); // вплотную
    near.stacks[0].moved_last = true;
    near.stacks[0].seen_at_two = false;
    near.update_concealment();
    assert!(!near.stacks[0].concealed, "вплотную идущего видно всегда");
    let mut far = duel(Hex::new(3, 5), Hex::new(6, 5)); // расстояние 3
    far.stacks[0].moved_last = true;
    far.stacks[0].seen_at_two = true;
    far.update_concealment();
    assert!(far.stacks[0].concealed, "дальше двух клеток не видно");
}

#[test]
fn a_move_action_marks_the_scout_as_moving_and_other_actions_do_not() {
    let mut b = duel(Hex::new(1, 5), Hex::new(12, 5));
    b.apply(Action::Move { to: Hex::new(9, 5) }).unwrap(); // разведчик ходит первым (скорость 12)
    assert!(b.stacks[0].moved_last);
    while b.current() != Some(0) {
        b.apply(Action::Pass).unwrap();
    }
    b.apply(Action::Pass).unwrap();
    assert!(!b.stacks[0].moved_last);
}

#[test]
fn adjacent_standing_scout_is_spotted_about_one_round_in_five() {
    let mut spotted = 0;
    let mut rounds = 0;
    for seed in 0..8 {
        let stacks = vec![
            Stack::new(SCOUT, 4, Side::Attacker, Hex::new(5, 5)),
            Stack::new(kind(1000, 3, 0), 3, Side::Defender, Hex::new(6, 5)),
        ];
        let mut b = Battle::new(stacks, seed);
        let mut last = 0;
        while b.round < 120 {
            if b.round != last {
                last = b.round;
                rounds += 1;
                spotted += u32::from(b.stacks[0].spotted_roll);
            }
            b.apply(Action::Pass).unwrap();
        }
    }
    let share = f64::from(spotted) / f64::from(rounds);
    assert!((0.14..=0.26).contains(&share), "доля раундов, когда заметили: {share:.3}");
}

#[test]
fn hidden_scout_cannot_be_targeted_but_stepping_onto_it_exposes_it_for_the_round() {
    let stacks = vec![
        Stack::new(SCOUT, 4, Side::Attacker, Hex::new(6, 5)),
        Stack::new(kind(1000, 5, 0), 3, Side::Defender, Hex::new(3, 5)),
        Stack::new(kind(1000, 1, 0), 3, Side::Attacker, Hex::new(0, 0)), // ходит последним: раунд не кончается
    ];
    let mut b = Battle::new(stacks, 1);
    b.stacks[0].spotted_roll = false;
    b.update_concealment();
    assert!(b.stacks[0].concealed);
    while b.current() != Some(1) {
        b.apply(Action::Pass).unwrap();
    }
    let err = b.apply(Action::Attack { from: Hex::new(5, 5), target: 0 });
    assert_eq!(err, Err(ActionError::InvalidTarget));
    let before = b.stacks[1].pos;
    b.apply(Action::Move { to: Hex::new(6, 5) }).unwrap(); // наступил на невидимку
    assert_eq!(b.stacks[1].pos, before, "ходящий остаётся на месте");
    assert!(!b.stacks[0].concealed, "разведчик раскрыт");
}

/// Стрелок (10 существ, выстрел 100) атакующих бьёт цель из 4 существ; `extra` — добавочные отряды атакующих.
fn shot(extra: Vec<Stack>) -> u32 {
    let mut stacks = vec![
        Stack::new(kind(10, 5, 20), 10, Side::Attacker, Hex::new(2, 5)),
        Stack::new(kind(1000, 3, 0), 4, Side::Defender, Hex::new(8, 5)),
    ];
    stacks.extend(extra);
    let mut b = Battle::new(stacks, 1);
    while b.current() != Some(0) {
        b.apply(Action::Pass).unwrap();
    }
    let before = b.stacks[1].hp_pool;
    b.apply(Action::Shoot { target: 1 }).unwrap();
    before - b.stacks[1].hp_pool
}

#[test]
fn scout_near_the_target_boosts_the_shot_by_distance() {
    assert_eq!(shot(vec![]), 100);
    // цель в (8, 5): расстояние 1..4 даёт +75/50/35/25 %, 5 и дальше — ничего
    for (x, expected) in [(9, 175), (10, 150), (11, 135), (12, 125), (13, 100)] {
        assert_eq!(shot(vec![Stack::new(SCOUT, 1, Side::Attacker, Hex::new(x, 5))]), expected, "x = {x}");
    }
    // из двух разведчиков берётся ближний
    let two = vec![Stack::new(SCOUT, 1, Side::Attacker, Hex::new(12, 5)), Stack::new(SCOUT, 1, Side::Attacker, Hex::new(10, 5))];
    assert_eq!(shot(two), 150);
    // разведчик далеко от цели — наводки нет
    assert_eq!(shot(vec![Stack::new(SCOUT, 1, Side::Attacker, Hex::new(14, 0))]), 100);
    // разведчик чужой стороны не наводит
    assert_eq!(shot(vec![Stack::new(SCOUT, 1, Side::Defender, Hex::new(9, 5))]), 100);
}

#[test]
fn spotter_and_cover_combine() {
    let cover = Stack::new(kind(1000, 3, 0), 4, Side::Defender, Hex::new(5, 5)); // закрывает на 50 %
    let scout = Stack::new(SCOUT, 1, Side::Attacker, Hex::new(9, 5));
    assert_eq!(shot(vec![cover, scout]), 87); // 100 · 0,5 · 1,75
}

#[test]
fn ai_scout_keeps_two_cells_from_the_target_and_then_stands_still() {
    let stacks = vec![
        Stack::new(SCOUT, 4, Side::Attacker, Hex::new(1, 5)),
        Stack::new(kind(10, 5, 20), 10, Side::Attacker, Hex::new(0, 4)),
        Stack::new(kind(100_000, 0, 0), 1, Side::Defender, Hex::new(9, 5)), // неподвижный и слабый: цель не уходит, разведчик выживает
    ];
    let mut b = Battle::new(stacks, 1);
    assert_eq!(b.current(), Some(0));
    let Action::Move { to } = ai::choose_action(&b) else { panic!("разведчик должен идти к цели") };
    assert_eq!(to.distance(Hex::new(9, 5)), 2, "встаёт в двух клетках от цели, не вплотную");
    b.apply(Action::Move { to }).unwrap();
    for _ in 0..4 {
        while b.current() != Some(0) {
            let a = ai::choose_action(&b);
            b.apply(a).unwrap();
        }
        assert_eq!(ai::choose_action(&b), Action::Pass, "на месте разведчик не бьёт и не двигается");
        b.apply(Action::Pass).unwrap();
    }
}

#[test]
fn search_does_not_know_where_a_concealed_scout_stands() {
    let make = |scout_at: Hex| {
        let stacks = vec![
            Stack::new(kind(10, 13, 12), 10, Side::Attacker, Hex::new(1, 5)),
            Stack::new(kind(100, 3, 0), 5, Side::Defender, Hex::new(12, 5)),
            Stack::new(SCOUT, 3, Side::Defender, scout_at),
        ];
        Battle::new(stacks, 4)
    };
    let (one, two) = (make(Hex::new(12, 1)), make(Hex::new(10, 9)));
    assert!(one.stacks[2].concealed && two.stacks[2].concealed);
    assert_eq!(one.current(), Some(0));
    for seed in 0..3 {
        let a = Searcher::new(GOD, seed).choose(&one);
        let b = Searcher::new(GOD, seed).choose(&two);
        assert_eq!(a, b, "решение зависит от скрытой позиции разведчика (seed {seed})");
    }
}

#[test]
fn pre_battle_move_is_free_invisible_and_limited_to_the_scout_range() {
    let stacks = vec![
        Stack::new(SCOUT, 4, Side::Attacker, Hex::new(0, 5)).with_pre_battle_move(),
        Stack::new(kind(1000, 3, 0), 3, Side::Defender, Hex::new(14, 5)),
    ];
    let mut b = Battle::new(stacks, 1);
    assert_eq!((b.current(), b.round), (Some(0), 0), "до боя первым ставится разведчик, это не раунд");
    let ready = b.stacks[0].ready_at;
    assert_eq!(b.apply(Action::Attack { from: Hex::new(1, 5), target: 1 }), Err(ActionError::InvalidTarget));
    assert_eq!(b.apply(Action::Move { to: Hex::new(13, 5) }), Err(ActionError::Unreachable), "дальше скорости 12 нельзя");
    b.apply(Action::Move { to: Hex::new(11, 5) }).unwrap();
    assert_eq!(b.stacks[0].pos, Hex::new(11, 5));
    assert_eq!(b.stacks[0].ready_at, ready, "времени не стоит");
    assert!(b.stacks[0].concealed && !b.stacks[0].moved_last, "после расстановки не виден врагу");
    assert_eq!(b.round, 1, "бой начался с обычного хода");
    assert_eq!(b.current(), Some(0), "быстрый разведчик ходит первым и уже по-настоящему");
}

#[test]
fn moving_scout_two_cells_away_is_seen_about_seven_times_in_ten() {
    let mut seen = 0;
    let mut turns = 0;
    for seed in 0..8 {
        let stacks = vec![
            Stack::new(SCOUT, 4, Side::Attacker, Hex::new(5, 5)),
            Stack::new(kind(1000, 3, 0), 3, Side::Defender, Hex::new(7, 5)),
        ];
        let mut b = Battle::new(stacks, seed);
        while b.round < 120 {
            let before = b.round;
            b.apply(Action::Pass).unwrap();
            if b.round != before && b.current() == Some(0) {
                turns += 1;
                seen += u32::from(b.stacks[0].seen_at_two);
            }
        }
    }
    let share = f64::from(seen) / f64::from(turns);
    assert!((0.62..=0.78).contains(&share), "доля бросков «видно с двух клеток»: {share:.3}");
}

#[test]
fn squad_that_spots_a_scout_takes_double_fire_until_its_next_turn() {
    let stacks = vec![
        Stack::new(SCOUT, 4, Side::Attacker, Hex::new(5, 5)),
        Stack::new(kind(100, 3, 0), 3, Side::Defender, Hex::new(6, 5)),
        Stack::new(kind(100, 3, 5), 3, Side::Attacker, Hex::new(0, 5)), // стрелок атакующих
    ];
    let mut b = Battle::new(stacks, 1);
    b.stacks[0].spotted_roll = false;
    b.update_concealment();
    assert!(!b.stacks[1].marked, "пока разведчика не заметили, метки нет");
    assert_eq!(b.spotter_permille(2, 1), 1750, "до обнаружения действует обычная наводка: разведчик вплотную к цели, +75 %");
    b.stacks[0].spotted_roll = true;
    b.update_concealment();
    assert!(b.stacks[1].marked, "соседний враг заметил разведчика");
    assert_eq!(b.spotter_permille(2, 1), 2000, "двойной огонь заменяет наводку");
    b.update_concealment();
    assert!(b.stacks[1].marked, "повторная проверка метку не снимает");
    // отряд ходит: к началу его следующего хода метка снята
    let mut turns = 0;
    while b.stacks[1].marked && turns < 10 {
        let action = ai::choose_action(&b);
        b.apply(action).unwrap();
        turns += 1;
    }
    assert!(!b.stacks[1].marked, "метка снимается, когда отряд снова ходит");
}
