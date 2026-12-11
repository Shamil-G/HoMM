//! Трёхмерный вид боя: поле из шестигранных плит, препятствия, отряды-модели, эффекты. Состояние (положения,
//! рывки, дрожь, стрелы, искры) то же, что у плоского вида: пиксели сцены делятся на `HEX_SIZE` и дают единицы
//! гекса, в которых лежит мир (x вправо, z к зрителю, y вверх). Подписи рисуются сверху плоскими.

use crate::gfx3d::{shade, Cam, Geo};
use crate::models3d::{self, Pose};
use crate::scenery::{self, DecalKind, ObstacleKind};
use crate::skinned::{self, Anim};
use crate::{figure_count, fit_scale, side_color, stack_center, App, HEX_SIZE, L_H, L_W, ORIGIN};
use crate::{fx, scenarios, text_centered};
use homm::battle::hex::{Hex, HEIGHT, WIDTH};
use homm::battle::unit::Stack;
use macroquad::prelude::*;
use std::f32::consts::{FRAC_PI_3, PI};

/// Толщина плиты: верх поля лежит на этой высоте.
const TILE_H: f32 = 0.2;
/// Радиус плитки с небольшим зазором, в котором видна тёмная сетка.
const TILE_R: f32 = 0.95;

pub fn camera() -> Cam {
    Cam { position: vec3(17.5, 34.0, 33.0), target: vec3(17.5, 0.0, 3.0), fovy: 0.6 }
}

/// Пиксели плоской сцены → единицы гекса (x, z).
pub fn world(p: Vec2) -> Vec2 {
    (p - ORIGIN) / HEX_SIZE
}

/// Центр верха гекса в мире.
fn top(h: Hex) -> Vec3 {
    let (x, z) = h.xy();
    vec3(x, TILE_H, z)
}

/// Гекс, чей центр ближе всего к точке земли `g` (x, z), если она лежит внутри плитки.
pub fn nearest_hex(g: Vec2) -> Option<Hex> {
    (0..HEIGHT)
        .flat_map(|row| (0..WIDTH).map(move |col| Hex::new(col, row)))
        .map(|h| {
            let (x, z) = h.xy();
            (h, (vec2(x, z) - g).length())
        })
        .filter(|&(_, d)| d <= 1.0)
        .min_by(|a, b| a.1.total_cmp(&b.1))
        .map(|(h, _)| h)
}

/// Точка земли (x, z) под точкой окна.
pub fn ground_under(cam: &Cam, mx: f32, my: f32, w: f32, h: f32) -> Option<Vec2> {
    cam.ground_point(mx, my, w, h, TILE_H)
}

pub fn mouse_ground() -> Option<Vec2> {
    let (mx, my) = mouse_position();
    ground_under(&camera(), mx, my, screen_width(), screen_height())
}

pub fn hex_under_mouse() -> Option<Hex> {
    mouse_ground().and_then(nearest_hex)
}

/// Точка окна (пиксели) → логические координаты сцены.
fn to_logical(p: Vec2) -> Vec2 {
    let k = fit_scale();
    vec2((p.x - screen_width() / 2.0) / k + L_W / 2.0, (p.y - screen_height() / 2.0) / k + L_H / 2.0)
}

/// Точка мира → логические координаты сцены.
fn logical(p: Vec3) -> Option<Vec2> {
    camera().project(p, screen_width(), screen_height()).map(to_logical)
}

fn mixc(a: Color, b: Color, t: f32) -> Color {
    Color::new(a.r + (b.r - a.r) * t, a.g + (b.g - a.g) * t, a.b + (b.b - a.b) * t, a.a + (b.a - a.a) * t)
}

/// Верх шестигранной плитки: веер, цвет уже со светом (плитки лежат плашмя).
fn hex_fan(geo: &mut Geo, c: Vec3, r: f32, color: Color) {
    geo.flat_disc(c, r, r, 6, FRAC_PI_3 / 2.0, color);
}

