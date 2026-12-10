//! Как гибнут разведчики на `skirmish` (обычный ИИ против обычного ИИ): кто, когда и в каком состоянии.
//! Запуск: cargo run --release --bin scout_deaths [боёв]

use homm::battle::scenarios::skirmish;
use homm::battle::unit::Side;
use homm::battle::{ai, Action};

fn main() {
    let n: u64 = std::env::args().nth(1).and_then(|a| a.parse().ok()).unwrap_or(40);
    for side in [Side::Attacker, Side::Defender] {
        let (mut total, mut dead) = (0, 0);
        let (mut rounds, mut by_shot, mut by_melee, mut seen_moving, mut seen_standing, mut end_rounds) = (Vec::new(), 0, 0, 0, 0, Vec::new());
        for seed in 0..n {
            let mut b = skirmish(seed);
            let scouts: Vec<usize> = (0..b.stacks.len()).filter(|&i| b.stacks[i].kind.scout && b.stacks[i].side == side).collect();
            total += scouts.len();
            let mut died = vec![false; scouts.len()];
            while let Some(actor) = b.current() {
                let action = ai::choose_action(&b);
                let was: Vec<(bool, bool)> = scouts.iter().map(|&i| (b.stacks[i].moved_last, b.stacks[i].concealed)).collect();
                if b.apply(action).is_err() && b.apply(Action::Pass).is_err() {
                    break;
                }
                for (k, &i) in scouts.iter().enumerate() {
                    if !died[k] && !b.stacks[i].is_alive() {
                        died[k] = true;
                        dead += 1;
                        rounds.push(b.round);
                        match action {
                            Action::Shoot { .. } => by_shot += 1,
                            _ => by_melee += 1,
                        }
                        let _ = actor;
                        if was[k].0 { seen_moving += 1 } else { seen_standing += 1 }
                    }
                }
            }
            end_rounds.push(b.round);
        }
        rounds.sort_unstable();
        let med = |v: &Vec<u32>| v.get(v.len() / 2).copied().unwrap_or(0);
        println!(
            "{side:?}: погибло {dead} из {total}; ход гибели (медиана) {}, первый {}; выстрелом {by_shot}, в ближнем бою {by_melee}; \
             шёл последним действием {seen_moving}, стоял {seen_standing}; длина боя (медиана) {}",
            med(&rounds),
            rounds.first().copied().unwrap_or(0),
            { end_rounds.sort_unstable(); med(&end_rounds) }
        );
    }
}
