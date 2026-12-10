//! Сложность: победа засчитывается, если потери игрока не больше `оптимум × коэффициент уровня`.
//! Оптимум — средние потери игрока, когда за него играет решатель God против обычного ИИ
//! (скрытая информация: среднее по неизвестному, оно уже внутри решателя и усреднения по seed).

use std::ops::Range;
use std::sync::atomic::{AtomicU64, Ordering};

use super::search::{play, Policy, Searcher, Strength, GOD};
use super::unit::Side;
use super::{Battle, Outcome};

/// Уровень сложности: чем он выше, тем меньше допустимый запас над оптимумом.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Level {
    pub name: &'static str,
    /// Допустимые потери = оптимум × factor.
    pub factor: f64,
}

/// Коэффициенты по замеру `cargo run --release --bin levels` (см. DESIGN.md): Expert-бот теряет 1,5 оптимума,
/// Average и Novice упираются в потолок (теряют всю армию, ~1,75–1,8), поэтому для них коэффициент — допуск,
/// а не замер. God = 1,1: оптимум оценён по ограниченной выборке (~±10 %), ровно 1,0 дало бы проигрыш при идеальной игре.
pub const LEVELS: [Level; 4] = [
    Level { name: "God", factor: 1.1 },
    Level { name: "Expert", factor: 1.5 },
    Level { name: "Average", factor: 1.75 },
    Level { name: "Novice", factor: f64::INFINITY }, // любая победа
];

/// Потери игрока за `side` в одном бою `seed`: за него играет `player` (поиск) или обычный ИИ, враг — обычный ИИ.
fn player_loss(scenario: &impl Fn(u64) -> Battle, side: Side, player: Option<Strength>, seed: u64) -> u64 {
    let mut battle = scenario(seed);
    let mut mine = match player {
        Some(s) => Policy::Search(Searcher::new(s, seed)),
        None => Policy::Default,
    };
    let mut theirs = Policy::Default;
    if side == Side::Attacker {
        play(&mut battle, &mut mine, &mut theirs);
    } else {
        play(&mut battle, &mut theirs, &mut mine);
    }
    u64::from(battle.loss_value(side))
}

/// Играет `player` (уровень силы решателя) за `side` против обычного ИИ; средние потери игрока на `seeds`.
pub fn mean_player_loss(
    scenario: impl Fn(u64) -> Battle,
    side: Side,
    player: Option<Strength>,
    seeds: Range<u64>,
) -> f64 {
    let n = seeds.end - seeds.start;
    let total: u64 = seeds.map(|seed| player_loss(&scenario, side, player, seed)).sum();
    total as f64 / n as f64
}

/// Оптимум игрока за `side`: средние потери God против обычного ИИ.
pub fn optimum(scenario: impl Fn(u64) -> Battle, side: Side, seeds: Range<u64>) -> f64 {
    mean_player_loss(scenario, side, Some(GOD), seeds)
}

/// Сколько потоков отдать расчёту оптимума: ядра минус два (игре и системе), не меньше 1 и не больше 8.
pub fn default_threads() -> usize {
    std::thread::available_parallelism().map_or(1, |n| n.get()).saturating_sub(2).clamp(1, 8)
}

/// То же, что `optimum`, но бои считаются в `threads` потоках (каждый берёт следующий seed). Результат
/// тот же, что у последовательного расчёта: потери целые, порядок суммирования не важен.
pub fn optimum_parallel<F>(scenario: &F, side: Side, seeds: Range<u64>, threads: usize) -> f64
where
    F: Fn(u64) -> Battle + Sync,
{
    let n = seeds.end - seeds.start;
    let next = AtomicU64::new(seeds.start);
    let total = AtomicU64::new(0);
    std::thread::scope(|scope| {
        for _ in 0..threads.clamp(1, n.max(1) as usize) {
            scope.spawn(|| loop {
                let seed = next.fetch_add(1, Ordering::Relaxed);
                if seed >= seeds.end {
                    break;
                }
                total.fetch_add(player_loss(scenario, side, Some(GOD), seed), Ordering::Relaxed);
            });
        }
    });
    total.load(Ordering::Relaxed) as f64 / n as f64
}

