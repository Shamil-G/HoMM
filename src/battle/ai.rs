//! Простой ИИ: стрелок стреляет, остальные бьют цель, за которую ожидают убрать больше
//! всего стоимости, иначе идут к ближайшему врагу кратчайшим путём в обход препятствий.
//! Бьёт предпочтительно с фланга и тыла. Спрятанных врагов не видит. Случайность не использует.

use std::collections::VecDeque;

use super::damage::{expected_damage, expected_shot_damage};
use super::hex::{Hex, CELLS};
use super::surprise;
use super::unit::{Side, Stack};
use super::{Action, Battle, Outcome};

/// Ожидаемая стоимость убитых существ при уроне `damage`.
fn kill_value(damage: f64, enemy: &Stack) -> f64 {
    (damage / f64::from(enemy.kind.hp)).min(f64::from(enemy.count())) * f64::from(enemy.kind.cost)
}

/// Длина кратчайшего пути до ближайшего из `sources` в обход препятствий.
/// Отряды путь не перекрывают: это оценка направления, а не маршрут.
fn path_distances(battle: &Battle, sources: impl Iterator<Item = Hex>) -> [i32; CELLS] {
    let mut dist = [i32::MAX; CELLS];
    let mut queue = VecDeque::new();
    for s in sources {
        dist[s.index()] = 0;
        queue.push_back(s);
    }
    while let Some(h) = queue.pop_front() {
        for n in h.neighbors() {
            if n.in_bounds() && !battle.is_obstacle(n) && dist[n.index()] == i32::MAX {
                dist[n.index()] = dist[h.index()] + 1;
                queue.push_back(n);
            }
        }
    }
    dist
}

/// Во сколько раз усилится удар по `enemy` с гекса `from` (засада считается флангом).
pub fn bonus(me: &Stack, enemy: &Stack, from: Hex) -> f64 {
    let mut hit = surprise::classify(enemy.facing, enemy.nearest_cell(from).direction_to(from));
    let from_ambush = me.hidden || enemy.stun_hits > 0;
    if from_ambush {
        hit = hit.max(surprise::Hit::Flank);
    }
    f64::from(surprise::strike_permille(hit, enemy.surprise_hits, from_ambush)) / 1000.0
}

/// Гексы у границы, противоположной стороне: куда идти, пока врагов не видно.
fn far_edge(side: Side) -> impl Iterator<Item = Hex> {
    let col = if side == Side::Attacker { super::hex::WIDTH - 1 } else { 0 };
    (0..super::hex::HEIGHT).map(move |row| Hex::new(col, row))
}

/// Лучше ли цель (`rank`, `value`) текущей лучшей: меньший ранг важнее, затем больше стоимость.
fn beats(rank: usize, value: f64, best: Option<(usize, f64)>) -> bool {
    best.is_none_or(|(r, v)| rank < r || (rank == r && value > v))
}

/// Разведчик не бьёт: встаёт вплотную к цели, которой стрелки его стороны нанесут больше всего вреда
/// (наводчик удваивает их выстрелы), и стоит неподвижно. `None` — врагов не видно, идёт как обычно.
fn scout_action(battle: &Battle, actor: usize) -> Option<Action> {
    let me = &battle.stacks[actor];
    let enemies: Vec<&Stack> = battle.stacks.iter().filter(|e| e.is_alive() && !e.invisible() && e.side != me.side).collect();
    if enemies.is_empty() {
        return None;
    }
    let shooters: Vec<&Stack> = battle
        .stacks
        .iter()
        .enumerate()
        .filter(|(i, s)| *i != actor && s.is_alive() && s.side == me.side && s.shots_left > 0)
        .map(|(_, s)| s)
        .collect();
    let value = |e: &Stack| {
        if shooters.is_empty() {
            f64::from(e.count()) * f64::from(e.kind.cost)
        } else {
            shooters.iter().map(|s| kill_value(expected_shot_damage(s, e), e)).sum()
        }
    };
    let target = enemies.iter().copied().max_by(|a, b| value(a).total_cmp(&value(b)))?;
    // Осторожный: встаёт в двух-трёх клетках от цели (сначала два, затем три), не вплотную (вплотную его бьют),
    // и стоит; уже стоящего в четырёх не трогает: второй подход на виду у врага обычно ему стоит жизни.
    if (2..=4).contains(&me.distance_to_stack(target)) {
        return Some(Action::Pass);
    }
    let reachable = battle.reachable(actor);
    let safe = |h: &Hex| enemies.iter().all(|e| e.distance_to(*h) > 1);
    let at = |d: i32| reachable.iter().copied().filter(|h| target.distance_to(*h) == d && safe(h)).min_by_key(|h| h.distance(me.pos));
    let to = at(2).or_else(|| at(3)).or_else(|| reachable.iter().copied().min_by_key(|h| target.distance_to(*h)))?;
    Some(if to == me.pos { Action::Pass } else { Action::Move { to } })
}

