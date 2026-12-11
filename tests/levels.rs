//! Опыт и уровни: опыт за убитых, улучшения (авто и по выбору человека), бонус армии, наводка разведчика.

use homm::battle::hex::Hex;
use homm::battle::unit::{Side, Stack, UnitType, Upgrade, SCOUT};
use homm::battle::{xp_for_level, Action, ActionError, Battle, ARMY_LEVEL};

fn kind(hp: u32, speed: u32, shots: u32) -> UnitType {
    UnitType { name: "Test", hp, attack: 5, defense: 5, dmg_min: 10, dmg_max: 10, speed, cost: 10, shots, scout: false, wide: false }
}

/// Сильный отряд атакующих (индекс 0) рядом со слабым вражеским (индекс 1, 3 существа по 10 HP, цена 10); индекс 2 — свой, 3 — второй вражеский.
fn kill_setup() -> Battle {
    Battle::new(
        vec![
            Stack::new(kind(10, 7, 0), 100, Side::Attacker, Hex::new(5, 5)),
            Stack::new(kind(10, 3, 0), 3, Side::Defender, Hex::new(6, 5)),
            Stack::new(kind(10, 3, 0), 3, Side::Attacker, Hex::new(0, 0)),
            Stack::new(kind(10, 3, 0), 3, Side::Defender, Hex::new(14, 0)), // бой продолжается после гибели первого
        ],
        1,
    )
}

const KILL: Action = Action::Attack { from: Hex { col: 5, row: 5 }, target: 1 };

#[test]
fn level_thresholds_double() {
    assert_eq!([1, 2, 3].map(xp_for_level), [500, 1500, 3500]);
}

#[test]
fn killing_enemies_gives_experience_equal_to_their_cost() {
    let mut b = kill_setup();
    b.apply(KILL).unwrap();
    assert!(!b.stacks[1].is_alive());
    assert_eq!((b.stacks[0].xp, b.stacks[0].level), (30, 0));
    assert_eq!(b.stacks[1].xp, 0, "убитый опыта не получает");
}

#[test]
fn a_new_level_takes_the_first_upgrade_automatically() {
    let mut b = kill_setup();
    b.stacks[0].xp = 490;
    b.apply(KILL).unwrap();
    assert_eq!(b.stacks[0].level, 1);
    assert_eq!((b.stacks[0].atk_bonus, b.stacks[0].def_bonus), (1, 0));
    assert!(b.pending_upgrade().is_none());
}

#[test]
fn a_human_side_chooses_the_upgrade_and_the_battle_waits() {
    let mut b = kill_setup();
    b.set_manual_side(Some(Side::Attacker));
    b.stacks[0].xp = 490;
    b.apply(KILL).unwrap();
    let (idx, options) = b.pending_upgrade().expect("ждёт выбора");
    assert_eq!((idx, options), (0, [Upgrade::Attack, Upgrade::Defense, Upgrade::Damage]));
    assert_eq!(b.apply(Action::Pass), Err(ActionError::ChooseUpgrade));
    assert_eq!(b.apply(Action::Choose { index: 3 }), Err(ActionError::InvalidTarget));
    b.apply(Action::Choose { index: 2 }).unwrap();
    assert_eq!((b.stacks[0].dmg_bonus, b.stacks[0].atk_bonus), (1, 0));
    assert!(b.pending_upgrade().is_none());
    b.apply(Action::Pass).unwrap();
}

#[test]
fn switching_off_the_human_side_resolves_waiting_choices() {
    let mut b = kill_setup();
    b.set_manual_side(Some(Side::Attacker));
    b.stacks[0].xp = 490;
    b.apply(KILL).unwrap();
    b.set_manual_side(None);
    assert!(b.pending_upgrade().is_none());
    assert_eq!(b.stacks[0].atk_bonus, 1);
}

