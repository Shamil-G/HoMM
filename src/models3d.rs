//! Модели существ из примитивов (`gfx3d::Geo`). Каждая фигура задана в собственных осях:
//! x — вперёд (куда смотрит), y — вверх, z — вправо от взгляда. Размер около одного гекса в высоту.

use crate::gfx3d::Geo;
use macroquad::prelude::*;

/// Где и как нарисована фигура.
#[derive(Clone, Copy)]
pub struct Pose {
    pub pos: Vec3,
    /// Угол вокруг вертикали: в нём лежит направление «вперёд» (cos, -sin) в плоскости (x, z).
    pub yaw: f32,
    pub scale: f32,
    /// Прозрачность 0..1 (засада, исчезновение).
    pub alpha: f32,
    /// Белая вспышка при попадании 0..1.
    pub flash: f32,
    /// Время для лёгкой анимации (взмах крыльев, парение).
    pub time: f32,
}

impl Pose {
    /// Точка фигуры в мире по её собственным координатам.
    pub fn at(&self, x: f32, y: f32, z: f32) -> Vec3 {
        let (s, c) = self.yaw.sin_cos();
        self.pos + self.scale * vec3(x * c + z * s, y, -x * s + z * c)
    }

    pub fn color(&self, c: Color) -> Color {
        let f = self.flash.clamp(0.0, 1.0);
        Color::new(c.r + (1.0 - c.r) * f * 0.7, c.g + (1.0 - c.g) * f * 0.7, c.b + (1.0 - c.b) * f * 0.7, c.a * self.alpha)
    }

    /// Параллелепипед по центру `(x, y, z)` фигуры и размерам.
    fn bx(&self, geo: &mut Geo, (x, y, z): (f32, f32, f32), (w, h, d): (f32, f32, f32), color: Color) {
        geo.cuboid(self.at(x, y, z), self.scale * vec3(w, h, d), self.yaw, self.color(color));
    }

    /// Шар с полуосями `r` (по осям мира: при вращении фигуры шар остаётся шаром).
    fn ball(&self, geo: &mut Geo, (x, y, z): (f32, f32, f32), r: (f32, f32, f32), color: Color) {
        geo.ellipsoid(self.at(x, y, z), self.scale * vec3(r.0, r.1, r.2), 10, self.color(color));
    }

    /// Конус или цилиндр на высоте `y` над основанием фигуры, на оси `(x, z)`.
    fn cone(&self, geo: &mut Geo, (x, y, z): (f32, f32, f32), r0: f32, r1: f32, h: f32, color: Color) {
        geo.frustum(self.at(x, y, z), self.scale * r0, self.scale * r1, self.scale * h, 10, self.color(color));
    }

    /// Лист (крыло, плащ) из четырёх точек в осях фигуры.
    fn sheet(&self, geo: &mut Geo, p: [(f32, f32, f32); 4], color: Color) {
        let [a, b, c, d] = p.map(|(x, y, z)| self.at(x, y, z));
        geo.sheet(a, b, c, d, self.color(color));
    }
}

const SKIN: Color = Color::new(0.93, 0.74, 0.58, 1.0);
const GOLD: Color = Color::new(0.95, 0.78, 0.22, 1.0);
const WHITE: Color = Color::new(0.96, 0.96, 0.98, 1.0);
const LEATHER: Color = Color::new(0.45, 0.30, 0.16, 1.0);

/// Высота фигуры вида `name` в единицах гекса: над ней рисуются подписи.
pub fn height(name: &str) -> f32 {
    1.4 * match name {
        "Gryphon" => 1.0,
        "Champion" => 1.7,
        "Seraph" => 2.0,
        "Scout" => 0.85,
        _ => 1.15,
    }
}

/// Ноги двумя столбиками (разведчик и пехота).
fn legs(p: &Pose, geo: &mut Geo, color: Color, y: f32, spread: f32) {
    for z in [-spread, spread] {
        p.bx(geo, (0.0, y / 2.0, z), (0.12, y, 0.12), color);
    }
}

