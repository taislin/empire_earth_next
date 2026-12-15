//! Resource, movement and role predicates on a unit's class record.

use crate::unit_ids::EEUnitCategory::*;
use crate::unit_ids::EEUnitTypeID::*;
use crate::units::unit_class_fields::EeUnitsUnitClassFields;

impl EeUnitsUnitClassFields {
    pub fn is_drop_site(&self) -> bool {
        let t = self.mUnitType;
        t == kUnitTypeMechZeusPrototype as u32
            || crate::units::cls_dispatch::is_land_building(self.mCategory as usize)
                && t != kUnitTypeFarm as u32
                && t != kUnitTypeDock as u32
                && t != kUnitTypeNavyYard as u32
                && (1..7).contains(&self.mResourceType)
    }

    pub fn is_crusader(&self) -> bool {
        [
            kUnitTypeInf04ShortSwordCrusader as u32,
            kUnitTypeInf06LongSwordCrusader as u32,
            kUnitTypeCav04BronzeSpearCavalryCrusader as u32,
            kUnitTypeCav06KnightCrusader as u32,
        ]
        .contains(&self.mUnitType)
    }

    pub fn is_transport(&self) -> bool {
        [
            kUnitCategoryLandTransport as u32,
            kUnitCategoryHelicopterTransport as u32,
            kUnitCategoryNavalTransport as u32,
            kUnitCategorySpaceTransport as u32,
            kUnitCategoryFortress as u32,
        ]
        .contains(&self.mCategory)
    }

    pub fn is_air_base(&self) -> bool {
        self.mAirTrafficType != 0
            && [kUnitCategoryBuilding as u32, kUnitCategoryNavalBuilding as u32, kUnitCategorySpaceBuilding as u32]
                .contains(&self.mCategory)
    }

    pub fn is_priest(&self) -> bool {
        [
            kUnitCategoryLandPriest as u32,
            kUnitCategoryNavalPriest as u32,
            kUnitCategoryHelicopterPriest as u32,
            kUnitCategoryBuildingPriest as u32,
        ]
        .contains(&self.mCategory)
    }
}

#[cfg(not(test))]
pub fn is_drop_site(class: u64) -> bool {
    crate::units::uu_host::class_read(class, |c| c.unit_class().fields.is_drop_site())
}

#[cfg(not(test))]
pub fn is_crusader(class: u64) -> bool {
    crate::units::uu_host::class_read(class, |c| c.unit_class().fields.is_crusader())
}

#[cfg(not(test))]
pub fn is_transport(class: u64) -> bool {
    crate::units::uu_host::class_read(class, |c| c.unit_class().fields.is_transport())
}

#[cfg(not(test))]
pub fn is_air_base(class: u64) -> bool {
    crate::units::uu_host::class_read(class, |c| c.unit_class().fields.is_air_base())
}

#[cfg(not(test))]
pub fn is_priest(class: u64) -> bool {
    crate::units::uu_host::class_read(class, |c| c.unit_class().fields.is_priest())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn class(unit_type: u32, category: u32) -> EeUnitsUnitClassFields {
        EeUnitsUnitClassFields { mUnitType: unit_type as _, mCategory: category as _, ..Default::default() }
    }

    #[test]
    fn drop_sites_require_a_land_building_and_a_resource_except_for_zeus() {
        assert!(class(kUnitTypeMechZeusPrototype as u32, 0).is_drop_site());
        let mut c = class(5, kUnitCategoryBuilding as u32);
        for resource in 0..=7 {
            c.mResourceType = resource;
            assert_eq!(c.is_drop_site(), (1..=6).contains(&resource));
        }
        c.mResourceType = 2;
        c.mCategory = kUnitCategoryNavalTransport as u32;
        assert!(!c.is_drop_site());
        c.mCategory = kUnitCategoryBuilding as u32;
        for excluded in [kUnitTypeFarm, kUnitTypeDock, kUnitTypeNavyYard] {
            c.mUnitType = excluded as u32;
            assert!(!c.is_drop_site());
        }
    }

    #[test]
    fn the_kind_tests() {
        assert!(class(kUnitTypeCav06KnightCrusader as u32, 0).is_crusader());
        assert!(!class(0x2ea, 0).is_crusader());
        assert!(class(0, kUnitCategoryFortress as u32).is_transport());
        assert!(!class(0, kUnitCategoryBuilding as u32).is_transport());
        assert!(class(0, kUnitCategoryBuildingPriest as u32).is_priest());
        let mut base = class(0, kUnitCategoryNavalBuilding as u32);
        assert!(!base.is_air_base());
        base.mAirTrafficType = 2;
        assert!(base.is_air_base());
    }
}
