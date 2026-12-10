//! Математика анимации боя без графики: рывок при ударе, дрожь при попадании, полёт стрелы,
//! искры. Время `t` везде нормировано 0..1 (от начала до конца эффекта).

use std::f32::consts::{PI, TAU};

pub const LUNGE_TIME: f32 = 0.35;
pub const HIT_TIME: f32 = 0.3;
pub const ARROW_TIME: f32 = 0.3;
pub const SPARK_TIME: f32 = 0.5;
pub const FADE_TIME: f32 = 0.6;

/// Рывок бьющего отряда к цели и назад: смещение вдоль `dir` (единичный вектор) до `reach` пикселей.
pub fn lunge_offset(dir: (f32, f32), t: f32, reach: f32) -> (f32, f32) {
    let k = (PI * t.clamp(0.0, 1.0)).sin() * reach;
    (dir.0 * k, dir.1 * k)
}

/// Дрожь пораженного отряда: колебание, затухающее к концу.
pub fn shake_offset(t: f32, strength: f32) -> (f32, f32) {
    let t = t.clamp(0.0, 1.0);
    let k = (t * 50.0).sin() * strength * (1.0 - t);
    (k, -k * 0.4)
}

/// Положение стрелы на дуге от `from` до `to`; `arc` — высота подъёма в пикселях.
pub fn arrow_pos(from: (f32, f32), to: (f32, f32), t: f32, arc: f32) -> (f32, f32) {
    let t = t.clamp(0.0, 1.0);
    (
        from.0 + (to.0 - from.0) * t,
        from.1 + (to.1 - from.1) * t - arc * (PI * t).sin(),
    )
}

/// Разлёт искр: для каждой — направление (угол) и скорость, детерминированно по `seed`.
pub fn spark_burst(seed: u64, count: usize) -> Vec<(f32, f32)> {
    (0..count)
        .map(|i| {
            let a = crate::scenery::unit(seed, i as i64, 0, 50) * TAU;
            let speed = 60.0 + 90.0 * crate::scenery::unit(seed, i as i64, 1, 51);
            (a, speed)
        })
        .collect()
}

/// Положение искры через `t` (0..1) после старта: летит с торможением.
pub fn spark_pos(origin: (f32, f32), angle: f32, speed: f32, t: f32) -> (f32, f32) {
    let t = t.clamp(0.0, 1.0);
    let dist = speed * SPARK_TIME * (1.0 - (1.0 - t) * (1.0 - t));
    (origin.0 + angle.cos() * dist, origin.1 + angle.sin() * dist)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lunge_starts_and_ends_in_place_and_peaks_in_the_middle() {
        let near = |v: (f32, f32), x: f32, y: f32| (v.0 - x).abs() < 1e-3 && (v.1 - y).abs() < 1e-3;
        assert!(near(lunge_offset((1.0, 0.0), 0.0, 20.0), 0.0, 0.0));
        assert!(near(lunge_offset((1.0, 0.0), 1.0, 20.0), 0.0, 0.0));
        assert!(near(lunge_offset((0.0, 1.0), 0.5, 20.0), 0.0, 20.0));
    }

    #[test]
    fn shake_dies_out() {
        assert_eq!(shake_offset(1.0, 5.0), (0.0, 0.0));
        let big = (0..30).map(|i| shake_offset(i as f32 / 100.0, 5.0).0.abs()).fold(0.0, f32::max);
        assert!(big > 1.0 && big <= 5.0);
    }

    #[test]
    fn arrow_goes_from_shooter_to_target_over_an_arc() {
        assert_eq!(arrow_pos((0.0, 100.0), (200.0, 100.0), 0.0, 30.0), (0.0, 100.0));
        let end = arrow_pos((0.0, 100.0), (200.0, 100.0), 1.0, 30.0);
        assert!((end.0 - 200.0).abs() < 1e-3 && (end.1 - 100.0).abs() < 1e-3);
        assert!((arrow_pos((0.0, 100.0), (200.0, 100.0), 0.5, 30.0).1 - 70.0).abs() < 1e-3);
    }

    #[test]
    fn sparks_are_reproducible_and_fly_outwards() {
        assert_eq!(spark_burst(9, 6), spark_burst(9, 6));
        let (a, s) = spark_burst(9, 1)[0];
        let end = spark_pos((10.0, 10.0), a, s, 1.0);
        assert!((end.0 - 10.0).hypot(end.1 - 10.0) > 20.0);
        assert_eq!(spark_pos((10.0, 10.0), a, s, 0.0), (10.0, 10.0));
    }
}
