//! Бот-решатель: матч уровней друг против друга на зеркальном сценарии.
//! Запуск: cargo run --release --bin solve [боёв на сторону]
//! Таблица: среднее (потери врага − свои) уровня-строки против уровня-столбца, в стоимости.
//! Каждая пара играет за обе стороны (атакующий/защитник), так что перекос сценария сокращается.

use std::time::Instant;

use homm::battle::scenarios::mirror_match as scenario;
use homm::battle::search::{play, Policy, Searcher, Strength, AVERAGE, EXPERT, GOD, NOVICE};
use homm::battle::unit::Side;

/// Средний выигрыш уровня `a` над `b` за `n` боёв с каждой стороны.
fn edge(a: Strength, b: Strength, n: u64) -> f64 {
    let mut total = 0i64;
    for seed in 0..n {
        for a_attacks in [true, false] {
            let mut battle = scenario(seed);
            let mut pa = Policy::Search(Searcher::new(a, seed));
            let mut pb = Policy::Search(Searcher::new(b, seed + 1_000));
            if a_attacks {
                play(&mut battle, &mut pa, &mut pb);
                total += i64::from(battle.loss_value(Side::Defender)) - i64::from(battle.loss_value(Side::Attacker));
            } else {
                play(&mut battle, &mut pb, &mut pa);
                total += i64::from(battle.loss_value(Side::Attacker)) - i64::from(battle.loss_value(Side::Defender));
            }
        }
    }
    total as f64 / (2 * n) as f64
}

fn main() {
    let n: u64 = std::env::args().nth(1).and_then(|a| a.parse().ok()).unwrap_or(5);
    let levels: [Strength; 4] = [GOD, EXPERT, AVERAGE, NOVICE];
    println!("Боёв на пару: {} ({n} с каждой стороны)", 2 * n);
    let started = Instant::now();
    print!("{:>9}", "");
    for l in levels {
        print!("{:>10}", l.name);
    }
    println!();
    for a in levels {
        print!("{:>9}", a.name);
        for b in levels {
            print!("{:>10.0}", edge(a, b, n));
        }
        println!();
    }
    println!("Время: {:.1?}", started.elapsed());
}
