//! Окно карты приключений: вид сверху в 2D. Логика карты и героя живёт в `homm::adventure`.

use crate::{fit_scale, mouse_logical, text_at, text_centered, L_H, L_W};
use homm::adventure::{foe_unit, Hero, Map, Object, Pos, Resource, Step, Terrain, DAILY_MOVEMENT};
use homm::battle::unit::UnitType;
use macroquad::prelude::*;
use std::collections::VecDeque;

const TILE: f32 = 32.0;
/// Высота верхней панели в логических пикселях.
const BAR: f32 = 88.0;
/// Секунд на один шаг героя.
const STEP_TIME: f32 = 0.12;

pub struct MapView {
    map: Map,
    hero: Hero,
    seed: u64,
    walk: VecDeque<Pos>,
    timer: f32,
    /// Где нарисован герой (левый верхний угол клетки, плавно догоняет клетку героя).
    shown: Vec2,
    message: String,
}

pub enum Event {
    Nothing,
    /// Герой напал на отряд на клетке `target`: нужен бой его армии `army` с `count` существами вида `foe`.
    Fight { target: Pos, seed: u64, army: Vec<(UnitType, u32)>, foe: UnitType, count: u32 },
}

/// Всё окно в логических координатах сцены (при другом соотношении сторон оно шире или выше сцены).
fn view_rect() -> Rect {
    let k = fit_scale();
    let (w, h) = (screen_width() / k, screen_height() / k);
    Rect::new(L_W / 2.0 - w / 2.0, L_H / 2.0 - h / 2.0, w, h)
}

fn hash(x: usize, y: usize) -> u32 {
    (x as u32).wrapping_mul(73_856_093) ^ (y as u32).wrapping_mul(19_349_663) ^ 0x9E37_79B9
}

impl MapView {
    pub fn new(seed: u64) -> Self {
        let map = Map::generate(seed, 48, 48);
        let hero = Hero::new(map.start);
        let shown = Self::tile_px(hero.pos);
        MapView {
            map,
            hero,
            seed,
            walk: VecDeque::new(),
            timer: 0.0,
            shown,
            message: "Click a tile to walk there. Space: end the day".to_owned(),
        }
    }

    fn tile_px(p: Pos) -> Vec2 {
        vec2(p.0 as f32 * TILE, p.1 as f32 * TILE)
    }

    /// Левый верхний угол видимой области в пикселях карты: следит за героем, не выходит за край.
    fn origin(&self) -> Vec2 {
        let (mw, mh) = (self.map.width as f32 * TILE, self.map.height as f32 * TILE);
        let view = view_rect();
        let (vw, vh) = (view.w, view.h - BAR);
        vec2(
            (self.shown.x + TILE / 2.0 - vw / 2.0).clamp(0.0, (mw - vw).max(0.0)),
            (self.shown.y + TILE / 2.0 - vh / 2.0).clamp(0.0, (mh - vh).max(0.0)),
        )
    }

    /// Левый верхний угол области карты (под панелью) в логических координатах.
    fn field_corner() -> Vec2 {
        let view = view_rect();
        vec2(view.x, view.y + BAR)
    }

    fn screen(&self, p: Pos) -> Vec2 {
        Self::tile_px(p) - self.origin() + Self::field_corner()
    }

    fn hovered(&self) -> Option<Pos> {
        let m = mouse_logical();
        let corner = Self::field_corner();
        if m.y < corner.y {
            return None;
        }
        let q = (m - corner + self.origin()) / TILE;
        let (x, y) = (q.x.floor(), q.y.floor());
        (x >= 0.0 && y >= 0.0 && (x as usize) < self.map.width && (y as usize) < self.map.height)
            .then_some((x as usize, y as usize))
    }

    /// Ввод и движение героя за один кадр.
    pub fn update(&mut self, dt: f32) -> Event {
        let target_px = Self::tile_px(self.hero.pos);
        self.shown += (target_px - self.shown) * (1.0 - (-12.0 * dt).exp());

        if self.walk.is_empty() {
            if is_key_pressed(KeyCode::Space) || is_key_pressed(KeyCode::Enter) {
                self.hero.next_day();
                self.message = format!("Day {}", self.hero.day);
            }
            if is_mouse_button_pressed(MouseButton::Left) {
                if let Some(tile) = self.hovered().filter(|&t| t != self.hero.pos) {
                    let plan = self.hero.plan(&self.map, tile);
                    if plan.is_empty() {
                        self.message = if self.hero.movement == 0 {
                            "No movement left: press Space to end the day".to_owned()
                        } else {
                            "Cannot get there".to_owned()
                        };
                    } else {
                        self.walk = plan.into();
                        self.timer = STEP_TIME;
                    }
                }
            }
            return Event::Nothing;
        }

        self.timer += dt;
        if self.timer < STEP_TIME {
            return Event::Nothing;
        }
        self.timer = 0.0;
        let next = self.walk.pop_front().expect("очередь шагов не пуста");
        match self.hero.advance(&mut self.map, next) {
            Step::Moved => {}
            Step::Picked(Object::Resource { kind, amount }) => {
                self.message = format!("Picked up {amount} {}", resource_name(kind));
            }
            Step::Picked(_) => {}
            Step::Fight { target } => {
                self.walk.clear();
                let id = (target.1 * self.map.width + target.0) as u64;
                let Some(Object::Monster { tier, count }) = self.map.object(target) else { return Event::Nothing };
                return Event::Fight {
                    target,
                    seed: self.seed.wrapping_mul(1_000_003).wrapping_add(id),
                    army: self.hero.army.clone(),
                    foe: foe_unit(tier),
                    count,
                };
            }
            Step::Blocked => self.walk.clear(),
        }
        Event::Nothing
    }

