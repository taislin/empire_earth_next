//! The heads of the simulation's classes whose record bases follow only a vtable pointer, records and such heads
//! (ee_base::record_head; docs/progress/headers.md "Record bases"): a record's offset in its class is its field's
//! `offset_of!` here, a constant. `EEWorldLayoutRegister` checks every head once at start-up
//! ([`ee_world_record_bases_check`]), so a view may read a record at its head's offset instead of a layout entry.

use ee_base::record_head::{self, NESynchronousCommunicationsHead, RecordBase, UReferenceCounterHead};

use crate::app::options_fields::{EeAppOptionsFields, EeAppOptionsPlayerFields};
use crate::records::{EeClientFields, EeEnvironmentFields, EeGameStateFields, EeServerFields};
use crate::tech::calamity_record::{EeCalamityFields, EeCalamityLinks, EeCalamityTail};
use ee_data::tables::EeDataTerrainFields;

use crate::tech::area_effect::{
    EeAreaEffectCount, EeAreaEffectFields, EeAreaEffectTemplateFields, EeAreaEffectTemplateLinks,
};
use crate::tech::nodes::{EeTechNodeFields, EeTechTreeFields};
use crate::world::stats_fields::{EeUnitsUnitClassUpgradeFields, EeUnitsUnitClassUpgradeLinks};
use crate::world::unit_class_fields::{EeUnitsUnitClassFields, EeUnitsUnitClassLinks};

ee_base::record_head! {
    /// `EEUnitClass : UReferenceCounter, EeUnitsUnitClassFields, EeUnitsUnitClassLinks`.
    pub struct UnitClassHead for "EEUnitClass" {
        head { counter: UReferenceCounterHead }
        records { fields: EeUnitsUnitClassFields, links: EeUnitsUnitClassLinks }
    }
}

ee_base::record_head! {
    /// `EEUnitClassUpgrade : EeUnitsUnitClassUpgradeLinks, EeUnitsUnitClassUpgradeFields` (no vtable since
    /// player/tech round 9).
    pub struct UnitClassUpgradeHead for "EEUnitClassUpgrade" {
        records { links: EeUnitsUnitClassUpgradeLinks, fields: EeUnitsUnitClassUpgradeFields }
    }
}

/// Compatibility alias for [`crate::world::player::Player`] while WP-A/WP-E callers migrate off `PlayerHead`.
pub use crate::world::player::Player as PlayerHead;

ee_base::record_head! {
    /// `EETechTreeNode : EeTechNodeFields` (no vtable).
    pub struct TechNodeHead for "EETechTreeNode" {
        records { fields: EeTechNodeFields }
    }
}

ee_base::record_head! {
    /// `EETechTree : EeTechTreeFields` (no vtable).
    pub struct TechTreeHead for "EETechTree" {
        records { fields: EeTechTreeFields }
    }
}

ee_base::record_head! {
    /// `EECalamity : EeCalamityFields, EeCalamityLinks, EeCalamityTail` (no vtable since units round 19; the whole
    /// object since game core round 25: the Rust allocates it as this head).
    pub struct CalamityHead for "EECalamity" {
        records { fields: EeCalamityFields, links: EeCalamityLinks, tail: EeCalamityTail }
    }
}

ee_base::record_head! {
    /// `EEEnvironmentManager : EeEnvironmentFields` (no vtable since game core round 24).
    pub struct EnvironmentManagerHead for "EEEnvironmentManager" {
        records { fields: EeEnvironmentFields }
    }
}

ee_base::record_head! {
    /// `EEGameState : EeGameStateFields` (no TSLockable base and no vtable since LLE/UI round 13).
    pub struct GameStateHead for "EEGameState" {
        records { fields: EeGameStateFields }
    }
}

ee_base::record_head! {
    /// `EEGameOptions : EeAppOptionsFields` (no vtable).
    pub struct GameOptionsHead for "EEGameOptions" {
        records { fields: EeAppOptionsFields }
    }
}

ee_base::record_head! {
    /// `EEGameOptionsPlayer : EeAppOptionsPlayerFields` (no vtable).
    pub struct GameOptionsPlayerHead for "EEGameOptionsPlayer" {
        records { fields: EeAppOptionsPlayerFields }
    }
}

ee_base::record_head! {
    /// `EETerrainTable : EeDataTerrainFields, EeDataMediaUse` (no vtable since game core round 25).
    pub struct TerrainTableHead for "EETerrainTable" {
        records { fields: EeDataTerrainFields }
    }
}

ee_base::record_head! {
    /// `EEServer : NESynchronousServer, EeServerFields` (the server adds no member to its communications base).
    pub struct ServerHead for "EEServer" {
        head { comms: NESynchronousCommunicationsHead }
        records { fields: EeServerFields }
    }
}

ee_base::record_head! {
    /// `EEClient : NESynchronousClient, EeClientFields` (as the server).
    pub struct ClientHead for "EEClient" {
        head { comms: NESynchronousCommunicationsHead }
        records { fields: EeClientFields }
    }
}

ee_base::record_head! {
    /// `EEAreaEffect : EeAreaEffectCount, EeAreaEffectFields` (player/tech round 8: a Rust-owned object, no vtable;
    /// ee_game area_effect_store.rs makes and frees it as this head).
    pub struct AreaEffectHead for "EEAreaEffect" {
        records { count: EeAreaEffectCount, fields: EeAreaEffectFields }
    }
}

ee_base::record_head! {
    /// `EEAreaEffectTemplate : EeAreaEffectCount, EeAreaEffectTemplateFields, EeAreaEffectTemplateLinks` (likewise).
    pub struct AreaEffectTemplateHead for "EEAreaEffectTemplate" {
        records { count: EeAreaEffectCount, fields: EeAreaEffectTemplateFields, links: EeAreaEffectTemplateLinks }
    }
}

/// Every remaining C++-instantiated head's record bases (checked at start-up by `EEWorldLayout.cpp`).
pub const HEADS: &[&[RecordBase]] = &[ServerHead::BASES];

/// Checks the caller's record bases once at start-up: false, with each difference on stderr, when one differs from
/// its head's, a head lacks one or a head was not checked.
pub fn ee_world_record_bases_check(bases: &[RecordBase]) -> bool {
    let cpp: Vec<(String, String, u64)> =
        bases.iter().map(|b| (b.class.to_owned(), b.record.to_owned(), b.offset as u64)).collect();
    match record_head::check(&cpp, HEADS) {
        Ok(()) => true,
        Err(e) => {
            eprintln!("EE-RECORD-BASES: {e}");
            false
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_class_without_a_vtable_has_its_first_record_at_zero() {
        assert_eq!(TechNodeHead::BASES[0].offset, 0);
        assert_eq!(TechTreeHead::BASES[0].offset, 0);
    }
}
