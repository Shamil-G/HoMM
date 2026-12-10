//! Замеры производительности боевого движка. Запуск: cargo bench
//! Отчёты с графиками: target/criterion/report/index.html

use std::hint::black_box;

use criterion::{criterion_group, criterion_main, BenchmarkId, Criterion};

use homm::battle::damage::roll_damage;
use homm::battle::hex::Hex;
use homm::battle::rng::Rng;
use homm::battle::unit::{Side, Stack, KNIGHT, SPEARMAN};
use homm::battle::{ai, Battle};

fn armies(knights: u32, spearmen: u32) -> Vec<Stack> {
    vec![
        Stack::new(KNIGHT, knights, Side::Attacker, Hex::new(0, 5)),
        Stack::new(SPEARMAN, spearmen, Side::Defender, Hex::new(14, 5)),
    ]
}

/// Полный бой ИИ против ИИ, от создания до победителя.
fn full_battle(c: &mut Criterion) {
    let mut group = c.benchmark_group("full_battle");
    group.sample_size(20);
    for (knights, spearmen) in [(10, 60), (1_000, 6_000), (100_000, 600_000), (1_000_000, 6_000_000)] {
        group.bench_with_input(
            BenchmarkId::from_parameter(format!("{knights}v{spearmen}")),
            &(knights, spearmen),
            |b, &(k, s)| {
                b.iter(|| {
                    let mut battle = Battle::new(armies(k, s), 1);
                    ai::play_out(&mut battle);
                    black_box(battle.outcome())
                })
            },
        );
    }
    group.finish();
}

/// Один бросок урона: стоимость растёт с размером отряда.
fn damage_roll(c: &mut Criterion) {
    let mut group = c.benchmark_group("roll_damage");
    for count in [10, 1_000, 100_000] {
        let attacker = Stack::new(KNIGHT, count, Side::Attacker, Hex::new(0, 0));
        let defender = Stack::new(SPEARMAN, 1_000, Side::Defender, Hex::new(1, 0));
        let mut rng = Rng::new(1);
        group.bench_with_input(BenchmarkId::from_parameter(count), &count, |b, _| {
            b.iter(|| black_box(roll_damage(&attacker, &defender, &mut rng)))
        });
    }
    group.finish();
}

/// Поиск достижимых гексов (обход в ширину) на открытом поле.
fn reachable(c: &mut Criterion) {
    let battle = Battle::new(armies(10, 60), 1);
    c.bench_function("reachable_speed7", |b| b.iter(|| black_box(battle.reachable(0))));
}

/// Выбор действия ИИ в начале боя (идёт к врагу, атаки нет).
fn ai_choice(c: &mut Criterion) {
    let battle = Battle::new(armies(10, 60), 1);
    c.bench_function("choose_action", |b| b.iter(|| black_box(ai::choose_action(&battle))));
}

criterion_group!(benches, full_battle, damage_roll, reachable, ai_choice);
criterion_main!(benches);
