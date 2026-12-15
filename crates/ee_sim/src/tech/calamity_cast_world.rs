//! Live cast questions. Resolve the participants together, then release the
//! World before continent queries, unit searches and captured placement checks.
use super::calamity_cast::*;
use super::calamity_class::{self as cc, ClassKey, ClassSnapshot};
use super::calamity_update::{CalamityHost, EeCalamityCall, EeCalamityOp as Op, EeCalamityReply, EeCalamityState};
use crate::scenario::world_views::read_world;
use crate::units::rec::{self, MapSource};
use crate::world::{Map, Unit, WorldView};
use crate::World;
use std::sync::atomic::Ordering;

fn area_on_map(map: &Map, x: u32, y: u32, radius: u32) -> bool {
    let diagonal = (f64::from(radius.wrapping_mul(radius)) * 2.0).sqrt() as f32;
    let r = ee_base::math::um::floor_unsigned(diagonal + 0.5) as u32;
    let has = |x: u32, y: u32| map.tile(x.into(), y.into()).is_some();
    has(x.wrapping_sub(r), y) && has(x.wrapping_add(r), y) && has(x, y.wrapping_sub(r)) && has(x, y.wrapping_add(r))
}

fn unit_type(w: &World, u: &Unit) -> u32 {
    u.unit.mUnitClass.and_then(|id| w.class(id)).map_or(0, |c| c.fields.mUnitType)
}

fn target_flags(w: &World, caster: Option<&Unit>, target: &Unit, set: u32) -> u32 {
    let cx = target.unit.mComplexUnit.and_then(|id| w.units().get(id));
    let ty = unit_type(w, target);
    let mut flags = 0;
    if target.rts.mTileNode.is_some() {
        flags |= EE_CALAMITY_TARGET_ON_MAP;
    }
    if let Some(unit) = caster {
        if std::ptr::eq(unit, target) {
            flags |= EE_CALAMITY_TARGET_IS_CASTER;
        }
        if unit.rts.mPlayer == target.rts.mPlayer {
            flags |= EE_CALAMITY_TARGET_SAME_PLAYER;
        }
        if let (Some(from), Some(to)) =
            (unit.rts.mPlayer.and_then(|id| w.player(id)), target.rts.mPlayer.and_then(|id| w.player(id)))
        {
            if from.saved.mEnemies[to.raw_id() as usize] != 0 {
                flags |= EE_CALAMITY_TARGET_ENEMY;
            }
        }
    }
    if crate::app::unit_sets::contains_in(w, set as usize, ty) {
        flags |= EE_CALAMITY_TARGET_IN_SET;
    }
    if let Some(cx) = cx {
        if cx.complex.mIsFoundation {
            flags |= EE_CALAMITY_TARGET_FOUNDATION;
        }
        if cx.complex.mIsBuilt {
            flags |= EE_CALAMITY_TARGET_BUILT;
        }
        if cx.complex.mIsDisabled {
            flags |= EE_CALAMITY_TARGET_DISABLED;
        }
    }
    if ty == 0x16e {
        flags |= EE_CALAMITY_TARGET_VOLCANO;
    }
    flags
}

#[must_use]
pub struct Cast {
    owner: std::sync::Arc<crate::world::game_hooks::SharedWorld>,
    immunity: super::area_records::AreaSearch,
    class: ClassSnapshot,
    caster: u64,
    #[cfg(not(test))]
    player: u64,
    player_index: i32,
    player_id: usize,
    sees_all: bool,
    radio_man: bool,
    hit_points: i32,
    power: i32,
    target_found: bool,
    flags: u32,
    sphere: f32,
    tile_size: i32,
    ids: [u32; 2],
    near: Vec<u64>,
}

impl Cast {
    pub(crate) fn read(w: &World, class: ClassSnapshot, caster: u64, target: u64, lookup: bool) -> Self {
        let unit = rec::unit_in(w, caster);
        let player_id = unit.and_then(|u| u.rts.mPlayer);
        let player = rec::player_handle_in(w, player_id);
        let owner = player_id.and_then(|id| w.player(id));
        let player_index = WorldView::from_world(w)
            .and_then(|view| {
                (0..view.num_players() as usize).rev().find(|&i| view.player(i).map_or(0, |p| p.handle()) == player)
            })
            .map_or(-1, |i| i as i32);
        let direct = rec::unit_in(w, target);
        let ids = [unit, direct].map(|u| u.map_or(u32::MAX, |u| u.rts.mUnitID));
        let resolved = if lookup { rec::unit_in(w, crate::units::uu_cases::world_unit_in(w, ids[1])) } else { direct };
        let placed = u16::try_from(class.unit_class).ok().and_then(|i| w.class(crate::ids::ClassId::new(i)));
        Self {
            owner: w.shared.clone(),
            immunity: if class.cast.blocked_by_immunity {
                let source = if caster == 0 { 0 } else { player_index as u32 };
                w.shared.areas.search_in(w, super::area_records::Search::Immunity(3), source, None)
            } else {
                Default::default()
            },
            class,
            caster,
            #[cfg(not(test))]
            player: if caster == 0 { rec::player_handle_in(w, crate::ids::PlayerId::new(0)) } else { player },
            player_index,
            player_id: owner.map_or(0, |p| p.raw_id() as usize),
            sees_all: owner.is_some_and(|p| p.rts.mSeesAll),
            radio_man: unit.is_some_and(|u| unit_type(w, u) == 0x2ef),
            hit_points: unit.map_or(0, |u| u.unit.mHitPoints),
            power: unit
                .and_then(|u| u.unit.mComplexUnit)
                .and_then(|id| w.units().get(id))
                .map_or(0, |cx| cx.complex.mPower),
            target_found: resolved.is_some(),
            flags: resolved.map_or(0, |t| target_flags(w, unit, t, class.unit_set)),
            sphere: placed.map_or(0.0, |c| c.fields.mInnerCollisionSphere),
            tile_size: placed.map_or(0, |c| c.fields.mTileSize),
            ids,
            near: Vec::new(),
        }
    }