/// Потери игрока в каждом бою `seeds` (по порядку seed): `player` — уровень решателя или обычный ИИ (`None`), бои в `threads` потоках.
pub fn losses_parallel<F>(scenario: &F, side: Side, player: Option<Strength>, seeds: Range<u64>, threads: usize) -> Vec<u64>
where
    F: Fn(u64) -> Battle + Sync,
{
    let n = seeds.end - seeds.start;
    let next = AtomicU64::new(seeds.start);
    let found = std::sync::Mutex::new(Vec::new());
    std::thread::scope(|scope| {
        for _ in 0..threads.clamp(1, n.max(1) as usize) {
            scope.spawn(|| loop {
                let seed = next.fetch_add(1, Ordering::Relaxed);
                if seed >= seeds.end {
                    break;
                }
                let loss = player_loss(scenario, side, player, seed);
                found.lock().expect("поток не паниковал").push((seed, loss));
            });
        }
    });
    let mut found = found.into_inner().expect("поток не паниковал");
    found.sort_unstable();
    found.into_iter().map(|(_, loss)| loss).collect()
}

/// Итог боя для игрока за `side` по правилам сложности.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Verdict {
    /// Бой не выигран.
    Defeat,
    /// Выигран, но потери выше допустимых.
    TooCostly { loss: u32, limit: f64 },
    /// Выигран в пределах допустимых потерь.
    Win { loss: u32, limit: f64 },
}

/// Допустимые потери: `max(оптимум, floor) × factor`. `floor` — цена самого дешёвого существа,
/// чтобы нулевой оптимум не давал нулевой допуск.
pub fn loss_limit(optimum: f64, floor: f64, level: Level) -> f64 {
    if level.factor.is_infinite() {
        return f64::INFINITY; // 0 × ∞ дало бы NaN, а любая победа должна проходить
    }
    optimum.max(floor) * level.factor
}

/// Вердикт по законченному (или идущему) бою.
pub fn verdict(battle: &Battle, side: Side, optimum: f64, floor: f64, level: Level) -> Verdict {
    let loss = battle.loss_value(side);
    let limit = loss_limit(optimum, floor, level);
    if battle.outcome() != Outcome::Winner(side) {
        Verdict::Defeat
    } else if f64::from(loss) <= limit {
        Verdict::Win { loss, limit }
    } else {
        Verdict::TooCostly { loss, limit }
    }
}

/// Засчитана ли победа.
pub fn is_win(battle: &Battle, side: Side, optimum: f64, floor: f64, level: Level) -> bool {
    matches!(verdict(battle, side, optimum, floor, level), Verdict::Win { .. })
}

