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

    fn color(&self, c: Color) -> Color {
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
const STEEL: Color = Color::new(0.66, 0.70, 0.78, 1.0);
const DARK_STEEL: Color = Color::new(0.38, 0.42, 0.52, 1.0);
const GOLD: Color = Color::new(0.95, 0.78, 0.22, 1.0);
const WHITE: Color = Color::new(0.96, 0.96, 0.98, 1.0);
const LEATHER: Color = Color::new(0.45, 0.30, 0.16, 1.0);
const WOOD: Color = Color::new(0.55, 0.38, 0.20, 1.0);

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
        "Spearman" => {
            legs(&p, geo, LEATHER, 0.30, 0.07);
            p.cone(geo, (0.0, 0.28, 0.0), 0.19, 0.13, 0.42, Color::new(0.72, 0.55, 0.28, 1.0));
            p.bx(geo, (0.0, 0.52, 0.0), (0.26, 0.07, 0.32), team);
            head(&p, geo, 0.76, Some(DARK_STEEL));
            // круглый щит спереди слева и копьё в правой руке
            p.bx(geo, (0.14, 0.46, -0.2), (0.05, 0.34, 0.34), team);
            p.bx(geo, (0.14, 0.46, -0.2), (0.07, 0.12, 0.12), GOLD);
            p.bx(geo, (0.05, 0.62, 0.24), (0.035, 1.15, 0.035), WOOD);
            p.cone(geo, (0.05, 1.18, 0.24), 0.05, 0.0, 0.2, STEEL);
        }
        "Archer" => {
            legs(&p, geo, Color::new(0.30, 0.24, 0.14, 1.0), 0.30, 0.07);
            p.cone(geo, (0.0, 0.28, 0.0), 0.18, 0.12, 0.42, Color::new(0.28, 0.52, 0.26, 1.0));
            p.bx(geo, (0.0, 0.52, 0.0), (0.24, 0.07, 0.30), team);
            head(&p, geo, 0.76, None);
            p.cone(geo, (0.0, 0.76, 0.0), 0.16, 0.0, 0.30, Color::new(0.20, 0.42, 0.20, 1.0)); // капюшон
            // лук слева впереди, колчан за спиной
            p.bx(geo, (0.2, 0.55, -0.22), (0.035, 0.75, 0.035), WOOD);
            p.bx(geo, (0.2, 0.55, -0.1), (0.012, 0.7, 0.012), WHITE);
            p.bx(geo, (-0.16, 0.55, 0.1), (0.1, 0.4, 0.12), LEATHER);
            p.bx(geo, (-0.16, 0.78, 0.1), (0.06, 0.1, 0.07), WHITE);
        }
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
        "Knight" => {
            legs(&p, geo, DARK_STEEL, 0.32, 0.08);
            p.cone(geo, (0.0, 0.30, 0.0), 0.21, 0.16, 0.44, STEEL);
            p.bx(geo, (0.0, 0.56, 0.0), (0.28, 0.1, 0.42), STEEL); // плечи
            head(&p, geo, 0.80, Some(STEEL));
            p.bx(geo, (0.1, 0.80, 0.0), (0.06, 0.06, 0.16), Color::new(0.1, 0.1, 0.12, 1.0)); // забрало
            p.ball(geo, (-0.02, 0.97, 0.0), (0.05, 0.12, 0.05), team); // плюмаж
            p.bx(geo, (0.12, 0.5, -0.27), (0.06, 0.5, 0.3), team); // щит
            p.bx(geo, (0.12, 0.5, -0.27), (0.08, 0.34, 0.07), GOLD);
            p.bx(geo, (0.1, 0.68, 0.26), (0.04, 0.9, 0.05), Color::new(0.85, 0.87, 0.92, 1.0)); // меч
            p.bx(geo, (0.1, 0.38, 0.26), (0.05, 0.05, 0.22), GOLD);
        }
        "Zealot" => {
            p.cone(geo, (0.0, 0.0, 0.0), 0.28, 0.14, 0.62, Color::new(0.92, 0.90, 0.82, 1.0)); // ряса
            p.bx(geo, (0.0, 0.45, 0.0), (0.04, 0.34, 0.3), team); // накидка
            p.bx(geo, (0.0, 0.6, 0.0), (0.26, 0.07, 0.34), GOLD);
            head(&p, geo, 0.78, None);
            p.cone(geo, (-0.02, 0.76, 0.0), 0.15, 0.0, 0.24, Color::new(0.92, 0.90, 0.82, 1.0)); // капюшон
            p.bx(geo, (0.12, 0.62, 0.25), (0.035, 1.2, 0.035), WOOD); // посох
            p.ball(geo, (0.12, 1.28, 0.25), (0.09, 0.09, 0.09), Color::new(1.0, 0.85, 0.3, 1.0));
        }
        "Champion" => {
            legs(&p, geo, DARK_STEEL, 0.34, 0.11);
            p.cone(geo, (0.0, 0.32, 0.0), 0.3, 0.22, 0.55, Color::new(0.55, 0.50, 0.30, 1.0));
            p.bx(geo, (0.0, 0.62, 0.0), (0.4, 0.14, 0.62), GOLD); // наплечники
            p.sheet(geo, [(-0.1, 0.75, -0.25), (-0.1, 0.75, 0.25), (-0.4, 0.1, 0.3), (-0.4, 0.1, -0.3)], team); // плащ
            head(&p, geo, 0.93, Some(Color::new(0.55, 0.50, 0.30, 1.0)));
            for z in [-1.0f32, 1.0] {
                p.cone(geo, (0.0, 1.0, 0.12 * z), 0.04, 0.0, 0.24, WHITE); // рога шлема
            }
            p.bx(geo, (0.2, 0.55, -0.4), (0.08, 0.6, 0.44), team); // большой щит
            p.bx(geo, (0.2, 0.55, -0.4), (0.1, 0.4, 0.1), GOLD);
            p.bx(geo, (0.15, 0.95, 0.4), (0.07, 1.5, 0.08), Color::new(0.88, 0.9, 0.96, 1.0)); // двуручный меч
            p.bx(geo, (0.15, 0.4, 0.4), (0.08, 0.07, 0.34), GOLD);
        }
        "Seraph" => {
            let hover = 0.08 + (p.time * 2.0).sin() * 0.04;
            let p = Pose { pos: p.pos + vec3(0.0, hover * p.scale, 0.0), ..p };
            p.cone(geo, (0.0, 0.1, 0.0), 0.34, 0.15, 0.75, WHITE); // длинное одеяние
            p.bx(geo, (0.0, 0.62, 0.0), (0.32, 0.08, 0.5), GOLD);
            p.bx(geo, (0.0, 0.45, 0.0), (0.04, 0.5, 0.26), team);
            head(&p, geo, 1.02, None);
            p.ball(geo, (-0.03, 1.07, 0.0), (0.14, 0.12, 0.14), Color::new(0.95, 0.85, 0.45, 1.0)); // волосы
            let ring = p.at(0.0, 1.3, 0.0);
            let mut halo = Geo::new();
            halo.flat_ring(ring, 0.22 * p.scale, 0.05 * p.scale, 16, 0.0, p.color(Color::new(1.0, 0.9, 0.35, 1.0)));
            halo.flush();
            for side in [-1.0f32, 1.0] {
                let beat = (p.time * 3.0).sin() * 0.1;
                let tip = 1.5 + beat;
                for (k, (len, lift)) in [(1.35, 0.95), (1.2, 0.75), (0.95, 0.55), (0.7, 0.4)].into_iter().enumerate() {
                    let y0 = 0.9 - k as f32 * 0.13;
                    p.sheet(
                        geo,
                        [(-0.05, y0, 0.12 * side), (-0.32, y0 + 0.08, 0.12 * side), (-0.5 - k as f32 * 0.05, tip - lift + 0.2, len * side), (-0.1, tip - lift + 0.28, (len + 0.1) * side)],
                        if k % 2 == 0 { WHITE } else { Color::new(0.88, 0.92, 1.0, 1.0) },
                    );
                }
            }
            p.bx(geo, (0.25, 1.0, 0.36), (0.06, 1.3, 0.06), Color::new(1.0, 0.95, 0.6, 1.0)); // меч света
            p.bx(geo, (0.25, 0.4, 0.36), (0.06, 0.06, 0.3), GOLD);
        }
        "Scout" => {
            legs(&p, geo, Color::new(0.20, 0.22, 0.20, 1.0), 0.28, 0.06);
            p.cone(geo, (0.0, 0.22, 0.0), 0.2, 0.09, 0.5, Color::new(0.30, 0.38, 0.30, 1.0)); // плащ
            p.bx(geo, (-0.05, 0.5, 0.0), (0.03, 0.14, 0.18), team);
            head(&p, geo, 0.74, None);
            p.cone(geo, (-0.02, 0.72, 0.0), 0.14, 0.0, 0.26, Color::new(0.24, 0.32, 0.24, 1.0)); // капюшон
            p.bx(geo, (0.12, 0.45, 0.2), (0.22, 0.03, 0.03), STEEL); // кинжал
        }
        _ => {
            legs(&p, geo, LEATHER, 0.3, 0.07);
            p.cone(geo, (0.0, 0.28, 0.0), 0.19, 0.13, 0.45, team);
            head(&p, geo, 0.78, None);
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