fn draw_ground(app: &App, geo: &mut Geo) {
    // стол под полем и деревянная рамка
    let (x0, x1, z0, z1) = (-1.6, 26.7, -1.7, 16.6);
    geo.flat_quad(vec3(-14.0, -0.02, -9.0), vec3(40.0, -0.02, -9.0), vec3(40.0, -0.02, 26.0), vec3(-14.0, -0.02, 26.0), Color::new(0.07, 0.10, 0.08, 1.0));
    let wood = Color::new(0.45, 0.30, 0.15, 1.0);
    let (mx, mz) = ((x0 + x1) / 2.0, (z0 + z1) / 2.0);
    geo.cuboid(vec3(mx, 0.12, z0), vec3(x1 - x0 + 0.6, 0.5, 0.6), 0.0, wood);
    geo.cuboid(vec3(mx, 0.12, z1), vec3(x1 - x0 + 0.6, 0.5, 0.6), 0.0, wood);
    geo.cuboid(vec3(x0, 0.12, mz), vec3(0.6, 0.5, z1 - z0), 0.0, wood);
    geo.cuboid(vec3(x1, 0.12, mz), vec3(0.6, 0.5, z1 - z0), 0.0, wood);
    // земля под плитками
    geo.flat_quad(vec3(x0, 0.0, z0), vec3(x1, 0.0, z0), vec3(x1, 0.0, z1), vec3(x0, 0.0, z1), Color::new(0.10, 0.18, 0.09, 1.0));
    let (dark, light) = (Color::new(0.15, 0.30, 0.13, 1.0), Color::new(0.30, 0.47, 0.19, 1.0));
    for row in 0..HEIGHT {
        for col in 0..WIDTH {
            let h = Hex::new(col, row);
            let t = top(h);
            let tone = mixc(dark, light, (scenery::tile_shade(app.seed, col, row) + 1.0) / 2.0);
            hex_fan(geo, t - vec3(0.0, 0.03, 0.0), 1.0, Color::new(0.04, 0.10, 0.04, 1.0));
            hex_fan(geo, t, TILE_R, shade(tone, Vec3::Y));
        }
    }
    // мелкие детали: трава, камешки, цветы (в препятствиях их нет)
    for row in 0..HEIGHT {
        for col in 0..WIDTH {
            let h = Hex::new(col, row);
            if app.battle.is_obstacle(h) {
                continue;
            }
            for d in scenery::decals(app.seed, col, row) {
                draw_decal(geo, top(h) + vec3(d.dx, 0.0, d.dy), d.kind, d.v);
            }
        }
    }
}

fn draw_decal(geo: &mut Geo, p: Vec3, kind: DecalKind, v: f32) {
    match kind {
        DecalKind::Tuft => {
            let blade = mixc(Color::new(0.22, 0.42, 0.14, 1.0), Color::new(0.45, 0.62, 0.25, 1.0), v);
            let h = 0.16 + 0.1 * v;
            for k in 0..3 {
                let a = k as f32 * 2.1 + v * 6.0;
                let lean = vec3(a.cos() * 0.07, 0.0, a.sin() * 0.07);
                let side = vec3(-a.sin() * 0.025, 0.0, a.cos() * 0.025);
                geo.tri_n(p - side, p + side, p + vec3(0.0, h, 0.0) + lean, Vec3::Y, blade);
            }
        }
        DecalKind::Pebble => {
            let r = 0.045 + 0.04 * v;
            geo.ellipsoid(p + vec3(0.0, r * 0.5, 0.0), vec3(r * 1.3, r, r), 6, Color::new(0.55, 0.55, 0.52, 1.0));
        }
        DecalKind::Flower => {
            let petal = match (v * 4.0) as u32 {
                0 => Color::new(0.97, 0.97, 0.92, 1.0),
                1 => Color::new(0.98, 0.85, 0.30, 1.0),
                2 => Color::new(0.93, 0.50, 0.65, 1.0),
                _ => Color::new(0.60, 0.70, 0.98, 1.0),
            };
            geo.cuboid(p + vec3(0.0, 0.06, 0.0), vec3(0.015, 0.12, 0.015), 0.0, Color::new(0.20, 0.38, 0.12, 1.0));
            geo.ellipsoid(p + vec3(0.0, 0.13, 0.0), vec3(0.06, 0.035, 0.06), 6, petal);
        }
    }
}