/// Голова с шлемом: шар кожи и сплюснутая полусфера сверху.
fn head(p: &Pose, geo: &mut Geo, y: f32, helmet: Option<Color>) {
    p.ball(geo, (0.0, y, 0.0), (0.12, 0.12, 0.12), SKIN);
    if let Some(c) = helmet {
        p.ball(geo, (0.0, y + 0.04, 0.0), (0.135, 0.11, 0.135), c);
    }
}

/// Рисует одну фигуру вида `name` в цвете стороны `team`.
pub fn draw_figure(geo: &mut Geo, name: &str, p: Pose, team: Color) {
    match name {
        "Gryphon" => {
            let flap = (p.time * 5.0).sin() * 0.18;
            for z in [-0.09, 0.09] {
                p.cone(geo, (0.1, 0.0, z), 0.05, 0.03, 0.3, Color::new(0.85, 0.65, 0.25, 1.0)); // лапы
                p.cone(geo, (-0.2, 0.0, z), 0.05, 0.03, 0.3, Color::new(0.85, 0.65, 0.25, 1.0));
            }
            p.ball(geo, (-0.02, 0.42, 0.0), (0.34, 0.2, 0.2), Color::new(0.80, 0.58, 0.28, 1.0)); // туловище
            p.ball(geo, (-0.34, 0.42, 0.0), (0.18, 0.1, 0.1), Color::new(0.80, 0.58, 0.28, 1.0)); // хвост
            p.ball(geo, (0.3, 0.68, 0.0), (0.14, 0.13, 0.12), WHITE); // голова
            p.bx(geo, (0.46, 0.64, 0.0), (0.14, 0.05, 0.06), GOLD); // клюв
            for side in [-1.0f32, 1.0] {
                let up = 0.95 + flap;
                p.sheet(geo, [(0.15, 0.55, 0.1 * side), (-0.2, 0.55, 0.1 * side), (-0.4, up, 0.75 * side), (0.05, up + 0.15, 0.7 * side)], Color::new(0.92, 0.84, 0.66, 1.0));
                p.sheet(geo, [(0.05, up + 0.15, 0.7 * side), (-0.4, up, 0.75 * side), (-0.55, up - 0.05, 0.45 * side), (-0.1, up + 0.05, 0.4 * side)], team);
            }
        }
        _ => {
            legs(&p, geo, LEATHER, 0.3, 0.07);
            p.cone(geo, (0.0, 0.28, 0.0), 0.19, 0.13, 0.45, team);
            head(&p, geo, 0.78, None);
        }
    }
}

/// Крылья из перьев и нимб серафима для модели с костями (в наборе моделей крыльев нет). Оси и рост — как у модели:
/// рост 1, крылья растут из спины и раскрыты вверх-назад, маховые перья длиннее к концу крыла.
pub fn wings_and_halo(geo: &mut Geo, p: &Pose) {
    let mut halo = Geo::new();
    halo.flat_ring(p.at(0.09, 1.1, 0.0), 0.2 * p.scale, 0.045 * p.scale, 20, 0.0, p.color(Color::new(1.0, 0.88, 0.35, 1.0)));
    halo.flush();
    let beat = (p.time * 2.2).sin() * 0.14;
    for side in [-1.0f32, 1.0] {
        let root = vec3(-0.14, 0.62, 0.07 * side);
        // взмах: поворот вокруг оси «вперёд» через корень крыла
        let (sb, cb) = (beat * side).sin_cos();
        let to_world = |q: Vec3| {
            let r = q - root;
            let q = root + vec3(r.x, r.y * cb + r.z * sb, -r.y * sb + r.z * cb);
            p.at(q.x, q.y, q.z)
        };
        // передняя кромка: плечо, локоть, запястье, конец
        let edge = [root, vec3(-0.26, 0.86, 0.3 * side), vec3(-0.36, 1.02, 0.56 * side), vec3(-0.44, 1.0, 0.8 * side)];
        let point = |u: f32| {
            let f = u * 3.0;
            let k = (f.floor() as usize).min(2);
            edge[k].lerp(edge[k + 1], f - k as f32)
        };
        const N: usize = 14;
        // слой 0 — маховые перья, слой 1 — кроющие поверх них (короче и ближе к спине)
        for (layer, (reach, width, lift)) in [(1.0, 0.11, 0.0), (0.45, 0.13, 0.012)].into_iter().enumerate() {
            for k in 0..N {
                let u = (k as f32 + 0.5) / N as f32;
                let base = point(u) + vec3(lift, 0.0, 0.0);
                let tangent = (point((u + 0.02).min(1.0)) - point((u - 0.02).max(0.0))).normalize();
                // у тела перья смотрят вниз-назад, к концу крыла разворачиваются наружу
                let down = vec3(-0.35, -1.0, 0.1 * side).normalize();
                let out = vec3(-0.45, -0.3, side).normalize();
                let dir = down.lerp(out, u * u).normalize();
                let len = reach * (0.28 + 0.32 * u);
                let w = width * (0.8 + 0.4 * u);
                let (b0, b1) = (base - tangent * w * 0.25, base + tangent * w * 0.25);
                let mid = base + dir * len * 0.6;
                let (m0, m1) = (mid - tangent * w * 0.5, mid + tangent * w * 0.5);
                let tip = base + dir * len;
                let (root_c, tip_c) = if layer == 0 {
                    (Color::new(0.98, 0.98, 1.0, 1.0), Color::new(0.78 + 0.1 * (1.0 - u), 0.84, 0.98, 1.0))
                } else {
                    (Color::new(1.0, 0.97, 0.88, 1.0), Color::new(0.97, 0.95, 0.9, 1.0))
                };
                let [b0, b1, m0, m1, tip] = [b0, b1, m0, m1, tip].map(to_world);
                geo.sheet(b0, b1, m1, m0, p.color(root_c));
                geo.sheet(m0, m1, tip, tip, p.color(tip_c));
            }
        }
    }
}

