//! Бой героя с нейтральным отрядом: стартовая армия против каждой ступени (ИИ за обе стороны).

use homm::adventure::{foe_unit, Hero, Map, Object, Step, START_ARMY};
use homm::battle::scenarios::{attacker_survivors, encounter_plan};
use homm::battle::unit::Side;
use homm::battle::{ai, Battle, Outcome};

/// Доля побед героя в `runs` боях против `count` существ ступени `tier`.
fn win_rate(tier: u8, count: u32, runs: u64) -> f64 {
    let wins = (0..runs)
        .filter(|&seed| {
            let (stacks, obstacles) = encounter_plan(seed, &START_ARMY, foe_unit(tier), count);
            let mut battle = Battle::with_obstacles(stacks, &obstacles, seed);
            ai::play_out(&mut battle);
            battle.outcome() == Outcome::Winner(Side::Attacker)
        })
        .count();
    wins as f64 / runs as f64
}

#[test]
fn start_army_beats_the_weakest_neutral_stack() {
    // слабейший отряд ступени 1 (30 копейщиков) на любой расстановке препятствий
    assert_eq!(win_rate(1, 30, 20), 1.0);
}

#[test]
fn survivors_are_never_more_than_the_hero_brought() {
    for seed in 0..10 {
        let (stacks, obstacles) = encounter_plan(seed, &START_ARMY, foe_unit(1), 40);
        let mut battle = Battle::with_obstacles(stacks, &obstacles, seed);
        ai::play_out(&mut battle);
        let left = attacker_survivors(&battle);
        assert!(!left.is_empty() || battle.outcome() != Outcome::Winner(Side::Attacker), "seed {seed}");
        for (kind, n) in left {
            let brought = START_ARMY.iter().find(|(k, _)| k.name == kind.name).map(|&(_, n)| n).unwrap();
            assert!(n <= brought, "seed {seed}: {} {n} > {brought}", kind.name);
        }
    }
}

/// Весь цикл без окна: герой идёт к ближайшему отряду ступени 1, бой играет ИИ, результат попадает в армию и на карту.
#[test]
fn hero_walks_to_a_monster_fights_and_the_map_and_army_are_updated() {
    let mut map = Map::generate(1, 48, 48);
    let mut hero = Hero::new(map.start);
    hero.movement = 1000;
    let (target, count) = (0..map.height)
        .flat_map(|y| (0..map.width).map(move |x| (x, y)))
        .filter_map(|p| match map.object(p) {
            Some(Object::Monster { tier: 1, count }) => map.path_cost(map.start, p).map(|c| (c, p, count)),
            _ => None,
        })
        .min()
        .map(|(_, p, count)| (p, count))
        .expect("на карте есть достижимый отряд ступени 1");

    let mut attacked = None;
    while attacked.is_none() {
        let step = *hero.plan(&map, target).first().expect("путь к отряду есть");
        match hero.advance(&mut map, step) {
            Step::Fight { target: t } => attacked = Some(t),
            Step::Blocked => panic!("шаг отклонён"),
            Step::Moved | Step::Picked(_) => {}
        }
    }
    assert_eq!(attacked, Some(target));
    assert_ne!(hero.pos, target, "при нападении герой остаётся на месте");

    let (stacks, obstacles) = encounter_plan(7, &hero.army, foe_unit(1), count);
    let mut battle = Battle::with_obstacles(stacks, &obstacles, 7);
    ai::play_out(&mut battle);
    assert_ne!(battle.outcome(), Outcome::Ongoing);
    let survivors = attacker_survivors(&battle);
    hero.report_battle(survivors.clone());
    assert_eq!(hero.army, survivors);

    if battle.outcome() == Outcome::Winner(Side::Attacker) {
        hero.won(&mut map, target);
        assert_eq!((hero.pos, map.object(target)), (target, None));
        assert!(!hero.army.is_empty());
    } else {
        hero.lost(&map);
        assert_eq!(hero.pos, map.start);
        assert!(map.object(target).is_some(), "отряд остаётся");
        assert!(!hero.army.is_empty(), "армия не бывает пустой");
    }
    assert!(hero.army.iter().all(|&(_, n)| n > 0));
}
