//! Готовые боевые сценарии для замеров и тестов.

use super::hex::Hex;
use super::rng::Rng;
use super::unit::{Side, Stack, UnitType, ARCHER, CHAMPION, GRYPHON, KNIGHT, SCOUT, SERAPH, SPEARMAN, ZEALOT};
use super::Battle;

/// Одинаковые армии с зеркальной расстановкой; у каждой отряд Gryphon сидит в засаде за препятствием.
/// Армия: 8 Knight, 20 Archer, 40 Spearman, 6 Gryphon (цена 8·300 + 20·100 + 40·60 + 6·200 = 8000).
pub fn mirror_match(seed: u64) -> Battle {
    let army = |side: Side, col: i32, cover: Hex| {
        vec![
            Stack::new(KNIGHT, 8, side, Hex::new(col, 4)),
            Stack::new(ARCHER, 20, side, Hex::new(col, 5)),
            Stack::new(SPEARMAN, 40, side, Hex::new(col, 6)),
            Stack::new(GRYPHON, 6, side, cover).ambush(),
        ]
    };
    let mut stacks = army(Side::Attacker, 0, Hex::new(4, 2));
    stacks.extend(army(Side::Defender, 14, Hex::new(10, 2)));
    let obstacles = [Hex::new(4, 1), Hex::new(10, 1), Hex::new(7, 4), Hex::new(7, 6)];
    Battle::with_obstacles(stacks, &obstacles, seed)
}

/// Игрок расставляет свою армию в колонках 0..=PLAYER_ZONE_MAX_COL.
pub const PLAYER_ZONE_MAX_COL: i32 = 2;

/// Засаду игрок ставит дальше: в колонках 0..=AMBUSH_MAX_COL, но только рядом с препятствием.
pub const AMBUSH_MAX_COL: i32 = 6;

/// Армия каждой стороны в бою из окна: все семь видов (по уровням), примерно по 1200–1800 стоимости на вид, и разведчики.
const ARMY: [(UnitType, u32); 8] = [
    (SPEARMAN, 30),
    (ARCHER, 12),
    (GRYPHON, 6),
    (KNIGHT, 4),
    (ZEALOT, 3),
    (CHAMPION, 2),
    (SERAPH, 1),
    (SCOUT, 4),
];

/// Ряды стартовой линии (колонка 0 у атакующих, колонка 14 у защитников).
const START_ROWS: [i32; 8] = [2, 3, 4, 5, 6, 7, 8, 9];

/// Размер отряда, сидящего в засаде.
const AMBUSH_COUNT: u32 = 10;

fn army(side: Side, col: i32) -> Vec<Stack> {
    ARMY.iter()
        .zip(START_ROWS)
        .map(|(&(kind, count), row)| {
            let stack = Stack::new(kind, count, side, Hex::new(col, row));
            if kind.scout {
                stack.with_pre_battle_move()
            } else {
                stack
            }
        })
        .collect()
}

/// Гексы, достижимые из `start` в обход препятствий.
fn flood(start: Hex, obstacles: &[Hex]) -> Vec<Hex> {
    let mut found = vec![start];
    let mut head = 0;
    while head < found.len() {
        let h = found[head];
        head += 1;
        for n in h.neighbors() {
            if n.in_bounds() && !obstacles.contains(&n) && !found.contains(&n) {
                found.push(n);
            }
        }
    }
    found
}

/// Одна попытка случайной расстановки: препятствия в колонках 1..=13 (крайние колонки 0 и 14 свободны),
/// все стартовые гексы связаны проходом, каждая засада стоит у препятствия. `None` — не вышло.
fn try_layout(rng: &mut Rng) -> Option<(Vec<Stack>, Vec<Hex>)> {
    let mut stacks = army(Side::Attacker, 0);
    stacks.extend(army(Side::Defender, 14));
    let mut obstacles: Vec<Hex> = Vec::new();
    let wanted = rng.range(7, 11) as usize;
    while obstacles.len() < wanted {
        let h = Hex::new(rng.range(1, 13) as i32, rng.range(0, 10) as i32);
        if !obstacles.contains(&h) {
            obstacles.push(h);
        }
    }
    let reach = flood(stacks[0].pos, &obstacles);
    if stacks.iter().any(|s| !reach.contains(&s.pos)) {
        return None;
    }
    for (side, cols) in [(Side::Attacker, 3..=6), (Side::Defender, 8..=11)] {
        let taken: Vec<Hex> = stacks.iter().map(|s| s.pos).collect();
        let cover: Vec<Hex> = cols
            .flat_map(|col| (0..super::hex::HEIGHT).map(move |row| Hex::new(col, row)))
            .filter(|h| {
                !obstacles.contains(h) && !taken.contains(h) && h.neighbors().iter().any(|n| obstacles.contains(n)) && reach.contains(h)
            })
            .collect();
        if cover.is_empty() {
            return None;
        }
        let pos = cover[rng.range(0, cover.len() as u32 - 1) as usize];
        stacks.push(Stack::new(SPEARMAN, AMBUSH_COUNT, side, pos).ambush());
    }
    Some((stacks, obstacles))
}

