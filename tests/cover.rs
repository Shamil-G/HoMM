//! Прикрытие цели от выстрела: отряды на линии огня снижают урон на 50 % × (их число / число в цели), не больше 50 %.
//! Урон фиксирован (разброс выключен), чтобы проценты проверялись точно.

use homm::battle::hex::Hex;
use homm::battle::unit::{Side, Stack, UnitType};
use homm::battle::{Action, Battle};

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

/// Стрелок (10 существ, урон выстрела 100) бьёт цель из 4 существ; `cover` — отряды на гексах между ними.
/// Возвращает урон выстрела и множитель прикрытия.
fn shot_with_cover(cover: &[(u32, Hex)]) -> (u32, u32) {
    let mut stacks = vec![
        Stack::new(kind(10, 20), 10, Side::Attacker, Hex::new(2, 5)),
        Stack::new(kind(1000, 0), 4, Side::Defender, Hex::new(8, 5)),
    ];
    for &(count, pos) in cover {
        stacks.push(Stack::new(kind(1000, 0), count, Side::Defender, pos));
    }
    let mut b = Battle::new(stacks, 1);
    let before = b.stacks[1].hp_pool;
    let pm = b.cover_permille(0, 1);
    b.apply(Action::Shoot { target: 1 }).unwrap();
    (before - b.stacks[1].hp_pool, pm)
}

#[test]
fn no_cover_no_penalty() {
    assert_eq!(shot_with_cover(&[]), (100, 1000));
}

#[test]
fn cover_equal_to_the_target_halves_the_damage() {
    assert_eq!(shot_with_cover(&[(4, Hex::new(5, 5))]), (50, 500));
}

#[test]
fn smaller_cover_hides_the_target_less() {
    assert_eq!(shot_with_cover(&[(2, Hex::new(5, 5))]), (75, 750)); // 50 % × 2/4 = 25 %
    assert_eq!(shot_with_cover(&[(1, Hex::new(5, 5))]), (87, 875)); // 12,5 %, округление вниз
}

#[test]
fn cover_larger_than_the_target_never_takes_more_than_half() {
    assert_eq!(shot_with_cover(&[(40, Hex::new(5, 5))]), (50, 500));
}

#[test]
fn several_covers_add_up_and_cover_off_the_line_does_not_count() {
    assert_eq!(shot_with_cover(&[(1, Hex::new(4, 5)), (1, Hex::new(6, 5))]), (75, 750));
    assert_eq!(shot_with_cover(&[(4, Hex::new(5, 2))]), (100, 1000));
}

#[test]
fn cover_next_to_the_target_still_covers() {
    assert_eq!(shot_with_cover(&[(4, Hex::new(7, 5))]), (50, 500));
}

#[test]
fn own_units_in_the_line_of_fire_cover_too() {
    // свой отряд вплотную к стрелку не мешает стрелять (рядом нет врага), но закрывает цель
    let stacks = vec![
        Stack::new(kind(10, 20), 10, Side::Attacker, Hex::new(2, 5)),
        Stack::new(kind(1000, 0), 4, Side::Defender, Hex::new(8, 5)),
        Stack::new(kind(1000, 0), 4, Side::Attacker, Hex::new(3, 5)),
    ];
    let mut b = Battle::new(stacks, 1);
    assert_eq!(b.cover_permille(0, 1), 500);
    let before = b.stacks[1].hp_pool;
    b.apply(Action::Shoot { target: 1 }).unwrap();
    assert_eq!(before - b.stacks[1].hp_pool, 50);
}