    /// Outermost CanCastAt record (kind zero). The caller's point is independent
    /// of the integer map tile and must retain its exact floating point bits.
    fn capture_record(&self, at: &[f32; 3], args: &EeCalamityCast, result: i32) -> super::capture_rec::Bytes {
        let mut r = super::capture_rec::Bytes::default();
        r.i32(0).i32(self.class.kind.into()).u32(self.ids[0]);
        for v in at {
            r.f32(*v);
        }
        r.u32(args.x).u32(args.y).u32(args.check.into()).u32(self.ids[1]).i32(result.into());
        r
    }

    pub(crate) fn valid_target(&mut self) -> bool {
        // Fire and plague use the contagion functor's unit set.
        if cc::targets_by_functor(self.class.kind) {
            return self.flags & EE_CALAMITY_TARGET_IN_SET != 0;
        }
        let cast = self.class.cast;
        valid_target(self, &cast)
    }

    pub(crate) fn location(&mut self, x: u32, y: u32) -> bool {
        let cast = EeCalamityCast { x, y, has_caster: self.caster != 0, ..self.class.cast };
        valid_location(self, &cast)
    }
}

impl CalamityHost for Cast {
    fn call(&mut self, _: &mut EeCalamityState, c: &EeCalamityCall) -> EeCalamityReply {
        use crate::astar::cm_unit::PATH_NON_SPACE;
        let mut out = EeCalamityReply::default();
        let (x, y) = (c.index as u32, c.index2 as u32);
        let map = MapSource::Active(0);
        match c.op {
            Op::CasterPlayerIndex => out.value = self.player_index,
            Op::CasterHitPoints => out.value = self.hit_points,
            Op::CasterPower => out.value = self.power,
            Op::TileExists | Op::TileVisible | Op::TerrainType | Op::TileBlocked => {
                map.read(|_, m| {
                    if let Some(tile) = m.tile(x.into(), y.into()) {
                        out.ok = match c.op {
                            Op::TileVisible => self.sees_all || tile.visibility(self.player_id) > 0,
                            Op::TileBlocked => tile.height() < 0.0,
                            Op::TerrainType => {
                                out.value = tile.terrain_type();
                                true
                            }
                            _ => true,
                        }
                    }
                });
            }
            Op::AreaEffect => {
                out.ok = self
                    .immunity
                    .find(ee_base::math::types::Ge2DPoint { x: c.index as f32, y: c.index2 as f32 })
                    .is_some()
            }
            Op::TargetLookup => out.ok = self.target_found,
            Op::ValidLocation => out.ok = self.location(x, y),
            Op::ValidTarget => out.ok = self.valid_target(),
            Op::TargetView => out.flags = self.flags,
            Op::AreaOnMap => out.ok = map.read(|_, m| area_on_map(m, x, y, c.value as u32)).unwrap_or(false),
            Op::ValidTile => out.ok = map.read(|_, m| m.terrain.is_valid_tile(x, y)).unwrap_or(false),
            Op::SpaceMap => out.ok = map.read(|_, m| m.terrain.is_space_map()).unwrap_or(false),
            Op::CasterContinent => {
                out.value = crate::astar::world_view::registered().unit_region_id(self.caster, PATH_NON_SPACE).into()
            }
            Op::TileContinent => {
                out.value = crate::astar::world_view::registered().region_id(c.index, c.index2, PATH_NON_SPACE).into()
            }
            Op::InnerSphere => out.x = self.sphere,
            #[cfg(not(test))]
            Op::UnitsNear => {
                self.near = crate::units::uu_ffi::units_near([c.x, c.y, c.z], c.w);
                out.id = self.near.len() as u32;
                out.value = out.id as i32;
            }
            Op::NearStorm => {
                out.ok = read_world(|w| {
                    rec::unit_in(w, self.near[c.index as usize])
                        .is_some_and(|u| u.unit.mHitPoints > 0 && matches!(unit_type(w, u), 0xb6 | 0x294))
                })
            }
            Op::TileSize => out.value = self.tile_size,
            Op::EdgeTile => {
                out.ok =
                    map.read(|_, m| crate::terrain::ground::is_edge_tile(&m.rts, c.index, c.index2)).unwrap_or(false)
            }
            #[cfg(not(test))]
            Op::TileUnblocked => {
                let tile = map.read(|_, m| m.tile(x.into(), y.into()).map_or(0, |t| t.as_handle())).unwrap_or(0);
                out.ok =
                    crate::units::uu_ffi::ee_units_uu_is_tile_unblocked(self.player, self.class.unit_class, tile) != 0;
            }
            Op::CasterIsRadioMan => out.ok = self.radio_man,
            #[cfg(not(test))]
            Op::TileFree => {
                out.ok = crate::units::uc_rest::tile_free(&mut crate::units::uc_body::game::Game::default(), x, y);
            }
            _ => unreachable!("unexpected cast operation {:?}", c.op),
        }
        out
    }
}

