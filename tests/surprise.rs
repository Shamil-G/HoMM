//! Неожиданные удары, засады и деморализация. Урон фиксирован (разброс и удача выключены),
//! чтобы множители проверялись точно.

use homm::battle::hex::Hex;
use homm::battle::unit::{Side, Stack, UnitType};
use homm::battle::{Action, ActionError, Battle, Notice};

fn kind(hp: u32, shots: u32) -> UnitType {
    UnitType {
        name: "Test",
        hp,
        attack: 5,
        defense: 5,
        dmg_min: 10,
        dmg_max: 10,
        speed: 5,
        cost: 10,
        shots,
        scout: false,
        wide: false,
    }
}

/// Идти в цепочке соседей по одному направлению.
fn walk(mut h: Hex, dir: usize, steps: usize) -> Hex {
    for _ in 0..steps {
        h = h.neighbors()[dir];
        assert!(h.in_bounds());
    }
    h
}

/// Ходит стрелок (индекс 0) — остальные пасуют.
fn act(b: &mut Battle, a: Action) -> Result<(), ActionError> {
    while b.current() != Some(0) {
        b.apply(Action::Pass).unwrap();
    }
    b.apply(a)
}

/// Стрелок с поля `from` бьёт цель (индекс 1) трижды подряд, возвращает урон каждого выстрела.
fn three_shots(from_dir: usize) -> Vec<u32> {
    let target_pos = Hex::new(7, 5);
    let archer_pos = walk(target_pos, from_dir, 2);
    let stacks = vec![
        Stack::new(kind(10, 20), 1, Side::Attacker, archer_pos),
        Stack::new(kind(1000, 0), 1, Side::Defender, target_pos), // смотрит влево (3)
    ];
    let mut b = Battle::new(stacks, 1);
    let mut out = Vec::new();
    for _ in 0..3 {
        let before = b.stacks[1].hp_pool;
        act(&mut b, Action::Shoot { target: 1 }).unwrap();
        out.push(before - b.stacks[1].hp_pool);
    }
    out
}

#[test]
fn rear_shot_gets_the_maneuver_bonus_thirty_then_fifteen_percent() {
    assert_eq!(three_shots(0), vec![13, 11, 10]); // 11.5 округляется вниз
}

#[test]
fn flank_shot_gets_the_same_maneuver_bonus() {
    assert_eq!(three_shots(1), vec![13, 11, 10]);
    assert_eq!(three_shots(5), vec![13, 11, 10]);
}

#[test]
fn front_shot_is_never_boosted() {
    assert_eq!(three_shots(3), vec![10, 10, 10]);
}

#[test]
fn moving_turns_the_stack_in_the_direction_of_travel() {
    let stacks = vec![
        Stack::new(kind(10, 0), 1, Side::Attacker, Hex::new(2, 5)),
        Stack::new(kind(10, 0), 1, Side::Defender, Hex::new(12, 5)),
    ];
    let mut b = Battle::new(stacks, 1);
    assert_eq!(b.stacks[0].facing, 0);
    let to = Hex::new(2, 5).neighbors()[2];
    b.apply(Action::Move { to }).unwrap();
    assert_eq!(b.stacks[0].facing, 2);
}

#[test]
fn striking_turns_attacker_and_retaliation_turns_defender() {
    let stacks = vec![
        Stack::new(kind(100, 0), 1, Side::Attacker, Hex::new(4, 5)),
        Stack::new(kind(100, 0), 1, Side::Defender, Hex::new(5, 5)),
    ];
    let mut b = Battle::new(stacks, 1);
    b.stacks[1].facing = 1; // смотрит вбок
    b.apply(Action::Attack { from: Hex::new(4, 5), target: 1 }).unwrap();
    assert_eq!(b.stacks[0].facing, 0);
    assert_eq!(b.stacks[1].facing, 3); // повернулся ответить
}

/// Засада стороны Attacker (0) у камня (5,5), цель (1) рядом, смотрит на засаду.
fn ambush_setup() -> Battle {
    let stacks = vec![
        Stack::new(kind(1000, 0), 1, Side::Attacker, Hex::new(4, 5)).ambush(),
        Stack::new(kind(1000, 0), 1, Side::Defender, Hex::new(3, 5)),
    ];
    let mut b = Battle::with_obstacles(stacks, &[Hex::new(5, 5)], 1);
    b.stacks[1].facing = 0;
    b
}

#[test]
fn hiding_needs_an_obstacle_next_to_the_stack() {
    let stacks = vec![
        Stack::new(kind(10, 0), 1, Side::Attacker, Hex::new(4, 5)).ambush(),
        Stack::new(kind(10, 0), 1, Side::Defender, Hex::new(12, 5)),
    ];
    let b = Battle::new(stacks, 1);
    assert!(!b.stacks[0].hidden);
}