    /// Бой за клетку `target` закончен, у героя остались `survivors`.
    pub fn finish_fight(&mut self, target: Pos, won: bool, survivors: Vec<(UnitType, u32)>) {
        self.hero.report_battle(survivors);
        if won {
            self.hero.won(&mut self.map, target);
            self.message = "Victory! The path is open".to_owned();
        } else {
            self.hero.lost(&self.map);
            self.shown = Self::tile_px(self.hero.pos);
            self.message = "Defeat: the hero retreated to the start. Press Space to end the day".to_owned();
        }
        self.walk.clear();
    }

    pub fn draw(&self) {
        let origin = self.origin();
        let (x0, y0) = ((origin.x / TILE).floor() as usize, (origin.y / TILE).floor() as usize);
        let view = view_rect();
        let (x1, y1) = (
            (x0 + (view.w / TILE) as usize + 2).min(self.map.width),
            (y0 + ((view.h - BAR) / TILE) as usize + 2).min(self.map.height),
        );
        for y in y0..y1 {
            for x in x0..x1 {
                self.draw_tile((x, y));
            }
        }
        self.draw_path();
        let hero = self.shown - origin + Self::field_corner();
        draw_hero(hero);
        self.draw_bar();
    }

    fn draw_tile(&self, p: Pos) {
        let s = self.screen(p);
        let h = hash(p.0, p.1);
        let shade = 0.92 + (h % 16) as f32 / 100.0;
        let grass = Color::new(0.28 * shade, 0.52 * shade, 0.22 * shade, 1.0);
        match self.map.terrain(p) {
            Terrain::Grass => draw_rectangle(s.x, s.y, TILE, TILE, grass),
            Terrain::Forest => {
                draw_rectangle(s.x, s.y, TILE, TILE, grass);
                for k in 0..2u32 {
                    let (ox, oy) = (6.0 + ((h >> (k * 5)) % 14) as f32 + k as f32 * 8.0, 8.0 + ((h >> (k * 3 + 7)) % 8) as f32 + k as f32 * 6.0);
                    draw_rectangle(s.x + ox - 1.5, s.y + oy + 4.0, 3.0, 7.0, Color::new(0.30, 0.18, 0.08, 1.0));
                    draw_circle(s.x + ox, s.y + oy, 7.0, Color::new(0.10, 0.34, 0.14, 1.0));
                    draw_circle(s.x + ox - 2.0, s.y + oy - 2.0, 4.0, Color::new(0.16, 0.44, 0.19, 1.0));
                }
            }
            Terrain::Water => {
                draw_rectangle(s.x, s.y, TILE, TILE, Color::new(0.14 * shade, 0.32 * shade, 0.56 * shade, 1.0));
                let w = (h % 12) as f32;
                draw_line(s.x + 4.0 + w, s.y + 12.0, s.x + 14.0 + w, s.y + 12.0, 1.5, Color::new(0.55, 0.72, 0.9, 0.35));
                draw_line(s.x + 2.0, s.y + 24.0, s.x + 10.0, s.y + 24.0, 1.5, Color::new(0.55, 0.72, 0.9, 0.25));
            }
            Terrain::Rock => {
                draw_rectangle(s.x, s.y, TILE, TILE, Color::new(0.40 * shade, 0.38 * shade, 0.37 * shade, 1.0));
                draw_triangle(vec2(s.x + 4.0, s.y + 28.0), vec2(s.x + 16.0, s.y + 5.0), vec2(s.x + 28.0, s.y + 28.0), Color::new(0.55, 0.53, 0.50, 1.0));
                draw_triangle(vec2(s.x + 16.0, s.y + 5.0), vec2(s.x + 28.0, s.y + 28.0), vec2(s.x + 18.0, s.y + 28.0), Color::new(0.32, 0.30, 0.30, 1.0));
            }
        }
        if let Some(object) = self.map.object(p) {
            draw_object(s, object);
        }
    }

    /// Путь до клетки под мышью: белые точки — дойдёт сегодня, красные — позже.
    fn draw_path(&self) {
        if !self.walk.is_empty() {
            return;
        }
        let Some(tile) = self.hovered().filter(|&t| t != self.hero.pos) else { return };
        let Some(full) = self.map.path(self.hero.pos, tile) else { return };
        let today = self.hero.plan(&self.map, tile).len();
        for (i, &p) in full.iter().enumerate() {
            let c = self.screen(p) + vec2(TILE / 2.0, TILE / 2.0);
            let color = if i < today { Color::new(1.0, 1.0, 1.0, 0.85) } else { Color::new(0.95, 0.25, 0.2, 0.8) };
            draw_circle(c.x, c.y, 3.5, color);
        }
        let s = self.screen(tile);
        draw_rectangle_lines(s.x + 1.0, s.y + 1.0, TILE - 2.0, TILE - 2.0, 2.0, YELLOW);
    }