fn draw_obstacle(geo: &mut Geo, h: Hex, kind: ObstacleKind, seed: u64) {
    let c = top(h);
    let jitter = scenery::unit(seed, i64::from(h.col), i64::from(h.row), 5);
    geo.flat_disc(c + vec3(0.1, 0.01, 0.1), 0.8, 0.7, 14, 0.0, Color::new(0.0, 0.0, 0.0, 0.3));
    match kind {
        ObstacleKind::Pine => {
            geo.frustum(c, 0.11, 0.08, 0.55, 8, Color::new(0.45, 0.29, 0.14, 1.0));
            for (k, (y, r, g)) in [(0.35, 0.78, 0.40), (0.85, 0.62, 0.48), (1.3, 0.44, 0.56)].into_iter().enumerate() {
                let _ = k;
                geo.frustum(c + vec3(0.0, y, 0.0), r, 0.0, 0.95, 9, Color::new(0.10, g, 0.14, 1.0));
            }
        }
        ObstacleKind::Boulder => {
            let r = 0.62 + 0.1 * jitter;
            geo.ellipsoid(c + vec3(0.0, r * 0.55, 0.0), vec3(r, r * 0.72, r * 0.88), 12, Color::new(0.52, 0.52, 0.56, 1.0));
            geo.ellipsoid(c + vec3(0.42, 0.17, 0.3), vec3(0.28, 0.2, 0.25), 8, Color::new(0.46, 0.46, 0.50, 1.0));
            geo.ellipsoid(c + vec3(-0.3, 0.1, 0.4), vec3(0.3, 0.1, 0.16), 8, Color::new(0.28, 0.50, 0.20, 1.0));
        }
        ObstacleKind::Bush => {
            let leaf = Color::new(0.16, 0.45, 0.15, 1.0);
            for (dx, dz, r) in [(-0.3, 0.1, 0.4), (0.3, 0.1, 0.4), (0.0, -0.2, 0.46), (-0.1, 0.3, 0.36)] {
                geo.ellipsoid(c + vec3(dx, r * 0.8, dz), vec3(r, r * 0.85, r), 9, leaf);
            }
            for (dx, dy, dz) in [(-0.25, 0.7, 0.3), (0.25, 0.55, 0.25), (0.05, 0.85, -0.2)] {
                geo.ellipsoid(c + vec3(dx, dy, dz), vec3(0.06, 0.06, 0.06), 6, Color::new(0.85, 0.15, 0.2, 1.0));
            }
        }
    }
}

