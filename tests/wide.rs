//! Крупные отряды (два гекса): голова и хвост, ход, удар через хвост, обстрел, расстановка.

use homm::battle::ai;
use homm::battle::hex::Hex;
use homm::battle::scenarios;
use homm::battle::unit::{Side, Stack, UnitType, SERAPH, SPEARMAN};
use homm::battle::{Action, ActionError, Battle, Outcome};

fn wide_archer() -> UnitType {
    UnitType { name: "Wide archer", shots: 5, ..SERAPH }
}

/// Серафим атакующих (ходит первым: он самый быстрый) головой на `head`, хвост слева, и копейщики врага.
fn seraph_vs(head: Hex, enemies: &[Hex], obstacles: &[Hex]) -> Battle {
    let mut stacks = vec![Stack::new(SERAPH, 3, Side::Attacker, head)];
    stacks.extend(enemies.iter().map(|&h| Stack::new(SPEARMAN, 20, Side::Defender, h)));
    Battle::with_obstacles(stacks, obstacles, 1)
}

#[test]
fn a_wide_stack_blocks_both_cells() {
    let b = seraph_vs(Hex::new(5, 5), &[Hex::new(12, 5)], &[]);
    assert!(b.is_occupied(Hex::new(5, 5)) && b.is_occupied(Hex::new(4, 5)) && !b.is_occupied(Hex::new(6, 5)));
    assert_eq!((b.stack_at(Hex::new(4, 5)), b.stack_at(Hex::new(5, 5))), (Some(0), Some(0)));
}

#[test]
fn moving_east_puts_the_tail_behind_and_moving_west_flips_it() {
    let mut b = seraph_vs(Hex::new(5, 5), &[Hex::new(14, 0)], &[]);
    b.apply(Action::Move { to: Hex::new(8, 5) }).unwrap();
    let s = &b.stacks[0];
    assert_eq!((s.pos, s.tail(), s.facing), (Hex::new(8, 5), Some(Hex::new(7, 5)), 0));
    // следующий ход серафима (он быстрее копейщика): шаг на запад ставит хвост справа и разворачивает отряд
    assert_eq!(b.current(), Some(0));
    b.apply(Action::Move { to: Hex::new(6, 5) }).unwrap();
    let s = &b.stacks[0];
    assert_eq!((s.pos, s.tail(), s.facing), (Hex::new(6, 5), Some(Hex::new(7, 5)), 3));
}

#[test]
fn every_reachable_head_has_room_for_the_whole_body() {
    let obstacles = [Hex::new(7, 4), Hex::new(8, 5), Hex::new(7, 6), Hex::new(9, 3), Hex::new(3, 5)];
    let enemies = [Hex::new(10, 5), Hex::new(2, 7)];
    let base = seraph_vs(Hex::new(5, 5), &enemies, &obstacles);
    let heads = base.reachable(0);
    assert!(heads.len() > 10);
    for to in heads {
        let mut b = base.clone();
        b.apply(Action::Move { to }).unwrap_or_else(|e| panic!("{to:?}: {e:?}"));
        let s = &b.stacks[0];
        assert_eq!(s.pos, to);
        for c in s.cells() {
            assert!(c.in_bounds() && !b.is_obstacle(c), "{to:?}: клетка {c:?} занята препятствием или вне поля");
            assert_eq!(b.stack_at(c), Some(0), "{to:?}: в клетке {c:?} кто-то ещё");
        }
    }
}

#[test]
fn the_body_cannot_stand_on_obstacles_or_other_stacks() {
    // справа от (6,5) стоят препятствие и враг: голова на (6,5) вместе с хвостом (5,5) возможна, на (9,5) — нет места
    let b = seraph_vs(Hex::new(5, 5), &[Hex::new(8, 5)], &[Hex::new(7, 4)]);
    let heads = b.reachable(0);
    assert!(heads.contains(&Hex::new(6, 5)));
    assert!(!heads.contains(&Hex::new(8, 5)), "голова на чужом гексе");
    // голова у самого края с хвостом за полем не помещается, пока не развернуться к краю
    let edge = seraph_vs(Hex::new(1, 5), &[Hex::new(14, 0)], &[]);
    let to_edge = edge.reachable(0);
    assert!(to_edge.contains(&Hex::new(0, 5)), "на запад хвост уходит направо: у края помещается");
    let mut b = edge.clone();
    assert_eq!(b.apply(Action::Move { to: Hex::new(0, 5) }), Ok(()));
    assert_eq!(b.stacks[0].tail(), Some(Hex::new(1, 5)));
}

#[test]
fn a_strike_through_the_tail_works_and_the_target_must_touch_some_cell() {
    // враг рядом с хвостом (4,5), не с головой (5,5)
    let mut b = seraph_vs(Hex::new(5, 5), &[Hex::new(3, 5)], &[]);
    assert!(b.positions_to_strike(0, 1, &b.reachable(0), true).contains(&Hex::new(5, 5)));
    b.apply(Action::Attack { from: Hex::new(5, 5), target: 1 }).unwrap();
    assert!(b.stacks[1].hp_pool < 20 * SPEARMAN.hp, "враг получил урон");
    // далёкий враг недосягаем с места
    let mut far = seraph_vs(Hex::new(5, 5), &[Hex::new(12, 5)], &[]);
    assert_eq!(far.apply(Action::Attack { from: Hex::new(5, 5), target: 1 }), Err(ActionError::NotAdjacent));
}