pub fn choose_action(battle: &Battle) -> Action {
    choose_action_ranked(battle, |_| 0)
}

/// То же, но цели с меньшим `rank(индекс отряда)` предпочитаются любым другим; при равном ранге
/// решает ожидаемая стоимость убитых.
pub fn choose_action_ranked(battle: &Battle, rank: impl Fn(usize) -> usize) -> Action {
    let Some(actor) = battle.current() else {
        return Action::Pass;
    };
    if battle.pending_upgrade().is_some() {
        return Action::Choose { index: 0 };
    }
    let me = &battle.stacks[actor];
    let enemies = || {
        battle
            .stacks
            .iter()
            .enumerate()
            .filter(|(_, e)| e.is_alive() && !e.invisible() && e.side != me.side)
    };

    if me.kind.scout {
        if let Some(action) = scout_action(battle, actor) {
            return action;
        }
    }

    if battle.can_shoot(actor) {
        let mut best: Option<(usize, f64, usize)> = None;
        for (target, enemy) in enemies() {
            let value =
                kill_value(expected_shot_damage(me, enemy)
                    * bonus(me, enemy, me.pos)
                    * f64::from(battle.cover_permille(actor, target))
                    * f64::from(battle.spotter_permille(actor, target))
                    / 1_000_000.0,
                enemy,
            );
            let r = rank(target);
            if beats(r, value, best.map(|(r, v, _)| (r, v))) {
                best = Some((r, value, target));
            }
        }
        if let Some((_, _, target)) = best {
            return Action::Shoot { target };
        }
    }

    let reachable = battle.reachable(actor);
    let mut best: Option<(usize, f64, Action)> = None;
    for (target, enemy) in enemies() {
        let Some((from, pm)) = battle
            .positions_to_strike(actor, target, &reachable, true)
            .into_iter()
            .map(|h| (h, bonus(me, enemy, h)))
            .max_by(|a, b| a.1.total_cmp(&b.1))
        else {
            continue;
        };
        let value = kill_value(expected_damage(me, enemy) * pm, enemy);
        let r = rank(target);
        if beats(r, value, best.map(|(r, v, _)| (r, v))) {
            best = Some((r, value, Action::Attack { from, target }));
        }
    }
    if let Some((_, _, action)) = best {
        return action;
    }

    if me.hidden {
        return Action::Pass; // сидим в засаде, пока не появится удар
    }
    let dist = if enemies().next().is_some() {
        path_distances(battle, enemies().flat_map(|(_, e)| e.cells()))
    } else {
        path_distances(battle, far_edge(me.side).filter(|h| !battle.is_obstacle(*h)))
    };
    match reachable.iter().copied().min_by_key(|h| dist[h.index()]) {
        Some(to) if to != me.pos => Action::Move { to },
        _ => Action::Pass,
    }
}

/// Доигрывает бой ИИ за обе стороны.
pub fn play_out(battle: &mut Battle) {
    while battle.outcome() == Outcome::Ongoing {
        let action = choose_action(battle);
        battle.apply(action).expect("ИИ выдал недопустимое действие");
    }
}
