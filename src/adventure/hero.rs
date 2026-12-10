//! Герой на карте приключений: очки движения, сбор ресурсов, вход в бой.

use super::{Map, Object, Pos, Resource};
use crate::battle::unit::{UnitType, ARCHER, GRYPHON, SCOUT, SPEARMAN};

/// Очков движения в начале дня.
pub const DAILY_MOVEMENT: u32 = 24;

/// Армия героя в начале игры (до городов и найма): не больше восьми видов, по числу рядов боевой линии.
pub const START_ARMY: [(UnitType, u32); 4] = [(SPEARMAN, 30), (ARCHER, 12), (GRYPHON, 4), (SCOUT, 2)];

#[derive(Clone, Debug)]
pub struct Hero {
    /// Отряды героя: вид и число существ. Потери в бою остаются.
    pub army: Vec<(UnitType, u32)>,
    pub pos: Pos,
    pub movement: u32,
    pub day: u32,
    pub gold: u32,
    pub wood: u32,
    pub ore: u32,
}

/// Итог одного шага героя.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Step {
    Moved,
    /// Шагнул и подобрал предмет.
    Picked(Object),
    /// Впереди отряд: герой остался на месте, нужен бой за клетку `target`.
    Fight { target: Pos },
    /// Шаг невозможен: не хватает очков движения или клетка не соседняя/непроходима.
    Blocked,
}

impl Hero {
    pub fn new(start: Pos) -> Hero {
        Hero { army: START_ARMY.to_vec(), pos: start, movement: DAILY_MOVEMENT, day: 1, gold: 0, wood: 0, ore: 0 }
    }

    /// Начало нового дня: очки движения восстанавливаются.
    pub fn next_day(&mut self) {
        self.day += 1;
        self.movement = DAILY_MOVEMENT;
    }

    /// Часть кратчайшего пути до `target`, на которую хватит очков сегодня.
    /// Клетка с отрядом входит в путь, если до неё хватает очков: нападение движения не стоит.
    pub fn plan(&self, map: &Map, target: Pos) -> Vec<Pos> {
        let mut left = self.movement;
        let mut steps = Vec::new();
        for pos in map.path(self.pos, target).unwrap_or_default() {
            if matches!(map.object(pos), Some(Object::Monster { .. })) {
                steps.push(pos);
                break;
            }
            let cost = map.terrain(pos).cost().unwrap_or(u32::MAX);
            if cost > left {
                break;
            }
            left -= cost;
            steps.push(pos);
        }
        steps
    }

    /// Шаг на соседнюю клетку `next`.
    pub fn advance(&mut self, map: &mut Map, next: Pos) -> Step {
        let adjacent = self.pos.0.abs_diff(next.0) + self.pos.1.abs_diff(next.1) == 1;
        let Some(cost) = map.terrain(next).cost().filter(|_| adjacent) else {
            return Step::Blocked;
        };
        if matches!(map.object(next), Some(Object::Monster { .. })) {
            return Step::Fight { target: next };
        }
        if cost > self.movement {
            return Step::Blocked;
        }
        self.movement -= cost;
        self.pos = next;
        match map.take_object(next) {
            Some(object @ Object::Resource { kind, amount }) => {
                match kind {
                    Resource::Gold => self.gold += amount,
                    Resource::Wood => self.wood += amount,
                    Resource::Ore => self.ore += amount,
                }
                Step::Picked(object)
            }
            _ => Step::Moved,
        }
    }

    /// Итог боя для армии: остались только выжившие (раненые лечатся сразу).
    pub fn report_battle(&mut self, survivors: Vec<(UnitType, u32)>) {
        self.army = survivors.into_iter().filter(|&(_, n)| n > 0).collect();
    }

    /// Победа над отрядом на клетке `target`: отряд убран, герой встал на его место.
    pub fn won(&mut self, map: &mut Map, target: Pos) {
        map.take_object(target);
        self.pos = target;
    }