impl Cast {
    /// Resolve the class alongside the caster and target. No map or unit
    /// callbacks run until the caller releases its borrow and calls check.
    pub fn prepare(world: &World, [handle, caster, target]: [u64; 3]) -> Option<Self> {
        let class = world.shared.environment.calamities.class(ClassKey::Handle(handle))?;
        Some(Self::read(world, class, caster, target, true))
    }

    pub fn check(mut self, at: &[f32; 3], [x, y]: [u32; 2], check: bool) -> i32 {
        let outermost = self.owner.environment.calamities.cast_depth.fetch_add(1, Ordering::Relaxed) == 0;
        let args = EeCalamityCast { x, y, check, has_caster: self.caster != 0, ..self.class.cast };
        let result = can_cast_at(&mut self, &args);
        let recording = &self.owner.recording;
        if outermost && recording.active() {
            let r = self.capture_record(at, &args, result);
            recording.commit(super::capture_rec::tag(b"CCAS"), &r.0);
        }
        self.owner.environment.calamities.cast_depth.fetch_sub(1, Ordering::Relaxed);
        result
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tech::calamity_update::kind;

    #[test]
    fn diagonal_extent_requires_all_four_tiles_and_rejects_wrapped_edges() {
        let mut map = Map::new(1.0);
        map.rts.mSize = 7;
        map.reserve_tiles(4);
        map.reset_grid(49);
        for (i, (x, y)) in [(3, 0), (3, 6), (0, 3), (6, 3)].into_iter().enumerate() {
            map.set_grid_slot(x, y, Some(i as u32));
        }
        assert!(area_on_map(&map, 3, 3, 2));
        assert!(!area_on_map(&map, 0, 3, 2));
        map.set_grid_slot(3, 6, None);
        assert!(!area_on_map(&map, 3, 3, 2));
    }

    #[test]
    fn resolved_cast_keeps_placement_fields_and_target_state() {
        let mut world = World::new();
        let (id, h) = world.units_mut().insert(Box::new(Unit::new(true)), false);
        let t = world.units_mut().get_mut(id).unwrap();
        t.rts.mUnitID = 43;
        t.unit.mComplexUnit = Some(id);
        t.complex.mPower = 48;
        t.complex.mIsBuilt = true;
        t.complex.mIsDisabled = true;
        let fields = cc::EeCalamityClassFields {
            mClassEnum: kind::HURRICANE,
            mArea: 7,
            mOverWater: true,
            mIsBlockedByImmunity: true,
            mCost: 49,
            ..Default::default()
        };
        let class = ClassSnapshot::read(15, &fields);
        let host = Cast::read(&world, class, h, h, false);
        assert!(std::sync::Arc::ptr_eq(&host.owner, &world.shared));
        assert!(!std::sync::Arc::ptr_eq(&host.owner, &World::new().shared));
        assert_eq!(host.ids, [43, 43]);
        assert_eq!(host.power, 48);
        let args = EeCalamityCast { x: 10, y: 21, check: true, ..class.cast };
        let expected = [
            0u32,
            kind::HURRICANE as u32,
            43,
            10.5f32.to_bits(),
            21.125f32.to_bits(),
            (-0.0f32).to_bits(),
            10,
            21,
            1,
            43,
            2,
        ];
        assert_eq!(
            host.capture_record(&[10.5, 21.125, -0.0], &args, 2).0,
            expected.into_iter().flat_map(u32::to_le_bytes).collect::<Vec<_>>()
        );
        assert_eq!(
            host.flags & (EE_CALAMITY_TARGET_IS_CASTER | EE_CALAMITY_TARGET_BUILT | EE_CALAMITY_TARGET_DISABLED),
            EE_CALAMITY_TARGET_IS_CASTER | EE_CALAMITY_TARGET_BUILT | EE_CALAMITY_TARGET_DISABLED
        );
        assert_eq!(class.cast.mode, EeCalamityCastMode::Location);
        assert!(class.cast.over_water && class.cast.blocked_by_immunity);
        assert_eq!((class.cast.area, class.cast.cost), (7, 49));
    }
}