/// Подсветка клеток: зона расстановки, достижимые гексы, выбранный отряд, подсказка хода.
fn draw_highlights(app: &App, geo: &mut Geo) {
    let lift = vec3(0.0, 0.012, 0.0);
    let reach = if app.placing {
        Vec::new()
    } else {
        app.battle.current().map(|i| app.battle.reachable_as_seen(i)).unwrap_or_default()
    };
    let ambush_selected = app.selected.is_some_and(|i| app.plan[i].hidden);
    let wide_selected = app.selected.is_some_and(|i| app.plan[i].kind.wide);
    for row in 0..HEIGHT {
        for col in 0..WIDTH {
            let h = Hex::new(col, row);
            if app.battle.is_obstacle(h) {
                continue;
            }
            let c = top(h) + lift;
            let in_zone = if ambush_selected {
                col <= scenarios::AMBUSH_MAX_COL && app.battle.has_cover(h)
            } else if wide_selected {
                (1..=scenarios::PLAYER_ZONE_MAX_COL).contains(&col)
            } else {
                col <= scenarios::PLAYER_ZONE_MAX_COL
            };
            if app.placing && in_zone {
                geo.flat_disc(c, TILE_R, TILE_R, 6, FRAC_PI_3 / 2.0, Color::new(0.3, 0.55, 1.0, 0.28));
                geo.flat_ring(c, TILE_R - 0.07, 0.07, 6, FRAC_PI_3 / 2.0, Color::new(0.55, 0.78, 1.0, 0.8));
            }
            if reach.contains(&h) {
                geo.flat_disc(c, TILE_R, TILE_R, 6, FRAC_PI_3 / 2.0, Color::new(1.0, 0.95, 0.55, 0.13));
                geo.flat_ring(c, TILE_R - 0.06, 0.06, 6, FRAC_PI_3 / 2.0, Color::new(1.0, 0.95, 0.6, 0.55));
            }
        }
    }
    if let Some(i) = app.selected {
        for cell in app.plan[i].cells() {
            if cell.in_bounds() {
                geo.flat_ring(top(cell) + lift * 2.0, TILE_R - 0.12, 0.12, 6, FRAC_PI_3 / 2.0, Color::new(1.0, 0.9, 0.2, 1.0));
            }
        }
    }
    // текущий ходящий отряд: пульсирующее жёлтое кольцо вокруг его гексов
    if !app.placing && app.battle.pending_upgrade().is_none() {
        if let Some(i) = app.battle.current().filter(|&i| app.seen(i)) {
            let pulse = 0.08 + (get_time() as f32 * 6.0).sin().abs() * 0.05;
            for cell in app.battle.stacks[i].cells() {
                geo.flat_ring(top(cell) + lift * 3.0, TILE_R - 0.04 - pulse, pulse, 6, FRAC_PI_3 / 2.0, Color::new(1.0, 0.85, 0.1, 0.95));
            }
        }
    }
    // подсказка: куда пойдёт отряд или кого ударит
    if let (Some(_), Some(action)) = (app.player_turn(), app.preview()) {
        let white = Color::new(1.0, 1.0, 1.0, 0.95);
        let red = Color::new(1.0, 0.35, 0.3, 1.0);
        let ring = |geo: &mut Geo, h: Hex, color: Color| geo.flat_ring(top(h) + lift * 4.0, TILE_R - 0.12, 0.12, 6, FRAC_PI_3 / 2.0, color);
        match action {
            homm::battle::Action::Move { to } => ring(geo, to, white),
            homm::battle::Action::Attack { from, target } => {
                ring(geo, from, white);
                for cell in app.battle.stacks[target].cells() {
                    ring(geo, cell, red);
                }
            }
            homm::battle::Action::Shoot { target } => {
                for cell in app.battle.stacks[target].cells() {
                    ring(geo, cell, red);
                }
            }
            homm::battle::Action::Pass | homm::battle::Action::Choose { .. } => {}
        }
    }
}

/// Положение и поворот отряда на поле с учётом рывка и дрожи (в единицах гекса).
fn stack_place(app: &App, i: usize, s: &Stack) -> (Vec2, f32) {
    let mut p = app.shown[i];
    let (lunge_age, dir) = app.lunge[i];
    if (0.0..fx::LUNGE_TIME).contains(&lunge_age) {
        let o = fx::lunge_offset((dir.x, dir.y), lunge_age / fx::LUNGE_TIME, HEX_SIZE * 0.55);
        p += vec2(o.0, o.1);
    }
    let hit_age = app.hit[i];
    if (0.0..fx::HIT_TIME).contains(&hit_age) {
        let o = fx::shake_offset(hit_age / fx::HIT_TIME, 4.0);
        p += vec2(o.0, o.1);
    }
    let yaw = if s.kind.wide {
        if s.facing == 0 { 0.0 } else { PI }
    } else {
        s.facing as f32 * FRAC_PI_3
    };
    (world(p), yaw)
}

