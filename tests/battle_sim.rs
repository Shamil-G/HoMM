//! Интеграционные тесты боевой системы через публичный API.

use homm::battle::hex::{Hex, HEIGHT};
use homm::battle::unit::{Side, Stack, ARCHER, KNIGHT, SPEARMAN};
use homm::battle::{ai, Action, ActionError, Battle, Outcome};

fn duel(knights: u32, spearmen: u32, seed: u64) -> Battle {
    Battle::new(
        vec![
            Stack::new(KNIGHT, knights, Side::Attacker, Hex::new(0, 5)),
            Stack::new(SPEARMAN, spearmen, Side::Defender, Hex::new(14, 5)),
        ],
        seed,
    )
}

fn adjacent_duel() -> Battle {
    Battle::new(
        vec![
            Stack::new(KNIGHT, 5, Side::Attacker, Hex::new(5, 5)),
            Stack::new(SPEARMAN, 20, Side::Defender, Hex::new(6, 5)),
        ],
        1,
    )
}

#[test]
fn same_seed_gives_identical_battle() {
    let mut a = duel(10, 60, 7);
    let mut b = duel(10, 60, 7);
    ai::play_out(&mut a);
    ai::play_out(&mut b);
    assert_eq!(a.outcome(), b.outcome());
    assert_eq!(a.round, b.round);
    let pools = |x: &Battle| x.stacks.iter().map(|s| s.hp_pool).collect::<Vec<_>>();
    assert_eq!(pools(&a), pools(&b));
}

#[test]
fn every_battle_terminates() {
    for seed in 0..200 {
        let mut b = duel(10, 60, seed);
        ai::play_out(&mut b);
        assert_ne!(b.outcome(), Outcome::Ongoing, "seed {seed}");
    }
}

#[test]
fn overwhelming_army_wins_without_losses() {
    for seed in 0..50 {
        let mut b = duel(50, 1, seed);
        ai::play_out(&mut b);
        assert_eq!(b.outcome(), Outcome::Winner(Side::Attacker), "seed {seed}");
        assert_eq!(b.loss_value(Side::Attacker), 0, "seed {seed}");
    }
}

#[test]
fn faster_stack_moves_first_and_attacker_wins_ties() {
    let b = duel(5, 5, 1);
    assert_eq!(b.current(), Some(0)); // рыцарь быстрее копейщика

    let tie = Battle::new(
        vec![
            Stack::new(SPEARMAN, 5, Side::Defender, Hex::new(14, 5)),
            Stack::new(SPEARMAN, 5, Side::Attacker, Hex::new(0, 5)),
        ],
        1,
    );
    assert_eq!(tie.current(), Some(1)); // при равной скорости первым ходит атакующий
}

#[test]
fn stack_at_finds_alive_stacks_only() {
    let mut b = adjacent_duel();
    assert_eq!(b.stack_at(Hex::new(5, 5)), Some(0));
    assert_eq!(b.stack_at(Hex::new(6, 5)), Some(1));
    assert_eq!(b.stack_at(Hex::new(0, 0)), None);
    b.stacks[1].take_damage(1_000_000);
    assert_eq!(b.stack_at(Hex::new(6, 5)), None);
}

#[test]
fn reachable_respects_speed_and_obstacles() {
    let b = duel(5, 5, 1);
    let cells = b.reachable(0);
    assert!(cells.iter().all(|h| h.distance(Hex::new(0, 5)) <= 7));
    assert!(cells.contains(&Hex::new(7, 5)));
    assert!(!cells.contains(&Hex::new(8, 5)));
}

#[test]
fn attack_hurts_target_and_retaliation_hurts_attacker() {
    let mut b = adjacent_duel();
    let before_att = b.stacks[0].hp_pool;
    let before_def = b.stacks[1].hp_pool;
    b.apply(Action::Attack { from: Hex::new(5, 5), target: 1 }).unwrap();
    assert!(b.stacks[1].hp_pool < before_def);
    assert!(b.stacks[0].hp_pool < before_att);
}

#[test]
fn retaliation_only_once_between_own_turns() {
    // два рыцаря ходят раньше копейщиков: второй удар по копейщикам контрудара не получает
    let mut b = Battle::new(
        vec![
            Stack::new(KNIGHT, 5, Side::Attacker, Hex::new(5, 5)),
            Stack::new(SPEARMAN, 20, Side::Defender, Hex::new(6, 5)),
            Stack::new(KNIGHT, 5, Side::Attacker, Hex::new(7, 5)),
        ],
        1,
    );
    b.apply(Action::Attack { from: Hex::new(5, 5), target: 1 }).unwrap();
    assert!(b.stacks[0].hp_pool < b.stacks[0].initial_count * KNIGHT.hp, "первый удар получил контрудар");
    assert_eq!(b.current(), Some(2));
    b.apply(Action::Attack { from: Hex::new(7, 5), target: 1 }).unwrap();
    assert_eq!(b.stacks[2].hp_pool, b.stacks[2].initial_count * KNIGHT.hp, "второй удар контрудара не получил");
}

