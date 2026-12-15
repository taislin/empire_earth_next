//! Unit-class properties resolved from the live category and kind flags.
use crate::units::kinds::*;

/// Ordinary clicks ignore ambient objects. Group selection may include a path point.
pub fn pickable(category: usize, unit_type: u32, flare: bool) -> bool {
    let kinds = EE_UNIT_CLASS_KINDS.get(category).copied().unwrap_or(0);
    kinds & EE_CLASS_KIND_AMBIENT == 0 && (kinds & EE_CLASS_KIND_BUILDING == 0 || (!flare && unit_type != 0x16e))
}

pub fn selectable(category: usize, unit_type: u32, flare: bool) -> bool {
    if EE_UNIT_CLASS_KINDS.get(category).is_some_and(|k| k & EE_CLASS_KIND_AMBIENT != 0) {
        unit_type == 0xdf
    } else {
        pickable(category, unit_type, flare)
    }
}

pub fn unload_failed_text(class: u64) -> i32 {
    crate::units::rec::with_class(class, |c| {
        let kinds = class_kinds_of(c.category() as u32);
        if kinds & EE_CLASS_KIND_FORTRESS != 0 {
            0x7c39
        } else if kinds & EE_CLASS_KIND_TRANSPORT != 0 {
            0x7c38
        } else {
            0
        }
    })
    .unwrap_or(0)
}

pub fn is_building(category: usize) -> bool {
    EE_UNIT_CLASS_KINDS.get(category).is_some_and(|k| k & EE_CLASS_KIND_BUILDING != 0)
}

pub fn flies_over(category: usize, domains: u8) -> bool {
    EE_UNIT_CLASS_KINDS.get(category).is_some_and(|k| {
        k & (EE_CLASS_KIND_HELICOPTER_PRIEST | EE_CLASS_KIND_HELICOPTER) != 0
            || (k & EE_CLASS_KIND_TRANSPORT != 0 && domains & 1 != 0)
    })
}

pub fn class_flies_over(class: u64) -> bool {
    crate::units::rec::with_class(class, |c| flies_over(c.category() as usize, c.domains())).unwrap_or(false)
}

/// Aircraft require air traffic control and exclude building classes.
pub fn is_aircraft(c: &crate::world::UnitClass) -> bool {
    use crate::unit_ids::EEUnitCategory::{kUnitCategoryNavalBuilding, kUnitCategorySpaceBuilding};
    let category = c.fields.mCategory;
    c.fields.mAirTrafficType != 0
        && category != kUnitCategoryNavalBuilding as u32
        && category != kUnitCategorySpaceBuilding as u32
        && !is_land_building(category as usize)
}

pub fn class_is_land_building(class: u64) -> bool {
    crate::units::rec::with_class(class, |c| is_land_building(c.category() as usize)).unwrap_or(false)
}

/// Fortresses override the naval and space exclusions before the base building test.
pub fn is_land_building(category: usize) -> bool {
    EE_UNIT_CLASS_KINDS.get(category).is_some_and(|&k| {
        k & EE_CLASS_KIND_FORTRESS != 0
            || (k & (EE_CLASS_KIND_NAVAL_BUILDING | EE_CLASS_KIND_SPACE_BUILDING) == 0
                && k & EE_CLASS_KIND_BUILDING != 0)
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn path_points_are_group_selectable_and_volcanoes_cannot_be_picked() {
        assert!(!pickable(0, 0xdf, false));
        assert!(selectable(0, 0xdf, false));
        assert!(!selectable(0, 0xde, false));
        for query in [pickable, selectable] {
            assert!(!query(2, 0x16e, false));
            assert!(!query(2, 1, true));
            assert!(query(2, 1, false));
            assert!(query(5, 1, true));
        }
    }
    #[test]
    fn flags_match_all_dispatch_categories() {
        for (category, &kinds) in EE_UNIT_CLASS_KINDS.iter().enumerate() {
            assert_eq!(is_land_building(category), matches!(category, 2 | 19 | 24 | 25 | 29 | 30));
            assert_eq!(is_building(category), matches!(category, 2 | 19 | 21 | 24 | 25 | 30 | 32));
            assert_eq!(
                crate::units::cls_condition::can_attack_move(kinds),
                matches!(category, 3 | 4 | 5 | 7 | 8 | 10 | 13 | 14 | 15 | 17 | 23 | 26 | 27 | 31 | 34)
            );
            for domains in [0, 1, 2, 3, 255] {
                let expected =
                    matches!(category, 7 | 26) || (domains & 1 != 0 && matches!(category, 16 | 17 | 18 | 29 | 33));
                assert_eq!(flies_over(category, domains), expected);
            }
        }
        assert!(!is_land_building(256));
        assert!(!is_building(256));
        assert!(!flies_over(256, 1));
    }
}
