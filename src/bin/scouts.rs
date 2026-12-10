//! Замер разведчиков на `skirmish`: потери игрока с разведчиками и без (у обеих сторон), среднее и стандартное отклонение по боям.
//! Запуск: cargo run --release --bin scouts [боёв на сторону]

use homm::battle::difficulty::{default_threads, losses_parallel};
use homm::battle::scenarios::skirmish_plan;
use homm::battle::search::GOD;
use homm::battle::unit::Side;
use homm::battle::Battle;

fn scenario(seed: u64, scouts: bool) -> Battle {
    let (mut stacks, obstacles) = skirmish_plan(seed);
    if !scouts {
        stacks.retain(|s| !s.kind.scout);
    }
    Battle::with_obstacles(stacks, &obstacles, seed)
}

/// Среднее и стандартное отклонение потерь по боям.
fn stats(losses: &[u64]) -> (f64, f64) {
    let n = losses.len() as f64;
    let mean = losses.iter().sum::<u64>() as f64 / n;
    let var = losses.iter().map(|&l| (l as f64 - mean).powi(2)).sum::<f64>() / n;
    (mean, var.sqrt())
}

fn main() {
    let n: u64 = std::env::args().nth(1).and_then(|a| a.parse().ok()).unwrap_or(16);
    for side in [Side::Attacker, Side::Defender] {
        println!("{side:?}:");
        for scouts in [false, true] {
            let with = move |seed| scenario(seed, scouts);
            let (best, best_sd) = stats(&losses_parallel(&with, side, Some(GOD), 0..n, default_threads()));
            let (plain, plain_sd) = stats(&losses_parallel(&with, side, None, 0..n, default_threads()));
            println!(
                "  {:>12}: оптимум (God) {best:.0} ± {best_sd:.0}, обычный ИИ {plain:.0} ± {plain_sd:.0}",
                if scouts { "с разведчиками" } else { "без" }
            );
        }
    }
}