#[test]
fn a_hit_on_the_tail_side_is_a_rear_hit() {
    let b = seraph_vs(Hex::new(5, 5), &[Hex::new(3, 5)], &[]);
    let (me, seraph) = (&b.stacks[1], &b.stacks[0]);
    let front = ai::bonus(me, seraph, Hex::new(6, 5)); // со стороны головы
    let rear = ai::bonus(me, seraph, Hex::new(3, 5)); // со стороны хвоста
    assert_eq!(front, 1.0);
    assert!(rear > 1.0, "удар в хвост сильнее: {rear}");
}

#[test]
fn an_enemy_next_to_the_tail_stops_a_wide_archer_from_shooting() {
    let stacks = vec![
        Stack::new(wide_archer(), 2, Side::Attacker, Hex::new(5, 5)),
        Stack::new(SPEARMAN, 10, Side::Defender, Hex::new(3, 5)), // у хвоста
        Stack::new(SPEARMAN, 10, Side::Defender, Hex::new(12, 0)),
    ];
    let mut b = Battle::new(stacks, 1);
    assert!(!b.can_shoot(0));
    b.stacks[1].hp_pool = 0;
    assert!(b.can_shoot(0));
}

#[test]
fn a_small_stack_next_to_the_tail_of_a_wide_target_can_hit_it() {
    // копейщик атакующих (ходит первым при равных: делаем его быстрым) бьёт серафима обороны по хвосту
    let fast = UnitType { speed: 12, ..SPEARMAN };
    let stacks = vec![
        Stack::new(fast, 20, Side::Attacker, Hex::new(6, 5)),
        Stack::new(SERAPH, 3, Side::Defender, Hex::new(9, 5)), // хвост (10,5)
    ];
    let mut b = Battle::new(stacks, 1);
    let tail_side = Hex::new(11, 5);
    let reach = b.reachable(0);
    assert!(b.positions_to_strike(0, 1, &reach, true).contains(&Hex::new(8, 5)), "со стороны головы");
    b.apply(Action::Move { to: Hex::new(8, 5) }).unwrap();
    assert!(!b.is_occupied(tail_side));
}

#[test]
fn full_skirmishes_with_wide_units_always_finish() {
    for seed in 0..25 {
        let mut b = scenarios::skirmish(seed);
        assert!(b.stacks.iter().filter(|s| s.kind.wide).count() >= 4, "по два крупных у каждой стороны");
        ai::play_out(&mut b);
        assert_ne!(b.outcome(), Outcome::Ongoing, "seed {seed}");
        let live: Vec<&Stack> = b.stacks.iter().filter(|s| s.is_alive()).collect();
        let mut cells: Vec<Hex> = live.iter().flat_map(|s| s.cells()).collect();
        let n = cells.len();
        cells.sort_by_key(|h| (h.col, h.row));
        cells.dedup();
        assert_eq!(cells.len(), n, "seed {seed}: отряды наложились");
        assert!(live.iter().flat_map(|s| s.cells()).all(|c| c.in_bounds() && !b.is_obstacle(c)), "seed {seed}");
    }
}

#[test]
fn start_lines_put_the_tails_at_the_edges() {
    let (stacks, _) = scenarios::skirmish_plan(3);
    for s in stacks.iter().filter(|s| s.kind.wide) {
        let edge = if s.side == Side::Attacker { 0 } else { 14 };
        assert_eq!(s.tail().unwrap().col, edge, "{} {:?}", s.kind.name, s.side);
    }
}

#[test]
fn wide_units_are_placed_with_the_tail_inside_the_zone() {
    let (mut plan, obstacles) = scenarios::skirmish_plan(3);
    let seraph = plan.iter().position(|s| s.side == Side::Attacker && s.kind.name == "Seraph").unwrap();
    let champion = plan.iter().position(|s| s.side == Side::Attacker && s.kind.name == "Champion").unwrap();
    let free = |plan: &[Stack], col: i32| {
        (0..11).map(|row| Hex::new(col, row)).find(|&h| {
            let tail = Hex::new(col - 1, h.row);
            ![h, tail].iter().any(|c| obstacles.contains(c) || plan.iter().any(|s| s.occupies(*c)))
        })
    };
    // голова в колонке 0 оставила бы хвост за полем; в колонке 3 — вне зоны
    assert!(!scenarios::try_place(&mut plan, &obstacles, seraph, Hex::new(0, 0)));
    assert!(!scenarios::try_place(&mut plan, &obstacles, seraph, Hex::new(3, 0)));
    let spot = free(&plan, 2).expect("в колонке 2 есть место");
    assert!(scenarios::try_place(&mut plan, &obstacles, seraph, spot));
    assert_eq!(plan[seraph].pos, spot);
    // на занятые клетки нельзя, два крупных меняются местами
    let (a, b) = (plan[seraph].pos, plan[champion].pos);
    assert!(scenarios::try_place(&mut plan, &obstacles, seraph, b));
    assert_eq!((plan[seraph].pos, plan[champion].pos), (b, a));
    // обычный отряд на клетку крупного не меняется
    let knight = plan.iter().position(|s| s.side == Side::Attacker && s.kind.name == "Knight").unwrap();
    let seraph_head = plan[seraph].pos;
    assert!(!scenarios::try_place(&mut plan, &obstacles, knight, seraph_head));
    let battle = Battle::with_obstacles(plan, &obstacles, 3);
    assert_eq!(battle.outcome(), Outcome::Ongoing);
}
