//! Модели с костями и анимацией: запечены из набора KayKit (CC0) скриптом `tools/bake_models.py` и вшиты в
//! программу. Скиннинг на процессоре: вершины каждого кадра пересчитываются по матрицам костей, свет —
//! тот же, что у остальной сцены (`gfx3d::shade`). Оси модели — оси фигуры (`models3d::Pose`), рост 1.

use crate::gfx3d::shade;
use crate::models3d::Pose;
use macroquad::models::{draw_mesh, Mesh, Vertex};
use macroquad::prelude::*;
use std::cell::OnceCell;

/// Что делает фигура.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Anim {
    Idle,
    Walk,
    Attack,
    Hit,
    Death,
}

impl Anim {
    fn clip_name(self) -> &'static str {
        match self {
            Anim::Idle => "idle",
            Anim::Walk => "walk",
            Anim::Attack => "attack",
            Anim::Hit => "hit",
            Anim::Death => "death",
        }
    }

    /// Стойка и ходьба повторяются, остальное останавливается на последнем кадре.
    fn loops(self) -> bool {
        matches!(self, Anim::Idle | Anim::Walk)
    }
}

struct SkinVertex {
    pos: Vec3,
    normal: Vec3,
    uv: Vec2,
    joints: [u8; 4],
    weights: [f32; 4],
}

struct Part {
    /// Часть красится в цвет стороны (плащ).
    tint: bool,
    vertices: Vec<SkinVertex>,
    indices: Vec<u16>,
}

struct Clip {
    name: String,
    fps: f32,
    /// Кадры подряд, в каждом по матрице 3x4 на кость.
    mats: Vec<[f32; 12]>,
}

/// Разобранный файл модели (без текстуры: её создают только при открытом окне).
pub struct ModelData {
    png: Vec<u8>,
    joints: usize,
    parts: Vec<Part>,
    clips: Vec<Clip>,
}

struct Reader<'a> {
    bytes: &'a [u8],
    at: usize,
}

impl<'a> Reader<'a> {
    fn take(&mut self, n: usize) -> &'a [u8] {
        let s = &self.bytes[self.at..self.at + n];
        self.at += n;
        s
    }
    fn u8(&mut self) -> u8 {
        self.take(1)[0]
    }
    fn u16(&mut self) -> u16 {
        u16::from_le_bytes(self.take(2).try_into().unwrap())
    }
    fn u32(&mut self) -> usize {
        u32::from_le_bytes(self.take(4).try_into().unwrap()) as usize
    }
    fn f32(&mut self) -> f32 {
        f32::from_le_bytes(self.take(4).try_into().unwrap())
    }
    fn vec3(&mut self) -> Vec3 {
        vec3(self.f32(), self.f32(), self.f32())
    }
}

impl ModelData {
    pub fn parse(bytes: &[u8]) -> ModelData {
        let mut r = Reader { bytes, at: 0 };
        assert_eq!(r.take(4), b"HMDL", "не файл модели");
        assert_eq!(r.u32(), 1, "версия файла модели");
        let n = r.u32();
        let png = r.take(n).to_vec();
        let joints = r.u32();
        let parts = (0..r.u32())
            .map(|_| {
                let tint = r.u8() == 1;
                let vertices = (0..r.u32())
                    .map(|_| SkinVertex {
                        pos: r.vec3(),
                        normal: r.vec3(),
                        uv: vec2(r.f32(), r.f32()),
                        joints: [r.u8(), r.u8(), r.u8(), r.u8()],
                        weights: [r.f32(), r.f32(), r.f32(), r.f32()],
                    })
                    .collect();
                let indices = (0..r.u32()).map(|_| r.u16()).collect();
                Part { tint, vertices, indices }
            })
            .collect();
        let clips = (0..r.u32())
            .map(|_| {
                let len = r.u8() as usize;
                let name = String::from_utf8(r.take(len).to_vec()).unwrap();
                let fps = r.f32();
                let frames = r.u32();
                let mats = (0..frames * joints).map(|_| std::array::from_fn(|_| r.f32())).collect();
                Clip { name, fps, mats }
            })
            .collect();
        ModelData { png, joints, parts, clips }
    }

    fn clip(&self, anim: Anim) -> &Clip {
        self.clips.iter().find(|c| c.name == anim.clip_name()).expect("у модели есть все клипы")
    }

    /// Длина клипа в секундах.
    pub fn duration(&self, anim: Anim) -> f32 {
        let c = self.clip(anim);
        (c.mats.len() / self.joints - 1) as f32 / c.fps
    }

    /// Матрицы костей в момент `t` клипа (между кадрами — по линейной смеси).
    fn joint_mats(&self, anim: Anim, t: f32) -> Vec<[f32; 12]> {
        let c = self.clip(anim);
        let frames = c.mats.len() / self.joints;
        let last = (frames - 1) as f32;
        let f = t * c.fps;
        let f = if anim.loops() { f.rem_euclid(last) } else { f.clamp(0.0, last) };
        let (a, k) = (f.floor() as usize, f.fract());
        let b = (a + 1).min(frames - 1);
        (0..self.joints)
            .map(|j| {
                let (ma, mb) = (&c.mats[a * self.joints + j], &c.mats[b * self.joints + j]);
                std::array::from_fn(|e| ma[e] + (mb[e] - ma[e]) * k)
            })
            .collect()
    }
}