fn draw_stacks(app: &App, geo: &mut Geo) {
    let visible = |i: usize, s: &Stack| app.seen(i) && (s.is_alive() || app.fade[i] < fx::FADE_TIME);
    // ближние ряды позже: прозрачные части не прячут дальние
    let mut order: Vec<usize> = (0..app.battle.stacks.len()).filter(|&i| visible(i, &app.battle.stacks[i])).collect();
    order.sort_by(|&a, &b| world(app.shown[a]).y.total_cmp(&world(app.shown[b]).y));
    for i in order {
        let s = &app.battle.stacks[i];
        let (c, yaw) = stack_place(app, i, s);
        let alive = s.is_alive();
        let fade = if alive || app.fade[i] < 0.0 { 1.0 } else { 1.0 - app.fade[i] / fx::FADE_TIME };
        let alpha = if s.invisible() { 0.45 } else { fade };
        let team = side_color(s.side);
        let hit_age = app.hit[i];
        let flash = if (0.0..fx::HIT_TIME).contains(&hit_age) { 1.0 - hit_age / fx::HIT_TIME } else { 0.0 };
        let wide = s.kind.wide;
        let ground = vec3(c.x, TILE_H, c.y);
        // подставка цвета стороны и тень
        let (rx, rz) = if wide { (1.55, 0.62) } else { (0.62, 0.62) };
        geo.flat_disc(ground + vec3(0.06, 0.012, 0.08), rx, rz, 20, 0.0, Color::new(0.0, 0.0, 0.0, 0.3 * fade));
        geo.flat_disc(ground + vec3(0.0, 0.018, 0.0), rx, rz, 20, 0.0, Color::new(team.r, team.g, team.b, 0.85 * alpha));
        geo.flat_disc(ground + vec3(0.0, 0.022, 0.0), rx * 0.8, rz * 0.8, 20, 0.0, Color::new(1.0, 1.0, 1.0, 0.12 * alpha));
        // направление: белая метка на ободке подставки
        let tip = ground + vec3(yaw.cos() * rx * 0.88, 0.03, -yaw.sin() * rz * 0.88);
        geo.flat_disc(tip, 0.08, 0.08, 8, 0.0, Color::new(1.0, 1.0, 1.0, alpha));
        let body = Pose { pos: ground + vec3(0.0, 0.02, 0.0), yaw, scale: 1.0, alpha, flash, time: get_time() as f32 };
        let (scale, offsets) = models3d::group(figure_count(s.count(), s.initial_count), wide);
        let sink = if alive { 0.0 } else { (1.0 - fade) * 0.4 };
        // фигуры дальше от зрителя рисуются раньше
        let mut spots: Vec<(Vec3, f32)> = offsets
            .iter()
            .map(|&(dx, dz)| {
                let at = body.at(dx, 0.0, dz);
                (at - vec3(0.0, sink, 0.0), at.z)
            })
            .collect();
        spots.sort_by(|a, b| a.1.total_cmp(&b.1));
        for (k, (at, _)) in spots.into_iter().enumerate() {
            let pose = Pose { pos: at, scale, ..body };
            let Some(model) = skinned::model(s.kind.name) else {
                models3d::draw_figure(geo, s.kind.name, pose, team);
                continue;
            };
            // модели одного роста: размер существа задаёт масштаб
            let size = match s.kind.name {
                "Champion" => 1.25,
                "Seraph" => 1.3,
                "Scout" => 0.9,
                _ => 1.0,
            };
            let pose = Pose { scale: scale * size, ..pose };
            if s.kind.name == "Seraph" {
                models3d::wings_and_halo(geo, &pose);
            }
            geo.flush();
            let (anim, t) = action(app, i, s, model);
            // фигуры отряда в стойке и ходьбе не шагают в ногу
            let t = if matches!(anim, Anim::Idle | Anim::Walk) { t + k as f32 * 0.37 + i as f32 * 0.23 } else { t };
            model.draw(anim, t, &pose, team);
        }
    }
}

/// Анимация смерти и удара быстрее клипа: эффекты боя короче.
const DEATH_SPEED: f32 = 1.6;
const ATTACK_SPEED: f32 = 1.5;

/// Что делает отряд `i` сейчас и сколько секунд клипа прошло.
fn action(app: &App, i: usize, s: &Stack, model: &skinned::Model) -> (Anim, f32) {
    let fade = app.fade[i];
    if !s.is_alive() && fade >= 0.0 {
        return (Anim::Death, fade * DEATH_SPEED);
    }
    if (0.0..model.duration(Anim::Hit)).contains(&app.hit[i]) {
        return (Anim::Hit, app.hit[i]);
    }
    let lunge = app.lunge[i].0 * ATTACK_SPEED;
    if (0.0..model.duration(Anim::Attack)).contains(&lunge) {
        return (Anim::Attack, lunge);
    }
    let time = get_time() as f32;
    if (app.shown[i] - stack_center(s)).length() > HEX_SIZE * 0.05 {
        return (Anim::Walk, time);
    }
    (Anim::Idle, time)
}