#[test]
fn pass_brings_the_next_turn_closer() {
    // рыцарь (скорость 7) ходит каждые 1/7, копейщик (4) каждые 1/4; пропуск укорачивает ожидание на 25 %
    let mut b = duel(5, 5, 1);
    b.apply(Action::Move { to: Hex::new(1, 5) }).unwrap(); // рыцарь: следующий ход в 2/7 ≈ 0,286
    assert_eq!(b.current(), Some(1)); // копейщик в 1/4 = 0,25 раньше
    b.apply(Action::Pass).unwrap(); // копейщик: 0,25 + 0,75/4 = 0,4375, а не 0,5
    assert_eq!(b.current(), Some(0));
    b.apply(Action::Move { to: Hex::new(2, 5) }).unwrap(); // рыцарь: 3/7 ≈ 0,4286 < 0,4375
    assert_eq!(b.current(), Some(0), "рыцарь ходит снова раньше копейщика");
}

#[test]
fn invalid_actions_are_rejected() {
    let mut b = adjacent_duel();
    assert_eq!(
        b.apply(Action::Move { to: Hex::new(14, 0) }),
        Err(ActionError::Unreachable)
    );
    assert_eq!(
        b.apply(Action::Attack { from: Hex::new(5, 5), target: 0 }),
        Err(ActionError::InvalidTarget)
    );
    assert_eq!(
        b.apply(Action::Attack { from: Hex::new(5, 5), target: 9 }),
        Err(ActionError::InvalidTarget)
    );
    let mut far = duel(5, 5, 1);
    assert_eq!(
        far.apply(Action::Attack { from: Hex::new(0, 5), target: 1 }),
        Err(ActionError::NotAdjacent)
    );
}

#[test]
fn good_morale_gives_extra_turn() {
    let mut b = duel(5, 5, 1);
    b.stacks[0].morale = 24; // шанс 24/24, срабатывает всегда
    assert_eq!(b.current(), Some(0));
    b.apply(Action::Pass).unwrap();
    assert_eq!(b.current(), Some(0)); // дополнительный ход
    b.apply(Action::Move { to: Hex::new(1, 5) }).unwrap();
    assert_eq!(b.current(), Some(1)); // только один дополнительный
}

#[test]
fn bad_morale_skips_turn() {
    let mut knight = Stack::new(KNIGHT, 5, Side::Attacker, Hex::new(0, 5));
    knight.morale = -24; // пропуск срабатывает всегда
    let spearman = Stack::new(SPEARMAN, 5, Side::Defender, Hex::new(14, 5));
    let mut b = Battle::new(vec![knight, spearman], 1);
    // рыцарь быстрее, но свой ход пропускает: первым ходит копейщик
    assert_eq!(b.current(), Some(1));
    b.apply(Action::Pass).unwrap();
    // и в следующем раунде рыцарь снова пропускает ход
    assert_eq!(b.current(), Some(1));
    assert_eq!(b.round, 2);
}

/// Стрелок слева на (0, 5) и копейщик справа на `enemy`.
fn archer_vs_spearman(enemy: Hex) -> Battle {
    Battle::new(
        vec![
            Stack::new(ARCHER, 10, Side::Attacker, Hex::new(0, 5)),
            Stack::new(SPEARMAN, 20, Side::Defender, enemy),
        ],
        1,
    )
}

#[test]
fn shot_hurts_target_without_retaliation_and_spends_a_shot() {
    let mut b = archer_vs_spearman(Hex::new(10, 5));
    let (att_hp, def_hp) = (b.stacks[0].hp_pool, b.stacks[1].hp_pool);
    b.apply(Action::Shoot { target: 1 }).unwrap();
    assert!(b.stacks[1].hp_pool < def_hp);
    assert_eq!(b.stacks[0].hp_pool, att_hp, "контратаки на выстрел нет");
    assert!(!b.stacks[1].retaliated);
    assert_eq!(b.stacks[0].shots_left, ARCHER.shots - 1);
}

#[test]
fn shooting_is_rejected_when_impossible() {
    // враг рядом
    let mut b = archer_vs_spearman(Hex::new(1, 5));
    assert_eq!(b.apply(Action::Shoot { target: 1 }), Err(ActionError::CannotShoot));
    // кончились выстрелы
    let mut b = archer_vs_spearman(Hex::new(10, 5));
    b.stacks[0].shots_left = 0;
    assert_eq!(b.apply(Action::Shoot { target: 1 }), Err(ActionError::CannotShoot));
    // не стрелок
    let mut b = duel(5, 5, 1);
    assert_eq!(b.apply(Action::Shoot { target: 1 }), Err(ActionError::CannotShoot));
    // стрелять в себя нельзя
    let mut b = archer_vs_spearman(Hex::new(10, 5));
    assert_eq!(b.apply(Action::Shoot { target: 0 }), Err(ActionError::InvalidTarget));
}

