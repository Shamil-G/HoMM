//! Бой героя с нейтральным отрядом: стартовая армия против каждой ступени (ИИ за обе стороны).

use homm::adventure::{foe_unit, START_ARMY};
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
