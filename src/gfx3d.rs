//! Простая 3D-графика поверх macroquad: меши с заливкой цветом по нормали (освещение «на глаз»), без текстур.
//! Всё рисуется кусками `Geo`, не превышающими размер вызова macroquad. Математика камеры и выбора гекса
//! здесь же и не требует окна, поэтому её можно проверять тестами.

use macroquad::models::{draw_mesh, Mesh, Vertex};
use macroquad::prelude::*;

/// Откуда светит солнце (нормализуется при использовании).
const SUN: Vec3 = vec3(-0.45, 0.85, 0.40);

/// Цвет поверхности с нормалью `normal`: рассеянный свет плюс солнце.
pub fn shade(color: Color, normal: Vec3) -> Color {
    let k = 0.52 + 0.55 * normal.normalize_or_zero().dot(SUN.normalize()).max(0.0);
    Color::new((color.r * k).min(1.0), (color.g * k).min(1.0), (color.b * k).min(1.0), color.a)
}

/// Накопитель треугольников. Фигуры дописываются, `flush` рисует всё накопленное.
#[derive(Default)]
pub struct Geo {
    vertices: Vec<Vertex>,
    indices: Vec<u16>,
}

/// Куски рисуются не больше этого числа вершин и индексов: у вызова macroquad предел 10 000 вершин и 5 000 индексов.
const CHUNK_VERTS: usize = 3000;
const CHUNK_INDICES: usize = 3600;

impl Geo {
    pub fn new() -> Self {
        Geo::default()
    }

    /// Освобождает место под `verts` вершин и `indices` индексов: если не влезут, рисует накопленное.
    fn room_for(&mut self, verts: usize, indices: usize) {
        if self.vertices.len() + verts > CHUNK_VERTS || self.indices.len() + indices > CHUNK_INDICES {
            self.flush();
        }
    }

    pub fn flush(&mut self) {
        if self.indices.is_empty() {
            return;
        }
        draw_mesh(&Mesh {
            vertices: std::mem::take(&mut self.vertices),
            indices: std::mem::take(&mut self.indices),
            texture: None,
        });
    }

    /// Треугольник с заданной нормалью (она решает освещение, порядок вершин не важен: отсечения граней нет).
    pub fn tri_n(&mut self, a: Vec3, b: Vec3, c: Vec3, n: Vec3, color: Color) {
        self.room_for(3, 3);
        let color = shade(color, n);
        let base = self.vertices.len() as u16;
        for p in [a, b, c] {
            self.vertices.push(Vertex::new2(p, Vec2::ZERO, color));
        }
        self.indices.extend([base, base + 1, base + 2]);
    }

    /// Четырёхугольник a-b-c-d с заданной нормалью.
    pub fn quad_n(&mut self, a: Vec3, b: Vec3, c: Vec3, d: Vec3, n: Vec3, color: Color) {
        self.room_for(4, 6);
        let color = shade(color, n);
        let base = self.vertices.len() as u16;
        for p in [a, b, c, d] {
            self.vertices.push(Vertex::new2(p, Vec2::ZERO, color));
        }
        self.indices.extend([base, base + 1, base + 2, base, base + 2, base + 3]);
    }

    /// Четырёхугольник, освещённый с обеих сторон одинаково (листья, крылья, флаги): нормаль берётся из вершин,
    /// знак выбирается так, чтобы грань была повёрнута к солнцу.
    pub fn sheet(&mut self, a: Vec3, b: Vec3, c: Vec3, d: Vec3, color: Color) {
        let n = (b - a).cross(c - a);
        let n = if n.dot(SUN) < 0.0 { -n } else { n };
        self.quad_n(a, b, c, d, n, color);
    }

    /// Треугольник без освещения (подсветка клеток, тени): цвет берётся как есть.
    pub fn flat_quad(&mut self, a: Vec3, b: Vec3, c: Vec3, d: Vec3, color: Color) {
        self.room_for(4, 6);
        let base = self.vertices.len() as u16;
        for p in [a, b, c, d] {
            self.vertices.push(Vertex::new2(p, Vec2::ZERO, color));
        }
        self.indices.extend([base, base + 1, base + 2, base, base + 2, base + 3]);
    }

    /// Плоский многоугольник (веер) на высоте `y` без освещения: подсветка, тень, подставка.
    pub fn flat_disc(&mut self, center: Vec3, rx: f32, rz: f32, sides: usize, rot: f32, color: Color) {
        self.room_for(sides + 1, sides * 3);
        let base = self.vertices.len() as u16;
        self.vertices.push(Vertex::new2(center, Vec2::ZERO, color));
        for k in 0..sides {
            let a = rot + std::f32::consts::TAU * k as f32 / sides as f32;
            self.vertices.push(Vertex::new2(center + vec3(a.cos() * rx, 0.0, a.sin() * rz), Vec2::ZERO, color));
        }
        for k in 0..sides {
            let (i, j) = (1 + k as u16, 1 + ((k + 1) % sides) as u16);
            self.indices.extend([base, base + j, base + i]);
        }
    }

