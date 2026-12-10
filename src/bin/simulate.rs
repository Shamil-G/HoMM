//! Headless-симулятор: гоняет один и тот же бой с разными seed и печатает статистику.
//! Запуск: cargo run --release --bin simulate [боёв] [рыцарей] [копейщиков]

use std::time::Instant;

use homm::battle::hex::Hex;
use homm::battle::unit::{Side, Stack, KNIGHT, SPEARMAN};
use homm::battle::{ai, Battle, Outcome};

fn main() {
    let arg = |i: usize, default: u64| {
        std::env::args()
            .nth(i)
            .and_then(|a| a.parse().ok())
            .unwrap_or(default)
    };
    let runs = arg(1, 1000);
    let knights = arg(2, 10) as u32;
    let spearmen = arg(3, 60) as u32;

    let started = Instant::now();
    let (mut attacker_wins, mut defender_wins, mut draws) = (0u32, 0u32, 0u32);
    let (mut attacker_loss, mut defender_loss) = (0u64, 0u64);

    for seed in 0..runs {
        let stacks = vec![
            Stack::new(KNIGHT, knights, Side::Attacker, Hex::new(0, 5)),
            Stack::new(SPEARMAN, spearmen, Side::Defender, Hex::new(14, 5)),
        ];
        let mut battle = Battle::new(stacks, seed);
        ai::play_out(&mut battle);
        match battle.outcome() {
            Outcome::Winner(Side::Attacker) => attacker_wins += 1,
            Outcome::Winner(Side::Defender) => defender_wins += 1,
            _ => draws += 1,
        }
        attacker_loss += u64::from(battle.loss_value(Side::Attacker));
        defender_loss += u64::from(battle.loss_value(Side::Defender));
    }

    let elapsed = started.elapsed();
    println!("Боёв: {runs}, армии: {knights} рыцарей против {spearmen} копейщиков");
    println!("Время: {elapsed:.2?} всего, {:.2?} на бой", elapsed / runs as u32);
    println!("Победы атакующего: {attacker_wins}, защитника: {defender_wins}, ничьи: {draws}");
    println!(
        "Средние потери (стоимость): атакующий {}, защитник {}",
        attacker_loss / runs,
        defender_loss / runs
    );
}
