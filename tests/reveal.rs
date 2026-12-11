//! Засада раскрывается, когда рядом с ней появляется или проходит вражеский отряд (не только при ударе).

use homm::battle::hex::Hex;
use homm::battle::unit::{Side, Stack, UnitType};
use homm::battle::{Action, Battle, Notice};

fn kind(speed: u32) -> UnitType {
    UnitType {
        name: "Test",
        hp: 10,
        attack: 5,
        defense: 5,
        dmg_min: 1,
        dmg_max: 1,
        speed,
        cost: 10,
        shots: 0,
        scout: false,
        wide: false,
    }
}

/// Засада защитника (индекс 1) на (6,5) за препятствием (7,5); атакующий (индекс 0) стоит в `start`.
fn setup(start: Hex, mover_speed: u32) -> Battle {
    let stacks = vec![
        Stack::new(kind(mover_speed), 5, Side::Attacker, start),
        Stack::new(kind(3), 5, Side::Defender, Hex::new(6, 5)).ambush(),
        Stack::new(kind(3), 5, Side::Defender, Hex::new(14, 0)),
    ];
    let b = Battle::with_obstacles(stacks, &[Hex::new(7, 5)], 1);
    assert!(b.stacks[1].hidden, "засада должна быть спрятана");
    b
}

#[test]
fn enemy_passing_next_to_the_ambush_reveals_it_even_if_it_stops_further() {
    // идёт вдоль ряда 6: проходит рядом с (6,5), останавливается в трёх клетках
    let mut b = setup(Hex::new(3, 6), 6);
    assert!(Hex::new(9, 6).distance(Hex::new(6, 5)) >= 3);
    b.apply(Action::Move { to: Hex::new(9, 6) }).unwrap();
    assert!(!b.stacks[1].hidden, "засада должна раскрыться");
    assert!(b.take_notices().contains(&Notice::Revealed(1)));
}

#[test]
fn enemy_stopping_next_to_the_ambush_reveals_it() {
    let mut b = setup(Hex::new(3, 6), 6);
    let beside = Hex::new(6, 6);
    assert_eq!(beside.distance(Hex::new(6, 5)), 1);
    b.apply(Action::Move { to: beside }).unwrap();
    assert!(!b.stacks[1].hidden);
}

#[test]
fn enemy_two_cells_away_does_not_reveal_it() {
    // ряд 7 на расстоянии 2 от (6,5)
    let mut b = setup(Hex::new(3, 7), 6);
    assert_eq!(Hex::new(6, 7).distance(Hex::new(6, 5)), 2);
    b.apply(Action::Move { to: Hex::new(9, 7) }).unwrap();
    assert!(b.stacks[1].hidden, "на расстоянии 2 засаду не видно");
    assert!(b.take_notices().is_empty());
}

#[test]
fn own_side_moving_next_to_its_ambush_does_not_reveal_it() {
    // защитник (свой для засады) идёт рядом с ней
    let stacks = vec![
        Stack::new(kind(3), 5, Side::Attacker, Hex::new(0, 0)),
        Stack::new(kind(3), 5, Side::Defender, Hex::new(6, 5)).ambush(),
        Stack::new(kind(6), 5, Side::Defender, Hex::new(3, 6)),
    ];
    let mut b = Battle::with_obstacles(stacks, &[Hex::new(7, 5)], 1);
    while b.current() != Some(2) {
        b.apply(Action::Pass).unwrap();
    }
    b.apply(Action::Move { to: Hex::new(5, 6) }).unwrap();
    assert!(b.stacks[1].hidden);
}

#[test]
fn attacking_from_a_hex_next_to_the_ambush_reveals_it() {
    // цель (индекс 2) стоит на (10,6); атакующий заходит к ней вдоль ряда 6 мимо засады
    let stacks = vec![
        Stack::new(kind(9), 5, Side::Attacker, Hex::new(3, 6)),
        Stack::new(kind(3), 5, Side::Defender, Hex::new(6, 5)).ambush(),
        Stack::new(kind(3), 5, Side::Defender, Hex::new(10, 6)),
    ];
    let mut b = Battle::with_obstacles(stacks, &[Hex::new(7, 5)], 1);
    b.apply(Action::Attack { from: Hex::new(9, 6), target: 2 }).unwrap();
    assert!(!b.stacks[1].hidden);
}