    /// Кольцо шириной `width` на высоте центра, без освещения.
    pub fn flat_ring(&mut self, center: Vec3, radius: f32, width: f32, sides: usize, rot: f32, color: Color) {
        for k in 0..sides {
            let (a0, a1) = (
                rot + std::f32::consts::TAU * k as f32 / sides as f32,
                rot + std::f32::consts::TAU * (k + 1) as f32 / sides as f32,
            );
            let p = |a: f32, r: f32| center + vec3(a.cos() * r, 0.0, a.sin() * r);
            self.flat_quad(p(a0, radius), p(a1, radius), p(a1, radius + width), p(a0, radius + width), color);
        }
    }

    /// Конус, цилиндр или усечённый конус с `sides` гранями: низ радиусом `r0` на `base`, верх радиусом `r1` на
    /// высоте `h`. Нормали боковых граней смотрят наружу и немного вверх у сужающихся.
    pub fn frustum(&mut self, base: Vec3, r0: f32, r1: f32, h: f32, sides: usize, color: Color) {
        let ring = |r: f32, y: f32, k: usize| {
            let a = std::f32::consts::TAU * k as f32 / sides as f32;
            base + vec3(a.cos() * r, y, a.sin() * r)
        };
        for k in 0..sides {
            let mid = std::f32::consts::TAU * (k as f32 + 0.5) / sides as f32;
            let n = vec3(mid.cos() * h, r0 - r1, mid.sin() * h);
            self.quad_n(ring(r0, 0.0, k), ring(r0, 0.0, k + 1), ring(r1, h, k + 1), ring(r1, h, k), n, color);
        }
        if r1 > 0.0 {
            let top = base + vec3(0.0, h, 0.0);
            for k in 0..sides {
                self.tri_n(top, ring(r1, h, k), ring(r1, h, k + 1), Vec3::Y, color);
            }
        }
    }

    /// Параллелепипед с центром `c` и размерами `size` (x, y, z), повёрнутый вокруг вертикали на `yaw`.
    pub fn cuboid(&mut self, c: Vec3, size: Vec3, yaw: f32, color: Color) {
        let (s, co) = yaw.sin_cos();
        let rot = |x: f32, y: f32, z: f32| vec3(x * co + z * s, y, -x * s + z * co);
        let (hx, hy, hz) = (size.x / 2.0, size.y / 2.0, size.z / 2.0);
        let v = |sx: f32, sy: f32, sz: f32| c + rot(sx * hx, sy * hy, sz * hz);
        let faces = [
            ([(-1., -1., 1.), (1., -1., 1.), (1., 1., 1.), (-1., 1., 1.)], (0., 0., 1.)),
            ([(1., -1., -1.), (-1., -1., -1.), (-1., 1., -1.), (1., 1., -1.)], (0., 0., -1.)),
            ([(1., -1., 1.), (1., -1., -1.), (1., 1., -1.), (1., 1., 1.)], (1., 0., 0.)),
            ([(-1., -1., -1.), (-1., -1., 1.), (-1., 1., 1.), (-1., 1., -1.)], (-1., 0., 0.)),
            ([(-1., 1., 1.), (1., 1., 1.), (1., 1., -1.), (-1., 1., -1.)], (0., 1., 0.)),
            ([(-1., -1., -1.), (1., -1., -1.), (1., -1., 1.), (-1., -1., 1.)], (0., -1., 0.)),
        ];
        for (corners, n) in faces {
            let [a, b, cc, d] = corners.map(|(x, y, z)| v(x, y, z));
            self.quad_n(a, b, cc, d, rot(n.0, n.1, n.2), color);
        }
    }

    /// Шар (эллипсоид с полуосями `r`), сетка `seg` × `seg / 2`, гладкое освещение по нормали вершины.
    pub fn ellipsoid(&mut self, c: Vec3, r: Vec3, seg: usize, color: Color) {
        let rings = (seg / 2).max(2);
        self.room_for((seg + 1) * (rings + 1), 6 * seg * rings);
        let base = self.vertices.len() as u16;
        for i in 0..=rings {
            let phi = std::f32::consts::PI * i as f32 / rings as f32;
            for j in 0..=seg {
                let th = std::f32::consts::TAU * j as f32 / seg as f32;
                let n = vec3(phi.sin() * th.cos(), phi.cos(), phi.sin() * th.sin());
                // нормаль эллипсоида: градиент, делённый на квадрат полуосей
                let normal = vec3(n.x / r.x, n.y / r.y, n.z / r.z);
                self.vertices.push(Vertex::new2(c + n * r, Vec2::ZERO, shade(color, normal)));
            }
        }
        let row = (seg + 1) as u16;
        for i in 0..rings as u16 {
            for j in 0..seg as u16 {
                let a = base + i * row + j;
                self.indices.extend([a, a + row, a + 1, a + 1, a + row, a + row + 1]);
            }
        }
    }
}

