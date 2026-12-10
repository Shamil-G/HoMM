//! Замер для привязки сложности к оптимуму: средние потери игрока каждого уровня силы против обычного ИИ.
//! Запуск: cargo run --release --bin levels [боёв на сторону]

use homm::battle::difficulty::{mean_player_loss, optimum};
use homm::battle::scenarios::mirror_match;
use homm::battle::search::{AVERAGE, EXPERT, NOVICE};
use homm::battle::unit::Side;

fn main() {
    let n: u64 = std::env::args().nth(1).and_then(|a| a.parse().ok()).unwrap_or(15);
    for side in [Side::Attacker, Side::Defender] {
        let best = optimum(mirror_match, side, 0..n);
        println!("{side:?}: оптимум (God) {best:.0}");
        for s in [EXPERT, AVERAGE, NOVICE] {
            let loss = mean_player_loss(mirror_match, side, Some(s), 0..n);
            println!("  {:>8}: потери {loss:.0}, отношение к оптимуму {:.2}", s.name, loss / best);
        }
        let plain = mean_player_loss(mirror_match, side, None, 0..n);
        println!("  {:>8}: потери {plain:.0}, отношение к оптимуму {:.2}", "обычный ИИ", plain / best);
    }
}