/// Смещения фигур отряда вдоль тела (в единицах гекса) и общий масштаб: от одной до трёх фигур.
/// У крупного отряда фигуры расставлены вдоль двух гексов, у обычного — кучкой.
pub fn group(n: usize, wide: bool) -> (f32, Vec<(f32, f32)>) {
    if wide {
        return match n {
            1 => (1.6, vec![(0.0, 0.0)]),
            2 => (1.4, vec![(0.85, 0.0), (-0.85, 0.0)]),
            _ => (1.2, vec![(1.2, 0.0), (0.0, 0.2), (-1.2, 0.0)]),
        };
    }
    match n {
        1 => (1.5, vec![(0.0, 0.0)]),
        2 => (1.3, vec![(0.2, 0.34), (-0.2, -0.34)]),
        _ => (1.1, vec![(0.34, 0.0), (-0.24, -0.44), (-0.24, 0.44)]),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pose(yaw: f32) -> Pose {
        Pose { pos: vec3(1.0, 0.0, 2.0), yaw, scale: 2.0, alpha: 1.0, flash: 0.0, time: 0.0 }
    }

    #[test]
    fn forward_follows_the_yaw_in_screen_axes() {
        // yaw 0 — вперёд по +x; yaw 60° (северо-восток на экране) — вправо и от зрителя (-z)
        let east = pose(0.0).at(1.0, 0.0, 0.0);
        assert!((east - vec3(3.0, 0.0, 2.0)).length() < 1e-5);
        let ne = pose(std::f32::consts::FRAC_PI_3).at(1.0, 0.0, 0.0);
        assert!(ne.x > 1.0 && ne.z < 2.0, "{ne:?}");
        // вверх остаётся вверх, размер масштабируется
        assert_eq!(pose(1.0).at(0.0, 1.0, 0.0), vec3(1.0, 2.0, 2.0));
    }

    #[test]
    fn groups_have_one_to_three_figures_and_wide_ones_spread_along_the_body() {
        for wide in [false, true] {
            for n in 1..=3 {
                assert_eq!(group(n, wide).1.len(), n);
            }
        }
        assert!(group(3, true).1.iter().any(|o| o.0.abs() > 1.0), "крупные расставлены вдоль двух гексов");
        assert!(group(3, false).1.iter().all(|o| o.0.abs() < 0.6 && o.1.abs() < 0.6));
    }

    #[test]
    fn every_unit_has_a_height_and_the_big_ones_are_taller() {
        assert!(height("Seraph") > height("Knight") && height("Champion") > height("Knight"));
        assert!(height("Scout") < height("Spearman"));
    }
}
