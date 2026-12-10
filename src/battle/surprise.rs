//! Неожиданные удары: урон зависит от того, с какой стороны атакован отряд.
//!
//! У отряда есть «лицо» — одна из шести граней гекса. Три передние грани (прямо и две соседние)
//! — обычный бой. Две боковые грани — фланг, одна задняя — тыл. Первые два неожиданных удара
//! по одному отряду усилены, дальше эффект пропадает.
//!
//! Два вида усиления: удар из засады (и по ошеломлённому после него) — большие множители, при этом
//! засадный удар считается минимум фланговым; обычный удар сбоку или сзади — небольшой бонус за манёвр.

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Hit {
    Front,
    Flank,
    Rear,
}

/// Сторона удара. `facing` — куда смотрит цель, `from` — грань цели, через которую пришёл удар
/// (оба числа от 0 до 5, как у `Hex::direction_to`).
pub fn classify(facing: usize, from: usize) -> Hit {
    match (from + 6 - facing) % 6 {
        0 | 1 | 5 => Hit::Front,
        2 | 4 => Hit::Flank,
        _ => Hit::Rear,
    }
}

/// Бонус за манёвр обычного (не засадного) удара сбоку или сзади, в тысячных:
/// +30 % первым неожиданным ударом, +15 % вторым. `previous` — сколько таких ударов цель уже получила.
pub fn maneuver_permille(hit: Hit, previous: u32) -> u32 {
    match (hit, previous) {
        (Hit::Front, _) => 1000,
        (_, 0) => 1300,
        (_, 1) => 1150,
        _ => 1000,
    }
}

/// Множитель урона в тысячных. `ambush` — удар из засады или по ошеломлённому ею отряду:
/// тогда действуют большие множители засады, иначе — бонус за манёвр.
pub fn strike_permille(hit: Hit, previous: u32, ambush: bool) -> u32 {
    if ambush {
        permille(hit, previous)
    } else {
        maneuver_permille(hit, previous)
    }
}

/// Множитель засады в тысячных. `previous` — сколько неожиданных ударов цель уже получила.
pub fn permille(hit: Hit, previous: u32) -> u32 {
    match (hit, previous) {
        (Hit::Flank, 0) => 1500,
        (Hit::Flank, 1) => 1250,
        (Hit::Rear, 0) => 2000,
        (Hit::Rear, 1) => 1500,
        _ => 1000,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn classify_by_relative_face() {
        // цель смотрит вправо (0): передние грани 0, 1, 5; фланг 2, 4; тыл 3
        assert_eq!(classify(0, 0), Hit::Front);
        assert_eq!(classify(0, 1), Hit::Front);
        assert_eq!(classify(0, 5), Hit::Front);
        assert_eq!(classify(0, 2), Hit::Flank);
        assert_eq!(classify(0, 4), Hit::Flank);
        assert_eq!(classify(0, 3), Hit::Rear);
    }

    #[test]
    fn classify_is_rotation_invariant() {
        for facing in 0..6 {
            let rear = (facing + 3) % 6;
            assert_eq!(classify(facing, rear), Hit::Rear);
            assert_eq!(classify(facing, facing), Hit::Front);
            assert_eq!(classify(facing, (facing + 2) % 6), Hit::Flank);
            assert_eq!(classify(facing, (facing + 4) % 6), Hit::Flank);
        }
    }

    #[test]
    fn surprise_wears_off_after_two_hits() {
        assert_eq!(permille(Hit::Flank, 0), 1500);
        assert_eq!(permille(Hit::Flank, 1), 1250);
        assert_eq!(permille(Hit::Flank, 2), 1000);
        assert_eq!(permille(Hit::Rear, 0), 2000);
        assert_eq!(permille(Hit::Rear, 1), 1500);
        assert_eq!(permille(Hit::Rear, 2), 1000);
    }

    #[test]
    fn maneuver_bonus_is_thirty_then_fifteen_percent_and_smaller_than_ambush() {
        for hit in [Hit::Flank, Hit::Rear] {
            assert_eq!(maneuver_permille(hit, 0), 1300);
            assert_eq!(maneuver_permille(hit, 1), 1150);
            assert_eq!(maneuver_permille(hit, 2), 1000);
            assert!(maneuver_permille(hit, 0) < permille(hit, 0));
        }
        assert_eq!(maneuver_permille(Hit::Front, 0), 1000);
        assert_eq!(strike_permille(Hit::Rear, 0, true), 2000);
        assert_eq!(strike_permille(Hit::Rear, 0, false), 1300);
    }

    #[test]
    fn front_hits_are_never_boosted() {
        for previous in 0..4 {
            assert_eq!(permille(Hit::Front, previous), 1000);
        }
    }

    #[test]
    fn hits_are_ordered_by_severity() {
        assert!(Hit::Front < Hit::Flank && Hit::Flank < Hit::Rear);
    }
}
