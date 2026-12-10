//! Перевод кликов игрока в действия боя.

use homm::battle::hex::Hex;
use homm::battle::{Action, Battle};

/// Что произойдёт, если игрок кликнет по гексу `clicked` отрядом `actor`.
/// `closeness(h)` — расстояние от точки клика до центра гекса `h` (меньше — ближе):
/// по нему выбирается, с какой стороны подойти к цели, как в оригинальных Героях.
pub fn click_action(
    battle: &Battle,
    actor: usize,
    clicked: Hex,
    closeness: impl Fn(Hex) -> f32,
) -> Option<Action> {
    let me = &battle.stacks[actor];
    let reachable = battle.reachable_as_seen(actor);

    if let Some(target) = battle.stack_at(clicked).filter(|&t| battle.is_visible_to(me.side, t)) {
        let enemy = &battle.stacks[target];
        if enemy.side == me.side {
            return None;
        }
        if battle.can_shoot(actor) {
            return Some(Action::Shoot { target });
        }
        let from = reachable
            .iter()
            .copied()
            .filter(|h| h.distance(enemy.pos) == 1)
            .min_by(|a, b| closeness(*a).total_cmp(&closeness(*b)))?;
        return Some(Action::Attack { from, target });
    }
    reachable.contains(&clicked).then_some(Action::Move { to: clicked })
}

#[cfg(test)]
mod tests {
    use super::*;
    use homm::battle::unit::{Side, Stack, ARCHER, KNIGHT, SPEARMAN};

    /// Рыцарь (ходит первым, индекс 0) и копейщик врага на гексе `enemy`.
    fn battle(enemy: Hex) -> Battle {
        Battle::new(
            vec![
                Stack::new(KNIGHT, 5, Side::Attacker, Hex::new(5, 5)),
                Stack::new(SPEARMAN, 20, Side::Defender, enemy),
                Stack::new(SPEARMAN, 20, Side::Attacker, Hex::new(0, 0)),
            ],
            1,
        )
    }

    fn no_preference(_: Hex) -> f32 {
        0.0
    }

    #[test]
    fn click_on_reachable_empty_hex_moves() {
        let b = battle(Hex::new(14, 5));
        let to = Hex::new(8, 5);
        assert_eq!(click_action(&b, 0, to, no_preference), Some(Action::Move { to }));
    }

    #[test]
    fn click_on_unreachable_hex_does_nothing() {
        let b = battle(Hex::new(14, 5));
        assert_eq!(click_action(&b, 0, Hex::new(14, 0), no_preference), None);
    }

    #[test]
    fn click_on_own_stack_does_nothing() {
        let b = battle(Hex::new(14, 5));
        assert_eq!(click_action(&b, 0, Hex::new(0, 0), no_preference), None); // свой отряд
        assert_eq!(click_action(&b, 0, Hex::new(5, 5), no_preference), None); // сам себя
    }

    #[test]
    fn click_on_adjacent_enemy_attacks_from_place_when_preferred() {
        let b = battle(Hex::new(6, 5));
        let here = Hex::new(5, 5);
        let closest_to_here = |h: Hex| h.distance(here) as f32;
        assert_eq!(
            click_action(&b, 0, Hex::new(6, 5), closest_to_here),
            Some(Action::Attack { from: here, target: 1 })
        );
    }

    #[test]
    fn attack_position_follows_the_click_side() {
        let b = battle(Hex::new(9, 5));
        let enemy = Hex::new(9, 5);
        // кликнули «слева» от цели: подходим с левой стороны, справа и сверху нельзя
        let left = Hex::new(8, 5);
        let near_left = |h: Hex| h.distance(left) as f32;
        let Some(Action::Attack { from, target }) =
            click_action(&b, 0, enemy, near_left)
        else {
            panic!("ожидалась атака");
        };
        assert_eq!(target, 1);
        assert_eq!(from, left);
        // кликнули «сверху справа»: подходим оттуда
        let up = enemy.neighbors()[1];
        let near_up = |h: Hex| h.distance(up) as f32;
        let Some(Action::Attack { from, .. }) = click_action(&b, 0, enemy, near_up) else {
            panic!("ожидалась атака");
        };
        assert_eq!(from, up);
    }

    /// Стрелок игрока (ходит первым, индекс 0) и копейщик врага на `enemy`.
    fn archer_battle(enemy: Hex) -> Battle {
        Battle::new(
            vec![
                Stack::new(ARCHER, 10, Side::Attacker, Hex::new(0, 5)),
                Stack::new(SPEARMAN, 20, Side::Defender, enemy),
            ],
            1,
        )
    }

    #[test]
    fn archer_shoots_an_enemy_far_away() {
        let b = archer_battle(Hex::new(14, 5));
        assert_eq!(
            click_action(&b, 0, Hex::new(14, 5), no_preference),
            Some(Action::Shoot { target: 1 })
        );
    }

    #[test]
    fn archer_fights_in_melee_when_an_enemy_is_adjacent_or_ammo_is_out() {
        let here = Hex::new(0, 5);
        let near_here = |h: Hex| h.distance(here) as f32;
        let adjacent = archer_battle(Hex::new(1, 5));
        assert_eq!(
            click_action(&adjacent, 0, Hex::new(1, 5), near_here),
            Some(Action::Attack { from: here, target: 1 })
        );
        let mut empty = archer_battle(Hex::new(3, 5));
        empty.stacks[0].shots_left = 0;
        assert!(matches!(
            click_action(&empty, 0, Hex::new(3, 5), near_here),
            Some(Action::Attack { target: 1, .. })
        ));
    }

    #[test]
    fn enemy_out_of_reach_is_not_attackable() {
        let b = battle(Hex::new(14, 5));
        assert_eq!(click_action(&b, 0, Hex::new(14, 5), no_preference), None);
    }
}