/// Стрелы в полёте и искры от попаданий.
fn draw_effects(app: &App, geo: &mut Geo) {
    geo.flush();
    for a in app.arrows.iter().filter(|a| a.age >= 0.0 && app.seen(a.owner)) {
        let t = (a.age / fx::ARROW_TIME).clamp(0.0, 1.0);
        let (from, to) = (world(a.from), world(a.to));
        let at = |t: f32| {
            let g = from + (to - from) * t;
            vec3(g.x, TILE_H + 0.6 + (PI * t).sin() * 1.2, g.y)
        };
        let (tip, tail) = (at(t), at((t - 0.1).max(0.0)));
        draw_line_3d(tail, tip, Color::new(0.55, 0.38, 0.18, 1.0));
        draw_sphere(tip, 0.07, None, Color::new(0.85, 0.85, 0.9, 1.0));
    }
    for sp in app.sparks.iter().filter(|sp| sp.age >= 0.0 && app.seen(sp.owner)) {
        let t = sp.age / fx::SPARK_TIME;
        let p = fx::spark_pos((sp.origin.x, sp.origin.y), sp.angle, sp.speed, t);
        let g = world(vec2(p.0, p.1));
        let lift = 0.7 + 0.5 * (PI * t).sin();
        draw_sphere(vec3(g.x, TILE_H + lift, g.y), 0.09 * (1.0 - t) + 0.02, None, Color::new(1.0, 0.75 - 0.4 * t, 0.2, 1.0 - t));
    }
}

/// Рисует 3D-часть боя. После вызова камера сцены остаётся включённой: перед плоским оверлеем вызвать
/// `set_camera(&world_camera())`.
pub fn draw_scene(app: &App) {
    let cam = camera();
    set_camera(&cam.camera3d(screen_width() / screen_height()));
    let mut geo = Geo::new();
    draw_ground(app, &mut geo);
    for row in 0..HEIGHT {
        for col in 0..WIDTH {
            let h = Hex::new(col, row);
            if app.battle.is_obstacle(h) {
                draw_obstacle(&mut geo, h, scenery::obstacle_kind(app.seed, col, row), app.seed);
            }
        }
    }
    draw_highlights(app, &mut geo);
    draw_stacks(app, &mut geo);
    draw_effects(app, &mut geo);
    geo.flush();
}

