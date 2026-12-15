//! Shared physics, effect and air traffic queries.
#![cfg(not(test))]
use crate::world::view::UnitView;

/// Looks up the physics model kind (`0..12`) for a `PhysicsModelHandle` pointing into `pm::MODELS`.
pub(crate) fn physics_model_kind(handle: usize) -> Option<i32> {
    if handle == 0 {
        return None;
    }
    (0..12).find(|&k| crate::units::pm::ee_units_pm_model(k) as usize == handle)
}

/// Keep the source catalog, not a row lock, across the velocity and detail checks.
pub(crate) struct ClassEffect {
    catalog: std::sync::Arc<crate::world::graphic_effects::GraphicEffects>,
    pub(super) handle: u64,
    pub(super) provider: crate::world::effects::Provider,
}

impl ClassEffect {
    pub(super) fn new(world: &crate::World, handle: u64) -> Self {
        Self { catalog: world.shared.graphic_effects.clone(), handle, provider: world.shared.effects }
    }

    pub(super) fn trail(class: u64) -> Option<Self> {
        (crate::units::unit_queries::UnitQueries { class, unit: 0 }).inspect_target(|target| {
            let ctx = target.dispatch()?;
            Some(Self::new(ctx.world, ctx.class.links.mTrailEffect.raw() as u64))
        })
    }

    pub(super) fn ripple(class: u64) -> Option<Self> {
        (crate::units::unit_queries::UnitQueries { class, unit: 0 }).inspect_target(|target| {
            let ctx = target.dispatch()?;
            Some(Self::new(ctx.world, ctx.class.links.mRippleEffect.raw() as u64))
        })
    }

    pub(super) fn linked(&self) -> bool {
        self.handle != 0
    }

    pub(super) fn fields(&self) -> ee_data::tables::EeDataGraphicEffectFields {
        self.catalog.active_fields(self.handle).unwrap_or_default()
    }

    pub(super) fn detailed(&self) -> bool {
        self.fields().mDetailLevel as u32 <= self.catalog.detail()
    }
}

/// `u->mPlayer->mAirTraffic[u->mUnitClass->mAirTrafficType - 1]` (None for no control).
pub(crate) fn air_traffic(u: &UnitView<'_>) -> Option<crate::ids::AtcId> {
    let kind: i32 = u.class()?.unit_class().fields.mAirTrafficType;
    let atc = u.player()?.player().objects.mAirTraffic;
    usize::try_from(kind as i64 - 1).ok().and_then(|i| atc.get(i).copied()).flatten()
}

/// `player->mAirTraffic[kind - 1]` of a live player (its objects record; None for no control).
pub(crate) fn player_atc(player: u64, kind: i64) -> Option<crate::ids::AtcId> {
    let atc = crate::units::uu_host::player_read(player, |p| p.player().objects.mAirTraffic);
    usize::try_from(kind - 1).ok().and_then(|i| atc.get(i).copied()).flatten()
}