/// Точка и нормаль вершины в позе кадра.
fn skin(v: &SkinVertex, mats: &[[f32; 12]]) -> (Vec3, Vec3) {
    let mut m = [0.0f32; 12];
    for (&j, &w) in v.joints.iter().zip(&v.weights) {
        if w > 0.0 {
            for (e, x) in m.iter_mut().zip(&mats[j as usize]) {
                *e += w * x;
            }
        }
    }
    let (p, n) = (v.pos, v.normal);
    let row = |r: usize, q: Vec3, w: f32| m[r * 4] * q.x + m[r * 4 + 1] * q.y + m[r * 4 + 2] * q.z + m[r * 4 + 3] * w;
    (vec3(row(0, p, 1.0), row(1, p, 1.0), row(2, p, 1.0)), vec3(row(0, n, 0.0), row(1, n, 0.0), row(2, n, 0.0)))
}

pub struct Model {
    data: ModelData,
    texture: Texture2D,
}

impl Model {
    pub fn duration(&self, anim: Anim) -> f32 {
        self.data.duration(anim)
    }

    /// Рисует фигуру в позе `p`, делающую `anim` в момент `t` клипа. Плащ — в цвете стороны `team`.
    pub fn draw(&self, anim: Anim, t: f32, p: &Pose, team: Color) {
        let mats = self.data.joint_mats(anim, t);
        let (s, c) = p.yaw.sin_cos();
        for part in &self.data.parts {
            let base = if part.tint { team } else { WHITE };
            let vertices = part
                .vertices
                .iter()
                .map(|v| {
                    let (q, n) = skin(v, &mats);
                    let n = vec3(n.x * c + n.z * s, n.y, -n.x * s + n.z * c);
                    Vertex::new2(p.at(q.x, q.y, q.z), v.uv, p.color(shade(base, n)))
                })
                .collect();
            draw_mesh(&Mesh {
                vertices,
                indices: part.indices.clone(),
                texture: (!part.tint).then(|| self.texture.clone()),
            });
        }
    }
}

const FILES: [(&str, &[u8]); 7] = [
    ("Spearman", include_bytes!("../assets/models/spearman.hmdl")),
    ("Archer", include_bytes!("../assets/models/archer.hmdl")),
    ("Knight", include_bytes!("../assets/models/knight.hmdl")),
    ("Zealot", include_bytes!("../assets/models/zealot.hmdl")),
    ("Champion", include_bytes!("../assets/models/champion.hmdl")),
    ("Seraph", include_bytes!("../assets/models/seraph.hmdl")),
    ("Scout", include_bytes!("../assets/models/scout.hmdl")),
];

thread_local! {
    static MODELS: OnceCell<Vec<(&'static str, &'static Model)>> = const { OnceCell::new() };
}

/// Модель существа вида `name`, если она есть (грифон пока рисуется из примитивов).
/// Первый вызов разбирает файлы и создаёт текстуры: окно уже должно быть открыто.
pub fn model(name: &str) -> Option<&'static Model> {
    MODELS.with(|cell| {
        let models = cell.get_or_init(|| {
            FILES
                .iter()
                .map(|&(name, bytes)| {
                    let data = ModelData::parse(bytes);
                    let texture = Texture2D::from_file_with_format(&data.png, Some(ImageFormat::Png));
                    let model: &'static Model = Box::leak(Box::new(Model { data, texture }));
                    (name, model)
                })
                .collect()
        });
        models.iter().find(|(n, _)| *n == name).map(|&(_, m)| m)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_model_parses_with_all_clips_and_sane_skin() {
        for (name, bytes) in FILES {
            let m = ModelData::parse(bytes);
            for anim in [Anim::Idle, Anim::Walk, Anim::Attack, Anim::Hit, Anim::Death] {
                let d = m.duration(anim);
                assert!(d > 0.3 && d < 3.0, "{name} {anim:?}: {d}");
            }
            for part in &m.parts {
                assert!(part.indices.iter().all(|&i| (i as usize) < part.vertices.len()), "{name}");
                for v in &part.vertices {
                    assert!(v.joints.iter().all(|&j| (j as usize) < m.joints), "{name}");
                    assert!((v.weights.iter().sum::<f32>() - 1.0).abs() < 0.02, "{name}");
                }
            }
        }
    }

    #[test]
    fn idle_figure_stands_on_the_ground_about_one_unit_tall() {
        for (name, bytes) in FILES {
            let m = ModelData::parse(bytes);
            let mats = m.joint_mats(Anim::Idle, 0.0);
            let ys: Vec<f32> = m.parts.iter().flat_map(|p| &p.vertices).map(|v| skin(v, &mats).0.y).collect();
            let (lo, hi) = ys.iter().fold((f32::MAX, f32::MIN), |(a, b), &y| (a.min(y), b.max(y)));
            assert!(lo > -0.05 && lo < 0.1, "{name}: ноги на {lo}");
            assert!(hi > 0.8 && hi < 1.6, "{name}: макушка на {hi}");
        }
    }

    #[test]
    fn loops_wrap_and_one_shots_hold_the_last_frame() {
        let m = ModelData::parse(FILES[2].1);
        let d = m.duration(Anim::Walk);
        let (a, b) = (m.joint_mats(Anim::Walk, 0.1), m.joint_mats(Anim::Walk, 0.1 + d));
        assert!(a.iter().flatten().zip(b.iter().flatten()).all(|(x, y)| (x - y).abs() < 1e-3));
        let d = m.duration(Anim::Death);
        assert_eq!(m.joint_mats(Anim::Death, d), m.joint_mats(Anim::Death, d + 5.0));
    }
}
