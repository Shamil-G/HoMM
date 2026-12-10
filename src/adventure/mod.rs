//! Карта приключений без графики: генерация по seed, проходимость, пути героя.
//! Клетки квадратные, ходы в четырёх направлениях. Вся случайность идёт через `Rng`.

use crate::battle::rng::Rng;
use std::cmp::Reverse;
use std::collections::BinaryHeap;

mod hero;
pub use hero::{Hero, Step, DAILY_MOVEMENT, START_ARMY};

use crate::battle::unit::{UnitType, ALL_UNITS};

pub type Pos = (usize, usize);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Terrain {
    Grass,
    /// Проходим, но медленно.
    Forest,
    /// Непроходимы.
    Water,
    Rock,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Resource {
    Gold,
    Wood,
    Ore,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Object {
    Resource { kind: Resource, amount: u32 },
    /// Нейтральный отряд: чем дальше от старта, тем выше ступень. Вход в клетку запускает бой.
    Monster { tier: u8, count: u32 },
}

#[derive(Clone, Debug)]
pub struct Map {
    pub width: usize,
    pub height: usize,
    tiles: Vec<Terrain>,
    objects: Vec<Option<Object>>,
    pub start: Pos,
}

/// Минимальная доля проходимых клеток в главной области, иначе карта генерируется заново.
const MIN_OPEN_PERCENT: usize = 35;
const MAX_TIER: u8 = 5;

/// Из кого состоит нейтральный отряд ступени `tier` (1…5): существо того же уровня.
pub fn foe_unit(tier: u8) -> UnitType {
    ALL_UNITS[usize::from(tier.clamp(1, MAX_TIER)) - 1]
}

impl Terrain {
    /// Цена входа в клетку в очках движения, `None` — не пройти.
    pub fn cost(self) -> Option<u32> {
        match self {
            Terrain::Grass => Some(1),
            Terrain::Forest => Some(2),
            Terrain::Water | Terrain::Rock => None,
        }
    }
}

impl Map {
    pub fn generate(seed: u64, width: usize, height: usize) -> Map {
        assert!(width >= 8 && height >= 8, "карта слишком мала");
        let mut rng = Rng::new(seed);
        loop {
            let blocked = cave(&mut rng, width, height, 45);
            let wooded = cave(&mut rng, width, height, 45);
            let main = largest_open_area(&blocked, width, height);
            let open = main.iter().filter(|&&m| m).count();
            if open * 100 < width * height * MIN_OPEN_PERCENT {
                continue;
            }
            let tiles: Vec<Terrain> = (0..width * height)
                .map(|i| match (main[i], wooded[i]) {
                    (true, false) => Terrain::Grass,
                    (true, true) => Terrain::Forest,
                    (false, false) => Terrain::Rock,
                    (false, true) => Terrain::Water,
                })
                .collect();
            let start = (0..width * height)
                .filter(|&i| main[i])
                .map(|i| (i % width, i / width))
                .min_by_key(|&(x, y)| {
                    let dx = x as i64 - (width / 8) as i64;
                    let dy = y as i64 - (height / 2) as i64;
                    (dx * dx + dy * dy, y, x)
                })
                .expect("в главной области есть клетки");
            let mut map = Map { width, height, tiles, objects: vec![None; width * height], start };
            map.place_objects(&mut rng);
            return map;
        }
    }

    pub fn terrain(&self, (x, y): Pos) -> Terrain {
        self.tiles[y * self.width + x]
    }

    pub fn object(&self, (x, y): Pos) -> Option<Object> {
        self.objects[y * self.width + x]
    }

    /// Забрать предмет с клетки (ресурс подобран, отряд побеждён).
    pub fn take_object(&mut self, (x, y): Pos) -> Option<Object> {
        self.objects[y * self.width + x].take()
    }

    pub fn passable(&self, pos: Pos) -> bool {
        self.terrain(pos).cost().is_some()
    }

    /// Стоимость пути до каждой клетки от `from` и предыдущая клетка пути.
    /// Через клетку с отрядом пройти нельзя: в неё можно только войти, это конец пути.
    fn search(&self, from: Pos) -> (Vec<Option<u32>>, Vec<Option<usize>>) {
        let n = self.width * self.height;
        let mut dist: Vec<Option<u32>> = vec![None; n];
        let mut prev = vec![None; n];
        let mut heap = BinaryHeap::new();
        let s = from.1 * self.width + from.0;
        dist[s] = Some(0);
        heap.push(Reverse((0u32, s)));
        while let Some(Reverse((d, i))) = heap.pop() {
            if dist[i] != Some(d) {
                continue;
            }
            if i != s && matches!(self.objects[i], Some(Object::Monster { .. })) {
                continue;
            }
            for j in self.neighbours(i) {
                let Some(c) = self.tiles[j].cost() else { continue };
                if dist[j].is_none_or(|old| d + c < old) {
                    dist[j] = Some(d + c);
                    prev[j] = Some(i);
                    heap.push(Reverse((d + c, j)));
                }
            }
        }
        (dist, prev)
    }

    fn neighbours(&self, i: usize) -> impl Iterator<Item = usize> + '_ {
        let (x, y) = ((i % self.width) as i64, (i / self.width) as i64);
        [(1, 0), (0, -1), (-1, 0), (0, 1)].into_iter().filter_map(move |(dx, dy)| {
            let (nx, ny) = (x + dx, y + dy);
            let inside = nx >= 0 && ny >= 0 && (nx as usize) < self.width && (ny as usize) < self.height;
            inside.then(|| ny as usize * self.width + nx as usize)
        })
    }

    /// Цена кратчайшего пути от `from` до `to`, `None` — не дойти.
    pub fn path_cost(&self, from: Pos, to: Pos) -> Option<u32> {
        self.search(from).0[to.1 * self.width + to.0]
    }

    /// Кратчайший путь от `from` до `to` (без начальной клетки), `None` — не дойти.
    pub fn path(&self, from: Pos, to: Pos) -> Option<Vec<Pos>> {
        let (dist, prev) = self.search(from);
        let t = to.1 * self.width + to.0;
        dist[t]?;
        let mut path = Vec::new();
        let mut i = t;
        while let Some(p) = prev[i] {
            path.push((i % self.width, i / self.width));
            i = p;
        }
        path.reverse();
        Some(path)
    }

    /// Клетки, до которых хватит `budget` очков движения (начальная не входит).
    pub fn reachable(&self, from: Pos, budget: u32) -> Vec<Pos> {
        let s = from.1 * self.width + from.0;
        self.search(from)
            .0
            .iter()
            .enumerate()
            .filter(|&(i, d)| i != s && d.is_some_and(|d| d <= budget))
            .map(|(i, _)| (i % self.width, i / self.width))
            .collect()
    }

    fn place_objects(&mut self, rng: &mut Rng) {
        let (dist, _) = self.search(self.start);
        let far = dist.iter().flatten().copied().max().unwrap_or(1).max(1);
        for (i, d) in dist.iter().enumerate() {
            let Some(d) = *d else { continue };
            if d < 4 {
                continue;
            }
            if rng.chance(1, 40) {
                let tier = (1 + d * u32::from(MAX_TIER) / (far + 1)).min(u32::from(MAX_TIER)) as u8;
                let count = rng.range(3, 6) * (6 - u32::from(tier)) * 2;
                self.objects[i] = Some(Object::Monster { tier, count });
            } else if rng.chance(1, 25) {
                let (kind, amount) = match rng.range(0, 2) {
                    0 => (Resource::Gold, rng.range(2, 6) * 250),
                    1 => (Resource::Wood, rng.range(3, 8)),
                    _ => (Resource::Ore, rng.range(3, 8)),
                };
                self.objects[i] = Some(Object::Resource { kind, amount });
            }
        }
    }
}

/// Пещерная форма: случайная заливка, затем сглаживание «большинством соседей».
/// `true` — занятая клетка. Края карты считаются занятыми.
fn cave(rng: &mut Rng, w: usize, h: usize, fill_percent: u32) -> Vec<bool> {
    let mut cur: Vec<bool> = (0..w * h).map(|_| rng.chance(fill_percent, 100)).collect();
    for _ in 0..4 {
        let prev = cur.clone();
        for y in 0..h {
            for x in 0..w {
                let mut walls = 0;
                for dy in -1i64..=1 {
                    for dx in -1i64..=1 {
                        let (nx, ny) = (x as i64 + dx, y as i64 + dy);
                        let outside = nx < 0 || ny < 0 || nx >= w as i64 || ny >= h as i64;
                        if outside || prev[ny as usize * w + nx as usize] {
                            walls += 1;
                        }
                    }
                }
                cur[y * w + x] = walls >= 5;
            }
        }
    }
    cur
}

/// Метки клеток самой большой связной свободной области (по четырём направлениям).
fn largest_open_area(blocked: &[bool], w: usize, h: usize) -> Vec<bool> {
    let mut label = vec![usize::MAX; w * h];
    let mut sizes: Vec<usize> = Vec::new();
    for s in 0..w * h {
        if blocked[s] || label[s] != usize::MAX {
            continue;
        }
        let id = sizes.len();
        let mut size = 0;
        let mut stack = vec![s];
        label[s] = id;
        while let Some(i) = stack.pop() {
            size += 1;
            let (x, y) = (i % w, i / w);
            let mut next = Vec::with_capacity(4);
            if x > 0 { next.push(i - 1); }
            if x + 1 < w { next.push(i + 1); }
            if y > 0 { next.push(i - w); }
            if y + 1 < h { next.push(i + w); }
            for j in next {
                if !blocked[j] && label[j] == usize::MAX {
                    label[j] = id;
                    stack.push(j);
                }
            }
        }
        sizes.push(size);
    }
    let best = sizes.iter().enumerate().max_by_key(|&(i, &s)| (s, Reverse(i))).map(|(i, _)| i);
    label.iter().map(|&l| Some(l) == best).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    const SEEDS: std::ops::Range<u64> = 1..21;

    fn all(map: &Map) -> impl Iterator<Item = Pos> + '_ {
        (0..map.height).flat_map(move |y| (0..map.width).map(move |x| (x, y)))
    }

    /// Карта после победы над всеми отрядами: проходы свободны.
    fn cleared(map: &Map) -> Map {
        let mut m = map.clone();
        for p in all(map) {
            if matches!(m.object(p), Some(Object::Monster { .. })) {
                m.take_object(p);
            }
        }
        m
    }

    #[test]
    fn same_seed_same_map() {
        let a = Map::generate(7, 48, 48);
        let b = Map::generate(7, 48, 48);
        assert!(all(&a).all(|p| a.terrain(p) == b.terrain(p) && a.object(p) == b.object(p)));
        assert_eq!(a.start, b.start);
        let c = Map::generate(8, 48, 48);
        assert!(all(&a).any(|p| a.terrain(p) != c.terrain(p)));
    }

    #[test]
    fn start_is_passable_and_map_is_mostly_open() {
        for seed in SEEDS {
            let m = Map::generate(seed, 48, 48);
            assert!(m.passable(m.start));
            assert_eq!(m.object(m.start), None);
            let open = all(&m).filter(|&p| m.passable(p)).count();
            assert!(open * 100 >= 48 * 48 * MIN_OPEN_PERCENT, "seed {seed}: открыто {open}");
        }
    }

    #[test]
    fn every_passable_tile_and_object_is_reachable() {
        for seed in SEEDS {
            let m = Map::generate(seed, 48, 48);
            let free = cleared(&m);
            let reached = free.reachable(m.start, u32::MAX);
            for p in all(&m).filter(|&p| m.passable(p) && p != m.start) {
                assert!(reached.contains(&p), "seed {seed}: {p:?} недостижима");
            }
            assert!(all(&m).any(|p| m.object(p).is_some()), "seed {seed}: нет объектов");
        }
    }

    #[test]
    fn monsters_get_stronger_with_distance() {
        for seed in SEEDS {
            let m = Map::generate(seed, 48, 48);
            let free = cleared(&m);
            let mut found: Vec<(u32, u8)> = all(&m)
                .filter_map(|p| match m.object(p) {
                    Some(Object::Monster { tier, .. }) => Some((free.path_cost(m.start, p).unwrap(), tier)),
                    _ => None,
                })
                .collect();
            found.sort();
            assert!(found.windows(2).all(|w| w[0].1 <= w[1].1), "seed {seed}: {found:?}");
        }
    }

    #[test]
    fn path_matches_cost_and_obeys_rules() {
        let m = Map::generate(3, 48, 48);
        let target = all(&m)
            .filter(|&p| m.path_cost(m.start, p).is_some())
            .max_by_key(|&p| m.path_cost(m.start, p))
            .unwrap();
        let path = m.path(m.start, target).unwrap();
        assert_eq!(path.last(), Some(&target));
        let mut cur = m.start;
        let mut total = 0;
        for (i, &step) in path.iter().enumerate() {
            assert_eq!(cur.0.abs_diff(step.0) + cur.1.abs_diff(step.1), 1, "шаг не по соседней клетке");
            total += m.terrain(step).cost().expect("шаг по непроходимой клетке");
            let is_monster = matches!(m.object(step), Some(Object::Monster { .. }));
            assert!(!is_monster || i + 1 == path.len(), "путь идёт сквозь отряд");
            cur = step;
        }
        assert_eq!(Some(total), m.path_cost(m.start, target));
    }

    #[test]
    fn reachable_respects_budget() {
        let m = Map::generate(5, 48, 48);
        let near = m.reachable(m.start, 6);
        assert!(!near.is_empty());
        assert!(near.iter().all(|&p| m.path_cost(m.start, p).unwrap() <= 6));
        assert!(!near.contains(&m.start));
        assert!(m.reachable(m.start, 0).is_empty());
    }

    #[test]
    fn foe_unit_follows_the_tier() {
        let names: Vec<&str> = (1..=MAX_TIER).map(|t| foe_unit(t).name).collect();
        assert_eq!(names, ["Spearman", "Archer", "Gryphon", "Knight", "Zealot"]);
    }

    #[test]
    fn take_object_clears_tile() {
        let mut m = Map::generate(2, 48, 48);
        let p = all(&m).find(|&p| m.object(p).is_some()).unwrap();
        assert!(m.take_object(p).is_some());
        assert_eq!(m.object(p), None);
    }
}
