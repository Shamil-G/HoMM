//! Оформление поля без графики: детерминированный «шум» и данные о траве, цветах, камешках
//! и видах препятствий. Рисует всё `main.rs`; здесь только числа, чтобы их можно было проверять.
//! Один seed боя даёт одно и то же поле.

use std::f32::consts::TAU;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ObstacleKind {
    Pine,
    Boulder,
    Bush,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum DecalKind {
    Tuft,
    Pebble,
    Flower,
}

/// Мелкая деталь на гексе. Смещение в долях размера гекса от его центра.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Decal {
    pub kind: DecalKind,
    pub dx: f32,
    pub dy: f32,
    /// Случайное число 0..1 для оттенка или размера.
    pub v: f32,
}

/// Хэш (SplitMix64) от seed, пары чисел и «соли».
fn hash(seed: u64, a: i64, b: i64, salt: u64) -> u64 {
    let mut z = seed
        .wrapping_add((a as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15))
        .wrapping_add((b as u64).wrapping_mul(0xC2B2_AE3D_27D4_EB4F))
        .wrapping_add(salt.wrapping_mul(0x1656_67B1_9E37_79F9));
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^ (z >> 31)
}

/// Число 0..1.
pub fn unit(seed: u64, a: i64, b: i64, salt: u64) -> f32 {
    (hash(seed, a, b, salt) >> 40) as f32 / (1u64 << 24) as f32
}

/// Плавный шум 0..1: значения в узлах сетки, между ними сглаженная интерполяция.
pub fn smooth_noise(seed: u64, x: f32, y: f32) -> f32 {
    let (x0, y0) = (x.floor(), y.floor());
    let ease = |t: f32| t * t * (3.0 - 2.0 * t);
    let (tx, ty) = (ease(x - x0), ease(y - y0));
    let at = |dx: i64, dy: i64| unit(seed, x0 as i64 + dx, y0 as i64 + dy, 1);
    let top = at(0, 0) + (at(1, 0) - at(0, 0)) * tx;
    let bottom = at(0, 1) + (at(1, 1) - at(0, 1)) * tx;
    top + (bottom - top) * ty
}

/// Оттенок земли гекса, -1..1: крупные пятна (шум) плюс мелкая рябь.
pub fn tile_shade(seed: u64, col: i32, row: i32) -> f32 {
    let patches = smooth_noise(seed, col as f32 * 0.35, row as f32 * 0.45);
    let ripple = unit(seed, i64::from(col), i64::from(row), 2);
    ((patches - 0.5) * 1.6 + (ripple - 0.5) * 0.5).clamp(-1.0, 1.0)
}

/// Детали на гексе: 2–5 штук внутри круга радиусом 0.75 размера гекса.
pub fn decals(seed: u64, col: i32, row: i32) -> Vec<Decal> {
    let (a, b) = (i64::from(col), i64::from(row));
    let n = 2 + (hash(seed, a, b, 3) % 4) as usize;
    (0..n)
        .map(|i| {
            let salt = 10 + i as u64 * 4;
            let kind = match unit(seed, a, b, salt) {
                k if k < 0.60 => DecalKind::Tuft,
                k if k < 0.85 => DecalKind::Pebble,
                _ => DecalKind::Flower,
            };
            let r = 0.75 * unit(seed, a, b, salt + 1).sqrt();
            let angle = unit(seed, a, b, salt + 2) * TAU;
            Decal { kind, dx: r * angle.cos(), dy: r * angle.sin(), v: unit(seed, a, b, salt + 3) }
        })
        .collect()
}

pub fn obstacle_kind(seed: u64, col: i32, row: i32) -> ObstacleKind {
    match unit(seed, i64::from(col), i64::from(row), 4) {
        k if k < 0.45 => ObstacleKind::Pine,
        k if k < 0.80 => ObstacleKind::Boulder,
        _ => ObstacleKind::Bush,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn same_seed_gives_the_same_field_and_another_seed_a_different_one() {
        assert_eq!(decals(1, 3, 4), decals(1, 3, 4));
        assert_eq!(tile_shade(1, 3, 4), tile_shade(1, 3, 4));
        assert!((0..15).any(|c| tile_shade(1, c, 2) != tile_shade(2, c, 2)));
    }

    #[test]
    fn shade_stays_in_range_and_varies() {
        let all: Vec<f32> = (0..11).flat_map(|r| (0..15).map(move |c| tile_shade(7, c, r))).collect();
        assert!(all.iter().all(|s| (-1.0..=1.0).contains(s)));
        let (lo, hi) = all.iter().fold((1.0f32, -1.0f32), |(l, h), &s| (l.min(s), h.max(s)));
        assert!(hi - lo > 0.5, "поле слишком однотонное: {lo}..{hi}");
    }

    #[test]
    fn decals_lie_inside_the_hex_and_are_all_kinds() {
        let mut kinds = [false; 3];
        for r in 0..11 {
            for c in 0..15 {
                let list = decals(5, c, r);
                assert!((2..=5).contains(&list.len()));
                for d in list {
                    assert!(d.dx.hypot(d.dy) <= 0.75 + 1e-4 && (0.0..=1.0).contains(&d.v));
                    kinds[d.kind as usize] = true;
                }
            }
        }
        assert!(kinds.iter().all(|&k| k));
    }

    #[test]
    fn obstacle_kinds_are_mixed() {
        let kinds: Vec<_> = (0..11).flat_map(|r| (0..15).map(move |c| obstacle_kind(3, c, r))).collect();
        for k in [ObstacleKind::Pine, ObstacleKind::Boulder, ObstacleKind::Bush] {
            assert!(kinds.contains(&k), "нет вида {k:?}");
        }
    }
}