/// На каком уровне пройден бой: самый трудный уровень, чьи условия выполнены (индекс в `LEVELS`).
/// `None` — бой не выигран. Уровни идут от трудного к лёгкому, поэтому берётся первый подходящий.
pub fn achieved_level(battle: &Battle, side: Side, optimum: f64, floor: f64) -> Option<usize> {
    LEVELS.iter().position(|&level| is_win(battle, side, optimum, floor, level))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::battle::hex::Hex;
    use crate::battle::unit::{Stack, KNIGHT, SPEARMAN};

    fn duel(seed: u64) -> Battle {
        let stacks = vec![
            Stack::new(KNIGHT, 9, Side::Attacker, Hex::new(0, 5)),
            Stack::new(SPEARMAN, 25, Side::Defender, Hex::new(14, 5)),
        ];
        Battle::new(stacks, seed)
    }

    fn finished(seed: u64) -> Battle {
        let mut b = duel(seed);
        crate::battle::ai::play_out(&mut b);
        b
    }

    #[test]
    fn god_is_no_worse_than_plain_ai_for_the_player() {
        let god = optimum(duel, Side::Attacker, 0..6);
        let plain = mean_player_loss(duel, Side::Attacker, None, 0..6);
        assert!(god <= plain, "God {god} > ИИ {plain}");
    }

    #[test]
    fn parallel_optimum_equals_sequential_for_any_thread_count() {
        let seeds = 0..6;
        let sequential = optimum(duel, Side::Attacker, seeds.clone());
        for threads in [1, 2, 4, 16] {
            assert_eq!(optimum_parallel(&duel, Side::Attacker, seeds.clone(), threads), sequential, "потоков: {threads}");
        }
        assert!((1..=8).contains(&default_threads()));
    }

    #[test]
    fn win_needs_both_victory_and_loss_within_the_limit() {
        let b = finished(1);
        let loss = f64::from(b.loss_value(Side::Attacker));
        let won = b.outcome() == Outcome::Winner(Side::Attacker);
        assert!(won, "сценарий теста должен давать победу атакующих");
        let level = Level { name: "t", factor: 1.5 };
        assert!(is_win(&b, Side::Attacker, loss / 1.5, 0.0, level)); // ровно на границе
        assert!(!is_win(&b, Side::Attacker, loss / 1.5 - 1.0, 0.0, level)); // чуть больше допуска
        assert!(!is_win(&b, Side::Defender, 1e9, 0.0, level)); // чужая победа не в счёт
    }

    #[test]
    fn zero_optimum_still_allows_the_floor() {
        let b = finished(1);
        let loss = f64::from(b.loss_value(Side::Attacker));
        let level = Level { name: "t", factor: 1.0 };
        assert!(is_win(&b, Side::Attacker, 0.0, loss, level));
        assert!(!is_win(&b, Side::Attacker, 0.0, loss - 1.0, level));
    }

    #[test]
    fn verdict_tells_defeat_from_a_costly_win() {
        let b = finished(1);
        let loss = b.loss_value(Side::Attacker);
        let level = Level { name: "t", factor: 1.0 };
        assert!(matches!(verdict(&b, Side::Attacker, f64::from(loss), 0.0, level), Verdict::Win { .. }));
        assert!(matches!(verdict(&b, Side::Attacker, f64::from(loss) - 1.0, 0.0, level), Verdict::TooCostly { .. }));
        assert_eq!(verdict(&b, Side::Defender, 1e9, 0.0, level), Verdict::Defeat);
    }

    #[test]
    fn achieved_level_is_the_hardest_one_whose_limit_is_met() {
        let b = finished(1);
        let loss = f64::from(b.loss_value(Side::Attacker));
        assert!(loss > 0.0, "в сценарии теста должны быть потери");
        // оптимум равен потерям: проходится самый трудный уровень God (1,1 × оптимум ≥ потерь)
        assert_eq!(achieved_level(&b, Side::Attacker, loss, 0.0), Some(0));
        // каждый следующий уровень мягче: оптимум, при котором потери ровно на границе уровня i
        for (i, level) in LEVELS.iter().enumerate().filter(|(_, l)| l.factor.is_finite()) {
            let optimum = loss / level.factor;
            let got = achieved_level(&b, Side::Attacker, optimum + 1e-6, 0.0).unwrap();
            assert!(got <= i, "уровень {i}: получено {got}");
            let tighter = achieved_level(&b, Side::Attacker, optimum - 1.0, 0.0);
            assert!(tighter.is_none_or(|t| t > i), "при меньшем оптимуме уровень не может стать труднее");
        }
        // Novice засчитывает любую победу
        assert_eq!(achieved_level(&b, Side::Attacker, 0.0, 0.0), Some(LEVELS.len() - 1));
        // чужая победа и поражение — не уровень
        assert_eq!(achieved_level(&b, Side::Defender, loss, 0.0), None);
    }

    #[test]
    fn harder_levels_are_stricter() {
        assert!(LEVELS.windows(2).all(|w| w[0].factor <= w[1].factor));
    }
}