#[test]
fn the_enemy_side_never_waits_for_a_choice() {
    let mut b = kill_setup();
    b.set_manual_side(Some(Side::Defender)); // человек за защитников, а опыт получает атакующий
    b.stacks[0].xp = 490;
    b.apply(KILL).unwrap();
    assert!(b.pending_upgrade().is_none());
    assert_eq!(b.stacks[0].atk_bonus, 1);
}

#[test]
fn reaching_the_army_level_boosts_every_living_stack_of_the_side_once() {
    let mut b = kill_setup();
    b.stacks[0].level = ARMY_LEVEL - 1;
    b.stacks[0].xp = xp_for_level(ARMY_LEVEL) - 10;
    b.apply(KILL).unwrap();
    assert_eq!(b.stacks[0].level, ARMY_LEVEL);
    // своя армия: +1 к атаке и защите у обоих живых отрядов (у первого ещё улучшение за уровень)
    assert_eq!((b.stacks[2].atk_bonus, b.stacks[2].def_bonus), (1, 1));
    assert_eq!((b.stacks[0].atk_bonus, b.stacks[0].def_bonus), (2, 1));
    // враг не затронут
    assert_eq!((b.stacks[1].atk_bonus, b.stacks[1].def_bonus), (0, 0));
}

#[test]
fn upgrades_change_the_damage() {
    let mut b = kill_setup();
    let base = homm::battle::damage::expected_damage(&b.stacks[0], &b.stacks[1]);
    b.stacks[0].atk_bonus = 2;
    let more_attack = homm::battle::damage::expected_damage(&b.stacks[0], &b.stacks[1]);
    b.stacks[0].dmg_bonus = 1;
    let more_damage = homm::battle::damage::expected_damage(&b.stacks[0], &b.stacks[1]);
    assert!(base < more_attack && more_attack < more_damage, "{base} {more_attack} {more_damage}");
    // защита цели гасит урон
    b.stacks[1].def_bonus = 4;
    assert!(homm::battle::damage::expected_damage(&b.stacks[0], &b.stacks[1]) < more_damage);
}

/// Стрелок (10 существ, выстрел 100) бьёт цель на (8, 5); `scout` — разведчик атакующих на `at`.
fn shot_with_scout(scout: Stack) -> (u32, Battle) {
    let stacks = vec![
        Stack::new(kind(10, 5, 20), 10, Side::Attacker, Hex::new(2, 5)),
        Stack::new(kind(1000, 3, 0), 4, Side::Defender, Hex::new(8, 5)),
        scout,
    ];
    let mut b = Battle::new(stacks, 1);
    while b.current() != Some(0) {
        b.apply(Action::Pass).unwrap();
    }
    let before = b.stacks[1].hp_pool;
    b.apply(Action::Shoot { target: 1 }).unwrap();
    (before - b.stacks[1].hp_pool, b)
}

#[test]
fn spot_range_upgrade_extends_the_boost_and_scout_defense_grows() {
    let far = || Stack::new(SCOUT, 1, Side::Attacker, Hex::new(13, 5)); // расстояние 5 от цели
    assert_eq!(shot_with_scout(far()).0, 100, "дальше 4 клеток наводки нет");
    let mut upgraded = far();
    Upgrade::SpotRange.apply(&mut upgraded);
    assert_eq!(shot_with_scout(upgraded).0, 115, "с улучшением дальности на 5 клетках +15 %");
    let mut scout = Stack::new(SCOUT, 1, Side::Attacker, Hex::new(0, 0));
    Upgrade::Defense.apply(&mut scout);
    assert_eq!(scout.defense(), SCOUT.defense + 1);
}

#[test]
fn a_scout_earns_experience_for_the_shot_it_boosted() {
    let (_, b) = shot_with_scout(Stack::new(SCOUT, 1, Side::Attacker, Hex::new(9, 5)));
    // выстрел 100 → 175 по существам с 1000 HP и ценой 10: весь усиленный урон идёт в опыт разведчика
    assert_eq!(b.stacks[2].xp, 175 * 10 / 1000);
    assert_eq!(b.stacks[0].xp, 0, "стрелок никого не убил");
}