    fn draw_bar(&self) {
        let view = view_rect();
        draw_rectangle(view.x, view.y, view.w, BAR, Color::new(0.10, 0.08, 0.06, 1.0));
        draw_rectangle(view.x, view.y + BAR - 3.0, view.w, 3.0, Color::new(0.55, 0.40, 0.20, 1.0));
        let (left, top) = (view.x + 20.0, view.y);
        let h = &self.hero;
        let stats = format!(
            "Day {}    Movement {}/{}    Gold {}   Wood {}   Ore {}",
            h.day, h.movement, DAILY_MOVEMENT, h.gold, h.wood, h.ore
        );
        text_at(&stats, left, top + 26.0, 24.0, WHITE);
        text_at(&format!("Seed {}", self.seed), view.x + view.w - 130.0, top + 26.0, 22.0, GRAY);
        let info = match self.hovered().and_then(|p| self.map.object(p)) {
            Some(Object::Monster { tier, count }) => format!("Neutral army: {} x{count}", foe_unit(tier).name),
            Some(Object::Resource { kind, amount }) => format!("{amount} {}", resource_name(kind)),
            None => self.message.clone(),
        };
        text_at(&info, left, top + 52.0, 20.0, Color::new(0.9, 0.85, 0.6, 1.0));
        let army: Vec<String> = h.army.iter().map(|(kind, n)| format!("{} {n}", kind.name)).collect();
        text_at(&format!("Army: {}", army.join(", ")), left, top + 76.0, 20.0, Color::new(0.6, 0.75, 0.95, 1.0));
    }
}

fn resource_name(kind: Resource) -> &'static str {
    match kind {
        Resource::Gold => "gold",
        Resource::Wood => "wood",
        Resource::Ore => "ore",
    }
}

fn draw_object(s: Vec2, object: Object) {
    let c = s + vec2(TILE / 2.0, TILE / 2.0);
    match object {
        Object::Resource { kind: Resource::Gold, .. } => {
            draw_circle(c.x, c.y + 1.0, 9.0, Color::new(0.55, 0.40, 0.05, 1.0));
            draw_circle(c.x, c.y, 9.0, Color::new(0.95, 0.78, 0.15, 1.0));
            draw_circle(c.x - 2.0, c.y - 2.0, 4.0, Color::new(1.0, 0.93, 0.5, 1.0));
        }
        Object::Resource { kind: Resource::Wood, .. } => {
            for k in 0..3 {
                draw_rectangle(c.x - 11.0, c.y - 9.0 + k as f32 * 6.5, 22.0, 5.5, Color::new(0.50, 0.30, 0.12, 1.0));
                draw_circle(c.x + 11.0, c.y - 6.2 + k as f32 * 6.5, 2.8, Color::new(0.78, 0.58, 0.32, 1.0));
            }
        }
        Object::Resource { kind: Resource::Ore, .. } => {
            draw_poly(c.x, c.y, 5, 11.0, 20.0, Color::new(0.35, 0.42, 0.55, 1.0));
            draw_poly(c.x - 2.0, c.y - 2.0, 5, 6.0, 20.0, Color::new(0.6, 0.7, 0.85, 1.0));
        }
        Object::Monster { tier, .. } => {
            draw_circle(c.x, c.y + 2.0, 13.0, Color::new(0.0, 0.0, 0.0, 0.35));
            draw_circle(c.x, c.y, 13.0, Color::new(0.55, 0.10, 0.10, 1.0));
            draw_circle_lines(c.x, c.y, 13.0, 2.0, Color::new(0.95, 0.75, 0.3, 1.0));
            text_centered(&tier.to_string(), c.x, c.y + 6.0, 18, WHITE);
        }
    }
}

fn draw_hero(s: Vec2) {
    let c = s + vec2(TILE / 2.0, TILE / 2.0);
    draw_circle(c.x, c.y + 10.0, 11.0, Color::new(0.0, 0.0, 0.0, 0.35));
    draw_circle(c.x, c.y + 2.0, 12.0, Color::new(0.15, 0.30, 0.80, 1.0));
    draw_circle_lines(c.x, c.y + 2.0, 12.0, 2.0, Color::new(0.9, 0.9, 1.0, 1.0));
    draw_line(c.x + 4.0, c.y - 18.0, c.x + 4.0, c.y - 2.0, 2.0, Color::new(0.8, 0.8, 0.8, 1.0));
    draw_triangle(vec2(c.x + 4.0, c.y - 18.0), vec2(c.x + 16.0, c.y - 13.0), vec2(c.x + 4.0, c.y - 8.0), Color::new(0.2, 0.45, 1.0, 1.0));
}