#[test]
fn hidden_enemy_cannot_be_targeted_and_looks_like_free_ground() {
    let mut b = ambush_setup();
    // очередь Defender: ходит быстрее нельзя, скорости равны — первым ходит Attacker, пасуем
    b.apply(Action::Pass).unwrap();
    assert_eq!(b.current(), Some(1));
    assert!(!b.is_visible_to(Side::Defender, 0));
    assert!(b.is_visible_to(Side::Attacker, 0));
    assert!(b.reachable_as_seen(1).contains(&Hex::new(4, 5)));
    assert!(!b.reachable(1).contains(&Hex::new(4, 5)));
    let err = b.apply(Action::Attack { from: Hex::new(3, 5), target: 0 });
    assert_eq!(err, Err(ActionError::InvalidTarget));
}

#[test]
fn ambush_strike_is_boosted_then_stun_lasts_one_more_hit() {
    let mut b = ambush_setup();
    let hp = |b: &Battle| b.stacks[1].hp_pool;
    let start = hp(&b);
    b.apply(Action::Attack { from: Hex::new(4, 5), target: 1 }).unwrap();
    assert_eq!(start - hp(&b), 15); // с фронта, но из засады: как фланг
    assert!(!b.stacks[0].hidden); // раскрылся после первого удара
    assert_eq!(b.take_notices(), vec![Notice::Revealed(0)]);
    // ответный удар цели по засаде, затем второй удар засады — ошеломление ещё действует
    let mid = hp(&b);
    act_round(&mut b);
    assert_eq!(mid - hp(&b), 12); // 1.25 вторым неожиданным ударом
    let mid = hp(&b);
    act_round(&mut b);
    assert_eq!(mid - hp(&b), 10); // эффект пропал
}

/// Следующий ход стороны Attacker (0): атака по отряду 1 с места.
fn act_round(b: &mut Battle) {
    while b.current() != Some(0) {
        b.apply(Action::Pass).unwrap();
    }
    b.apply(Action::Attack { from: b.stacks[0].pos, target: 1 }).unwrap();
}

#[test]
fn stepping_onto_hidden_enemy_reveals_it_and_stays_put() {
    let stacks = vec![
        Stack::new(kind(10, 0), 1, Side::Attacker, Hex::new(1, 5)),
        Stack::new(kind(10, 0), 1, Side::Defender, Hex::new(4, 5)).ambush(),
    ];
    let mut b = Battle::with_obstacles(stacks, &[Hex::new(5, 5)], 1);
    assert!(b.stacks[1].hidden);
    b.apply(Action::Move { to: Hex::new(4, 5) }).unwrap();
    assert!(!b.stacks[1].hidden);
    assert_eq!(b.stacks[0].pos, Hex::new(1, 5));
    assert_eq!(b.take_notices(), vec![Notice::Revealed(1)]);
}

#[test]
fn leaving_cover_reveals_the_ambush() {
    let stacks = vec![
        Stack::new(kind(10, 0), 1, Side::Attacker, Hex::new(4, 5)).ambush(),
        Stack::new(kind(10, 0), 1, Side::Defender, Hex::new(12, 5)),
    ];
    let mut b = Battle::with_obstacles(stacks, &[Hex::new(5, 5)], 1);
    assert!(b.stacks[0].hidden);
    b.apply(Action::Move { to: Hex::new(1, 5) }).unwrap();
    assert!(!b.stacks[0].hidden);
}

#[test]
fn heavy_losses_demoralize_once() {
    for (morale, expected) in [(2, 0), (0, -3), (-1, -3)] {
        let stacks = vec![
            Stack::new(kind(10, 20), 1, Side::Attacker, Hex::new(5, 5)),
            Stack::new(kind(10, 0), 4, Side::Defender, Hex::new(7, 5)),
        ];
        let mut b = Battle::new(stacks, 1);
        b.stacks[1].morale = morale;
        b.stacks[1].facing = 3;
        let mut seen = 0;
        for _ in 0..3 {
            act(&mut b, Action::Shoot { target: 1 }).unwrap();
            seen += b.take_notices().iter().filter(|n| **n == Notice::Demoralized(1)).count();
        }
        // 4 существа по 10 хп: после двух выстрелов осталось 2 (потеряна половина)
        assert_eq!(seen, 1, "morale {morale}");
        assert!(b.stacks[1].demoralized);
        assert_eq!(b.stacks[1].morale, expected, "morale {morale}");
    }
}

#[test]
fn ai_ignores_hidden_enemy_and_battles_with_ambushes_finish() {
    use homm::battle::{ai, Outcome};
    use homm::battle::unit::{KNIGHT, SPEARMAN};
    for seed in 0..20 {
        let stacks = vec![
            Stack::new(KNIGHT, 5, Side::Attacker, Hex::new(0, 3)),
            Stack::new(SPEARMAN, 15, Side::Attacker, Hex::new(5, 8)).ambush(),
            Stack::new(KNIGHT, 5, Side::Defender, Hex::new(14, 3)),
            Stack::new(SPEARMAN, 15, Side::Defender, Hex::new(8, 7)).ambush(),
        ];
        let obstacles = [Hex::new(6, 8), Hex::new(7, 7)];
        let mut b = Battle::with_obstacles(stacks, &obstacles, seed);
        ai::play_out(&mut b);
        assert_ne!(b.outcome(), Outcome::Ongoing);
    }
}