    /// Поражение: герой отступает на старт без очков движения, отряд остаётся.
    /// Если армия погибла целиком, герой получает стартовую (пока нет городов и найма).
    pub fn lost(&mut self, map: &Map) {
        self.pos = map.start;
        self.movement = 0;
        if self.army.is_empty() {
            self.army = START_ARMY.to_vec();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn map() -> Map {
        Map::generate(3, 48, 48)
    }

    /// Любая соседняя проходимая клетка без объекта.
    fn free_neighbour(m: &Map, p: Pos) -> Pos {
        [(1i64, 0i64), (0, 1), (-1, 0), (0, -1)]
            .into_iter()
            .filter_map(|(dx, dy)| {
                let (x, y) = (p.0 as i64 + dx, p.1 as i64 + dy);
                (x >= 0 && y >= 0 && (x as usize) < m.width && (y as usize) < m.height)
                    .then_some((x as usize, y as usize))
            })
            .find(|&q| m.passable(q) && m.object(q).is_none())
            .expect("у старта есть свободный сосед")
    }

    #[test]
    fn plan_never_exceeds_movement() {
        let m = map();
        let mut hero = Hero::new(m.start);
        for movement in [0, 1, 5, DAILY_MOVEMENT] {
            hero.movement = movement;
            for target in m.reachable(m.start, 60) {
                let steps = hero.plan(&m, target);
                let cost: u32 = steps
                    .iter()
                    .filter(|&&p| !matches!(m.object(p), Some(Object::Monster { .. })))
                    .map(|&p| m.terrain(p).cost().unwrap())
                    .sum();
                assert!(cost <= movement, "{target:?}: {cost} > {movement}");
            }
        }
    }

    #[test]
    fn walking_spends_movement_and_moves() {
        let mut m = map();
        let mut hero = Hero::new(m.start);
        let next = free_neighbour(&m, m.start);
        let cost = m.terrain(next).cost().unwrap();
        assert_eq!(hero.advance(&mut m, next), Step::Moved);
        assert_eq!(hero.pos, next);
        assert_eq!(hero.movement, DAILY_MOVEMENT - cost);
    }

    #[test]
    fn cannot_step_without_movement_or_far_away() {
        let mut m = map();
        let mut hero = Hero::new(m.start);
        let next = free_neighbour(&m, m.start);
        hero.movement = 0;
        assert_eq!(hero.advance(&mut m, next), Step::Blocked);
        assert_eq!(hero.pos, m.start);
        hero.movement = DAILY_MOVEMENT;
        let far = (m.start.0 + 2, m.start.1);
        assert_eq!(hero.advance(&mut m, far), Step::Blocked);
    }

    #[test]
    fn picking_up_resource_adds_to_stock() {
        let mut m = map();
        let (pos, kind, amount) = (0..m.height)
            .flat_map(|y| (0..m.width).map(move |x| (x, y)))
            .find_map(|p| match m.object(p) {
                Some(Object::Resource { kind, amount }) => Some((p, kind, amount)),
                _ => None,
            })
            .unwrap();
        let mut hero = Hero::new(m.start);
        let free = m.clone();
        let _ = free;
        // подводим героя к ресурсу пешком по плану
        hero.movement = 1000;
        let mut got = None;
        for step in hero.plan(&m, pos) {
            match hero.advance(&mut m, step) {
                Step::Picked(o) => got = Some(o),
                Step::Fight { .. } => return, // отряд на пути: другой тест проверяет бой
                _ => {}
            }
        }
        assert_eq!(got, Some(Object::Resource { kind, amount }));
        let stock = match kind {
            Resource::Gold => hero.gold,
            Resource::Wood => hero.wood,
            Resource::Ore => hero.ore,
        };
        assert!(stock >= amount);
        assert_eq!(m.object(pos), None);
    }

    #[test]
    fn monster_starts_fight_and_win_clears_it() {
        let mut m = map();
        let target = (0..m.height)
            .flat_map(|y| (0..m.width).map(move |x| (x, y)))
            .find(|&p| matches!(m.object(p), Some(Object::Monster { .. })))
            .unwrap();
        let mut hero = Hero::new(m.start);
        hero.movement = 1000;
        // идём к отряду; по пути могут встретиться другие — побеждаем их
        loop {
            let plan = hero.plan(&m, target);
            let step = *plan.first().expect("путь есть");
            match hero.advance(&mut m, step) {
                Step::Fight { target: t } => {
                    if t == target {
                        break;
                    }
                    hero.won(&mut m, t);
                }
                Step::Blocked => panic!("шаг отклонён"),
                _ => {}
            }
        }
        let before = hero.pos;
        assert_ne!(before, target, "при нападении герой остаётся на месте");
        hero.won(&mut m, target);
        assert_eq!(hero.pos, target);
        assert_eq!(m.object(target), None);
    }

    #[test]
    fn defeat_sends_hero_to_start_and_keeps_monster() {
        let mut m = map();
        let target = (0..m.height)
            .flat_map(|y| (0..m.width).map(move |x| (x, y)))
            .find(|&p| matches!(m.object(p), Some(Object::Monster { .. })))
            .unwrap();
        let mut hero = Hero::new((0, 0));
        hero.lost(&m);
        assert_eq!(hero.pos, m.start);
        assert_eq!(hero.movement, 0);
        assert!(m.object(target).is_some());
        let _ = &mut m;
    }

    #[test]
    fn battle_losses_stay_and_a_wiped_out_army_is_replaced_on_defeat() {
        let m = map();
        let mut hero = Hero::new(m.start);
        assert_eq!(hero.army, START_ARMY);
        hero.report_battle(vec![(SPEARMAN, 11), (ARCHER, 0), (SCOUT, 1)]);
        assert_eq!(hero.army, [(SPEARMAN, 11), (SCOUT, 1)]);
        hero.lost(&m);
        assert_eq!(hero.army, [(SPEARMAN, 11), (SCOUT, 1)], "остатки армии сохраняются");
        hero.report_battle(Vec::new());
        hero.lost(&m);
        assert_eq!(hero.army, START_ARMY);
    }

    #[test]
    fn next_day_restores_movement() {
        let mut hero = Hero::new((0, 0));
        hero.movement = 0;
        hero.next_day();
        assert_eq!((hero.day, hero.movement), (2, DAILY_MOVEMENT));
    }
}