/// Камера боя: смотрит на поле сверху-спереди. Свои матрицы, чтобы выбор гекса считался без окна.
#[derive(Clone, Copy, Debug)]
pub struct Cam {
    pub position: Vec3,
    pub target: Vec3,
    pub fovy: f32,
}

impl Cam {
    pub fn view_proj(&self, aspect: f32) -> Mat4 {
        Mat4::perspective_rh_gl(self.fovy, aspect, 0.1, 200.0) * Mat4::look_at_rh(self.position, self.target, Vec3::Y)
    }

    pub fn camera3d(&self, aspect: f32) -> Camera3D {
        Camera3D {
            position: self.position,
            target: self.target,
            up: Vec3::Y,
            fovy: self.fovy,
            aspect: Some(aspect),
            projection: Projection::Perspective,
            z_near: 0.1,
            z_far: 200.0,
            ..Default::default()
        }
    }

    /// Точка мира в пикселях окна (начало слева сверху); `None` — позади камеры.
    pub fn project(&self, p: Vec3, width: f32, height: f32) -> Option<Vec2> {
        let clip = self.view_proj(width / height) * p.extend(1.0);
        (clip.w > 0.0).then(|| {
            let (x, y) = (clip.x / clip.w, clip.y / clip.w);
            vec2((x + 1.0) * 0.5 * width, (1.0 - y) * 0.5 * height)
        })
    }

    /// Где луч из точки окна `(mx, my)` пересекает горизонтальную плоскость `y = height`: координаты (x, z).
    pub fn ground_point(&self, mx: f32, my: f32, width: f32, height: f32, plane_y: f32) -> Option<Vec2> {
        let inv = self.view_proj(width / height).inverse();
        let (nx, ny) = (2.0 * mx / width - 1.0, 1.0 - 2.0 * my / height);
        let unproject = |z: f32| {
            let p = inv * vec4(nx, ny, z, 1.0);
            p.truncate() / p.w
        };
        let (near, far) = (unproject(-1.0), unproject(1.0));
        let dir = far - near;
        if dir.y.abs() < 1e-6 {
            return None;
        }
        let t = (plane_y - near.y) / dir.y;
        (t > 0.0).then(|| {
            let p = near + dir * t;
            vec2(p.x, p.z)
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cam() -> Cam {
        Cam { position: vec3(12.0, 17.0, 22.0), target: vec3(12.0, 0.0, 7.0), fovy: 0.8 }
    }

    #[test]
    fn a_ground_point_projects_and_picks_back_to_itself() {
        let (w, h) = (1920.0, 1080.0);
        for (x, z) in [(0.0, 0.0), (12.0, 7.0), (25.0, 15.0), (3.5, 11.0)] {
            let screen = cam().project(vec3(x, 0.2, z), w, h).expect("перед камерой");
            let back = cam().ground_point(screen.x, screen.y, w, h, 0.2).expect("луч пересекает землю");
            assert!((back.x - x).abs() < 1e-2 && (back.y - z).abs() < 1e-2, "({x}, {z}) -> {back:?}");
        }
    }

    #[test]
    fn the_target_is_in_the_middle_of_the_window() {
        let p = cam().project(cam().target, 1000.0, 600.0).unwrap();
        assert!((p.x - 500.0).abs() < 1.0 && (p.y - 300.0).abs() < 1.0, "{p:?}");
    }

    #[test]
    fn farther_rows_are_higher_on_the_screen() {
        let near = cam().project(vec3(12.0, 0.0, 14.0), 1920.0, 1080.0).unwrap();
        let far = cam().project(vec3(12.0, 0.0, 0.0), 1920.0, 1080.0).unwrap();
        assert!(far.y < near.y, "дальний ряд должен быть выше на экране: {far:?} {near:?}");
    }

    #[test]
    fn a_ray_to_the_sky_misses_the_ground() {
        // выше горизонта луч не пересекает землю
        assert!(cam().ground_point(960.0, -2000.0, 1920.0, 1080.0, 0.0).is_none());
    }

    #[test]
    fn shading_lights_the_top_more_than_the_side_and_keeps_alpha() {
        let c = Color::new(0.5, 0.5, 0.5, 0.7);
        let (top, side) = (shade(c, Vec3::Y), shade(c, vec3(1.0, 0.0, 0.0)));
        assert!(top.r > side.r);
        assert_eq!(top.a, 0.7);
    }
}
