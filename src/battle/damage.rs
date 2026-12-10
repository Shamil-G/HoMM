//! Формула урона: разброс по существам, поправка за атаку/защиту, удача.

use super::rng::Rng;
use super::unit::Stack;

/// Поправка за разницу атаки и защиты в тысячных: +5% за очко (максимум +300%),
/// -2.5% за очко (максимум -70%).
fn multiplier_permille(att: &Stack, def: &Stack) -> u32 {
    let a = att.attack();
    let d = def.defense();
    if a >= d {
        1000 + 50 * (a - d).min(60)
    } else {
        1000 - 25 * (d - a).min(28)
    }
}

/// Полная поправка в тысячных. Стрелок в ближнем бою (`ranged == false`) бьёт вдвое слабее.
fn total_permille(att: &Stack, def: &Stack, ranged: bool) -> u32 {
    let modifier = multiplier_permille(att, def);
    if !ranged && att.kind.shots > 0 {
        modifier / 2
    } else {
        modifier
    }
}

fn expected(att: &Stack, def: &Stack, ranged: bool) -> f64 {
    let avg = f64::from(att.dmg_min() + att.dmg_max()) / 2.0;
    avg * f64::from(att.count()) * f64::from(total_permille(att, def, ranged)) / 1000.0
}

/// Средний урон ближнего боя без удачи: для ИИ и оценок.
pub fn expected_damage(att: &Stack, def: &Stack) -> f64 {
    expected(att, def, false)
}

/// Средний урон выстрела без удачи.
pub fn expected_shot_damage(att: &Stack, def: &Stack) -> f64 {
    expected(att, def, true)
}

/// Урон одной атаки ближнего боя: каждое существо бросает свой урон, затем поправка и удача.
pub fn roll_damage(att: &Stack, def: &Stack, rng: &mut Rng) -> u32 {
    roll(att, def, rng, false)
}

/// Урон выстрела.
pub fn roll_shot_damage(att: &Stack, def: &Stack, rng: &mut Rng) -> u32 {
    roll(att, def, rng, true)
}

fn roll(att: &Stack, def: &Stack, rng: &mut Rng, ranged: bool) -> u32 {
    let mut base: u64 = 0;
    for _ in 0..att.count() {
        base += u64::from(rng.range(att.dmg_min(), att.dmg_max()));
    }
    let mut dmg = (base * u64::from(total_permille(att, def, ranged)) / 1000) as u32;
    if att.luck > 0 && rng.chance(att.luck as u32, 24) {
        dmg *= 2;
    } else if att.luck < 0 && rng.chance(att.luck.unsigned_abs(), 24) {
        dmg /= 2;
    }
    dmg.max(1)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::battle::hex::Hex;
    use crate::battle::unit::{Side, UnitType};

    fn fixed(attack: u32, defense: u32) -> UnitType {
        UnitType {
            name: "Test",
            hp: 10,
            attack,
            defense,
            dmg_min: 5,
            dmg_max: 5,
            speed: 5,
            cost: 1,
            shots: 0,
            scout: false,
            wide: false,
        }
    }

    fn pair(att_attack: u32, def_defense: u32) -> (Stack, Stack) {
        (
            Stack::new(fixed(att_attack, 0), 10, Side::Attacker, Hex::new(0, 0)),
            Stack::new(fixed(0, def_defense), 10, Side::Defender, Hex::new(1, 0)),
        )
    }

    #[test]
    fn equal_stats_no_modifier() {
        let (a, d) = pair(5, 5);
        assert_eq!(roll_damage(&a, &d, &mut Rng::new(1)), 50);
    }

    #[test]
    fn attack_advantage_adds_five_percent_per_point() {
        let (a, d) = pair(15, 5);
        assert_eq!(roll_damage(&a, &d, &mut Rng::new(1)), 75);
    }

    #[test]
    fn defense_advantage_subtracts_two_and_half_percent_per_point() {
        let (a, d) = pair(5, 15);
        assert_eq!(roll_damage(&a, &d, &mut Rng::new(1)), 37);
    }

    #[test]
    fn modifier_is_capped() {
        let (a, d) = pair(500, 0);
        assert_eq!(roll_damage(&a, &d, &mut Rng::new(1)), 200); // 50 * 4
        let (a, d) = pair(0, 500);
        assert_eq!(roll_damage(&a, &d, &mut Rng::new(1)), 15); // 50 * 0.3
    }

    #[test]
    fn luck_doubles_and_bad_luck_halves() {
        let (mut a, d) = pair(5, 5);
        a.luck = 24; // всегда срабатывает
        assert_eq!(roll_damage(&a, &d, &mut Rng::new(1)), 100);
        a.luck = -24;
        assert_eq!(roll_damage(&a, &d, &mut Rng::new(1)), 25);
    }

    #[test]
    fn shooter_is_half_as_strong_in_melee_but_not_when_shooting() {
        let (mut a, d) = pair(5, 5);
        a.kind.shots = 12; // 10 существ по 5 урона = 50
        assert_eq!(roll_shot_damage(&a, &d, &mut Rng::new(1)), 50);
        assert_eq!(roll_damage(&a, &d, &mut Rng::new(1)), 25);
        assert_eq!(expected_shot_damage(&a, &d), 50.0);
        assert_eq!(expected_damage(&a, &d), 25.0);
    }

    #[test]
    fn expected_damage_matches_fixed_roll() {
        let (a, d) = pair(15, 5);
        assert_eq!(expected_damage(&a, &d), 75.0);
    }
}