#[test]
fn can_shoot_depends_on_ammo_and_adjacent_enemies() {
    let b = archer_vs_spearman(Hex::new(10, 5));
    assert!(b.can_shoot(0));
    assert!(!b.can_shoot(1), "копейщик не стрелок");
    let near = archer_vs_spearman(Hex::new(1, 5));
    assert!(!near.can_shoot(0));
}

#[test]
fn shooter_melee_is_weaker_than_the_same_shot() {
    let mut shot = archer_vs_spearman(Hex::new(10, 5));
    shot.apply(Action::Shoot { target: 1 }).unwrap();
    let shot_damage = 200 - shot.stacks[1].hp_pool;

    // тот же стрелок, но враг рядом: бьёт в ближнем бою вдвое слабее (тот же seed)
    let mut melee = archer_vs_spearman(Hex::new(1, 5));
    melee.apply(Action::Attack { from: Hex::new(0, 5), target: 1 }).unwrap();
    let melee_damage = 200 - melee.stacks[1].hp_pool;
    assert!(melee_damage < shot_damage, "{melee_damage} должно быть меньше {shot_damage}");
}

#[test]
fn obstacles_block_standing_and_walking() {
    let rock = Hex::new(3, 5);
    let b = Battle::with_obstacles(
        vec![
            Stack::new(KNIGHT, 5, Side::Attacker, Hex::new(0, 5)),
            Stack::new(SPEARMAN, 5, Side::Defender, Hex::new(14, 5)),
        ],
        &[rock],
        1,
    );
    assert!(b.is_obstacle(rock));
    assert!(!b.reachable(0).contains(&rock));
    let mut b = b;
    assert_eq!(b.apply(Action::Move { to: rock }), Err(ActionError::Unreachable));
}

/// Сплошная стена в колонке 3, кроме прохода в ряду `gap`.
fn wall_with_gap(gap: i32) -> Vec<Hex> {
    (0..HEIGHT).filter(|&r| r != gap).map(|r| Hex::new(3, r)).collect()
}

#[test]
fn wall_forces_a_detour_through_the_gap() {
    let stacks = || {
        vec![
            Stack::new(KNIGHT, 5, Side::Attacker, Hex::new(0, 5)),
            Stack::new(SPEARMAN, 5, Side::Defender, Hex::new(14, 5)),
        ]
    };
    let beyond = Hex::new(4, 5);
    let open = Battle::new(stacks(), 1);
    assert!(open.reachable(0).contains(&beyond));
    // проход рядом: за стену дойти можно
    let near_gap = Battle::with_obstacles(stacks(), &wall_with_gap(6), 1);
    assert!(near_gap.reachable(0).contains(&beyond));
    // проход далеко: за стену за один ход не попасть
    let far_gap = Battle::with_obstacles(stacks(), &wall_with_gap(10), 1);
    assert!(!far_gap.reachable(0).contains(&beyond));
}

#[test]
fn ai_finds_its_way_through_a_wall() {
    for gap in [0, 5, 10] {
        for seed in 0..20 {
            let mut b = Battle::with_obstacles(
                vec![
                    Stack::new(KNIGHT, 30, Side::Attacker, Hex::new(0, 5)),
                    Stack::new(SPEARMAN, 5, Side::Defender, Hex::new(14, 5)),
                ],
                &wall_with_gap(gap),
                seed,
            );
            ai::play_out(&mut b);
            assert_eq!(
                b.outcome(),
                Outcome::Winner(Side::Attacker),
                "проход в ряду {gap}, seed {seed}: бой застрял"
            );
        }
    }
}

#[test]
fn ai_archers_shoot_from_afar() {
    let mut b = archer_vs_spearman(Hex::new(10, 5));
    let action = ai::choose_action(&b);
    assert_eq!(action, Action::Shoot { target: 1 });
    b.apply(action).unwrap();
}

#[test]
fn battles_with_archers_and_rocks_terminate_and_are_reproducible() {
    let run = |seed| {
        let mut b = Battle::with_obstacles(
            vec![
                Stack::new(KNIGHT, 8, Side::Attacker, Hex::new(0, 3)),
                Stack::new(ARCHER, 20, Side::Attacker, Hex::new(0, 5)),
                Stack::new(KNIGHT, 8, Side::Defender, Hex::new(14, 3)),
                Stack::new(ARCHER, 20, Side::Defender, Hex::new(14, 5)),
            ],
            &[Hex::new(6, 4), Hex::new(7, 5), Hex::new(8, 6)],
            seed,
        );
        ai::play_out(&mut b);
        (b.outcome(), b.round, b.stacks.iter().map(|s| s.hp_pool).collect::<Vec<_>>())
    };
    for seed in 0..50 {
        let first = run(seed);
        assert_ne!(first.0, Outcome::Ongoing);
        assert_eq!(first, run(seed), "seed {seed}");
    }
}