/// Плоские подписи поверх 3D: число существ, полоска здоровья, метка «x2», ожидаемый урон, всплывающие числа.
/// Вызывать при включённой плоской камере сцены.
pub fn draw_overlay(app: &App) {
    for (i, s) in app.battle.stacks.iter().enumerate().filter(|(i, s)| s.is_alive() && app.seen(*i)) {
        let (c, _) = stack_place(app, i, s);
        let Some(base) = logical(vec3(c.x, TILE_H, c.y + 0.7)) else { continue };
        let count = s.count().to_string();
        text_centered(&count, base.x + 1.0, base.y + 1.0, 22, Color::new(0.0, 0.0, 0.0, 0.8));
        text_centered(&count, base.x, base.y, 22, WHITE);
        let frac = s.hp_pool as f32 / (s.initial_count * s.kind.hp) as f32;
        let w = if s.kind.wide { 90.0 } else { 52.0 };
        let (x, y) = (base.x - w / 2.0, base.y + 6.0);
        draw_rectangle(x - 1.0, y - 1.0, w + 2.0, 8.0, Color::new(0.0, 0.0, 0.0, 0.75));
        draw_rectangle(x, y, w * frac, 6.0, Color::new(1.0 - frac * 0.7, 0.35 + frac * 0.55, 0.25, 1.0));
        if s.marked {
            if let Some(m) = logical(vec3(c.x + 0.6, TILE_H + models3d::height(s.kind.name), c.y)) {
                text_centered("x2", m.x, m.y, 20, Color::new(1.0, 0.3, 0.25, 1.0));
            }
        }
    }
    if let (Some(actor), Some(action)) = (app.player_turn(), app.preview()) {
        let gold = Color::new(1.0, 0.9, 0.5, 1.0);
        let me = &app.battle.stacks[actor];
        match action {
            homm::battle::Action::Attack { from, target } => {
                let enemy = &app.battle.stacks[target];
                let damage = homm::battle::damage::expected_damage(me, enemy) * homm::battle::ai::bonus(me, enemy, from);
                label_above(app, target, &format!("~{damage:.0}"), gold);
            }
            homm::battle::Action::Shoot { target } => {
                let enemy = &app.battle.stacks[target];
                let damage = homm::battle::damage::expected_shot_damage(me, enemy)
                    * homm::battle::ai::bonus(me, enemy, me.pos)
                    * f64::from(app.battle.cover_permille(actor, target))
                    * f64::from(app.battle.spotter_permille(actor, target))
                    / 1_000_000.0;
                label_above(app, target, &format!("shot ~{damage:.0}"), gold);
            }
            _ => {}
        }
    }
    for f in &app.floats {
        let alpha = (1.0 - f.age / crate::FLOAT_LIFETIME).clamp(0.0, 1.0);
        let g = world(f.pos);
        if let Some(p) = logical(vec3(g.x, TILE_H + 1.7 + f.age * 0.9, g.y)) {
            text_centered(&f.text, p.x, p.y, 26, Color::new(1.0, 0.85, 0.3, alpha));
        }
    }
}

/// Подпись над отрядом `i`.
fn label_above(app: &App, i: usize, text: &str, color: Color) {
    let s = &app.battle.stacks[i];
    let g = world(app.shown[i]);
    if let Some(p) = logical(vec3(g.x, TILE_H + models3d::height(s.kind.name) + 0.3, g.y)) {
        text_centered(text, p.x, p.y, 24, color);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_hex_is_picked_by_its_own_projected_centre_and_by_nearby_points() {
        let cam = camera();
        let (w, h) = (1920.0, 1080.0);
        for row in 0..HEIGHT {
            for col in 0..WIDTH {
                let hex = Hex::new(col, row);
                let p = top(hex);
                let screen = cam.project(p, w, h).expect("гекс перед камерой");
                assert!(screen.x > 0.0 && screen.x < w && screen.y > 0.0 && screen.y < h, "{hex:?} вне окна: {screen:?}");
                let ground = ground_under(&cam, screen.x, screen.y, w, h).unwrap();
                assert_eq!(nearest_hex(ground), Some(hex), "{hex:?}");
                let nudged = ground + vec2(0.3, 0.2);
                assert_eq!(nearest_hex(nudged), Some(hex), "{hex:?} смещённая точка");
            }
        }
    }

    #[test]
    fn a_point_far_from_the_board_picks_nothing() {
        assert_eq!(nearest_hex(vec2(-5.0, -5.0)), None);
        assert_eq!(nearest_hex(vec2(40.0, 7.0)), None);
    }

    #[test]
    fn pixels_of_the_flat_scene_map_to_hex_units() {
        let h = Hex::new(3, 4);
        let (x, z) = h.xy();
        let pixel = ORIGIN + vec2(x, z) * HEX_SIZE;
        let w = world(pixel);
        assert!((w - vec2(x, z)).length() < 1e-5);
    }

    #[test]
    fn the_board_fits_the_window_left_of_the_army_panel() {
        // панель армий занимает правую четверть окна: плитки не должны заходить под неё
        let cam = camera();
        let (w, h) = (1920.0, 1080.0);
        for row in [0, HEIGHT - 1] {
            for col in [0, WIDTH - 1] {
                let p = cam.project(top(Hex::new(col, row)), w, h).unwrap();
                assert!(p.x > 0.02 * w && p.x < 0.76 * w, "{col},{row}: {p:?}");
            }
        }
    }
}