/// Бой из игрового окна: у каждой стороны все семь видов и засада. Препятствия и места засад
/// случайные (зависят от `seed`), крайние колонки свободны. Возвращает отряды и препятствия.
pub fn skirmish_plan(seed: u64) -> (Vec<Stack>, Vec<Hex>) {
    for attempt in 0..1000u64 {
        let mut rng = Rng::new(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) ^ attempt.wrapping_mul(0xD1B5_4A32_D192_ED03) ^ 0x5EED);
        if let Some(plan) = try_layout(&mut rng) {
            return plan;
        }
    }
    // запасной вариант: открытое поле без засад
    let mut stacks = army(Side::Attacker, 0);
    stacks.extend(army(Side::Defender, 14));
    (stacks, Vec::new())
}

pub fn skirmish(seed: u64) -> Battle {
    let (stacks, obstacles) = skirmish_plan(seed);
    Battle::with_obstacles(stacks, &obstacles, seed)
}

/// Можно ли двигать отряд при расстановке: любой свой, включая засаду.
pub fn is_placeable(stack: &Stack) -> bool {
    stack.side == Side::Attacker
}

/// Ставит отряд `idx` игрока на `to` в зоне расстановки (засаду: рядом с препятствием, до колонки
/// `AMBUSH_MAX_COL`). Если там стоит другой отряд игрока того же рода, они меняются местами.
/// `false` — нельзя (чужая зона, препятствие, нет укрытия, чужой отряд).
pub fn try_place(plan: &mut [Stack], obstacles: &[Hex], idx: usize, to: Hex) -> bool {
    if !is_placeable(&plan[idx]) || !to.in_bounds() || obstacles.contains(&to) {
        return false;
    }
    let hidden = plan[idx].hidden;
    let max_col = if hidden { AMBUSH_MAX_COL } else { PLAYER_ZONE_MAX_COL };
    if to.col > max_col || (hidden && !to.neighbors().iter().any(|n| obstacles.contains(n))) {
        return false;
    }
    match plan.iter().position(|s| s.pos == to) {
        None => {
            plan[idx].pos = to;
            true
        }
        Some(other) if other != idx && is_placeable(&plan[other]) && plan[other].hidden == hidden => {
            let old = plan[idx].pos;
            plan[idx].pos = to;
            plan[other].pos = old;
            true
        }
        Some(_) => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn positions(plan: &(Vec<Stack>, Vec<Hex>)) -> Vec<Hex> {
        plan.0.iter().map(|s| s.pos).collect()
    }

    #[test]
    fn plan_is_deterministic_and_varies_with_seed() {
        let (a, b) = (skirmish_plan(1), skirmish_plan(1));
        assert_eq!((positions(&a), &a.1), (positions(&b), &b.1));
        assert!((2..12).any(|seed| skirmish_plan(seed).1 != a.1), "поле не зависит от seed");
    }

    #[test]
    fn plan_is_valid_for_many_seeds() {
        for seed in 0..60 {
            let (stacks, obstacles) = skirmish_plan(seed);
            assert!(obstacles.iter().all(|h| (1..=13).contains(&h.col) && h.in_bounds()), "seed {seed}: препятствие в крайней колонке");
            assert!(obstacles.is_empty() || (7..=11).contains(&obstacles.len()), "seed {seed}: {} препятствий", obstacles.len());
            for side in [Side::Attacker, Side::Defender] {
                let kinds: Vec<&str> = stacks.iter().filter(|s| s.side == side && !s.hidden).map(|s| s.kind.name).collect();
                assert_eq!(kinds.len(), 8, "seed {seed}");
                assert!(kinds.contains(&"Scout"), "seed {seed}: нет разведчика");
                assert!(crate::battle::unit::ALL_UNITS.iter().all(|u| kinds.contains(&u.name)), "seed {seed}: нет вида");
                assert_eq!(stacks.iter().filter(|s| s.side == side && s.hidden).count(), 1, "seed {seed}: нужна одна засада");
            }
            let mut spots: Vec<Hex> = stacks.iter().map(|s| s.pos).collect();
            spots.sort_by_key(|h| (h.col, h.row));
            spots.dedup();
            assert_eq!(spots.len(), stacks.len(), "seed {seed}: два отряда на одном гексе");
            assert!(stacks.iter().all(|s| !obstacles.contains(&s.pos)), "seed {seed}: отряд на препятствии");
            let reach = flood(stacks[0].pos, &obstacles);
            assert!(stacks.iter().all(|s| reach.contains(&s.pos)), "seed {seed}: отряд отрезан");
            let battle = Battle::with_obstacles(stacks, &obstacles, seed);
            assert_eq!(battle.stacks.iter().filter(|s| s.hidden).count(), 2, "seed {seed}: засада без укрытия");
        }
    }

    #[test]
    fn placement_respects_the_zone_and_swaps_own_stacks() {
        let (mut plan, obstacles) = skirmish_plan(3);
        let (first, second) = (0, 1);
        let p1 = plan[second].pos;
        let free = (0..11).map(|row| Hex::new(1, row)).find(|h| !obstacles.contains(h) && !plan.iter().any(|s| s.pos == *h)).unwrap();
        assert!(try_place(&mut plan, &obstacles, first, free));
        assert_eq!(plan[first].pos, free);
        // обмен местами с другим своим отрядом
        assert!(try_place(&mut plan, &obstacles, first, p1));
        assert_eq!((plan[first].pos, plan[second].pos), (p1, free));
        // нельзя: за пределы зоны, чужая колонка, на самого себя
        assert!(!try_place(&mut plan, &obstacles, first, Hex::new(PLAYER_ZONE_MAX_COL + 1, 5)));
        assert!(!try_place(&mut plan, &obstacles, first, Hex::new(14, 5)));
        let me = plan[first].pos;
        assert!(!try_place(&mut plan, &obstacles, first, me));
        // чужие отряды двигать нельзя
        let enemy = plan.iter().position(|s| s.side == Side::Defender).unwrap();
        assert!(!try_place(&mut plan, &obstacles, enemy, free));
    }

    #[test]
    fn own_ambush_is_placed_only_next_to_an_obstacle_within_its_zone() {
        let (mut plan, obstacles) = skirmish_plan(3);
        let ambush = plan.iter().position(|s| s.side == Side::Attacker && s.hidden).unwrap();
        let cover = |h: &Hex| h.neighbors().iter().any(|n| obstacles.contains(n));
        let spot = |ok: bool| {
            (0..=AMBUSH_MAX_COL + 2)
                .flat_map(|c| (0..11).map(move |r| Hex::new(c, r)))
                .find(|h| !obstacles.contains(h) && !plan.iter().any(|s| s.pos == *h) && cover(h) == ok && (ok == (h.col <= AMBUSH_MAX_COL)))
                .unwrap()
        };
        let good = spot(true);
        assert!(try_place(&mut plan, &obstacles, ambush, good));
        assert_eq!(plan[ambush].pos, good);
        let bare = (0..11).map(|r| Hex::new(0, r)).find(|h| !obstacles.contains(h) && !plan.iter().any(|s| s.pos == *h) && !cover(h)).unwrap();
        assert!(!try_place(&mut plan, &obstacles, ambush, bare), "без укрытия засады нет");
        // обычный отряд не меняется местами с засадой
        let at = plan[ambush].pos;
        assert!(!try_place(&mut plan, &obstacles, 0, at));
        let battle = Battle::with_obstacles(plan, &obstacles, 3);
        assert!(battle.stacks[ambush].hidden);
    }

    #[test]
    fn obstacle_hex_is_refused_and_moved_army_makes_a_valid_battle() {
        let (mut plan, obstacles) = skirmish_plan(5);
        // препятствий в зоне может не быть: проверяем отказ искусственным списком
        let fake = [Hex::new(1, 0)];
        assert!(!try_place(&mut plan, &fake, 0, Hex::new(1, 0)));
        let target = (0..11).map(|row| Hex::new(2, row)).find(|h| !obstacles.contains(h) && !plan.iter().any(|s| s.pos == *h)).unwrap();
        assert!(try_place(&mut plan, &obstacles, 0, target));
        let battle = Battle::with_obstacles(plan, &obstacles, 5);
        assert_eq!(battle.stacks[0].pos, target);
    }
}
