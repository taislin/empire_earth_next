//! Copy only owned placement data before invoking game services.
use super::ghost_body::*;
use super::obj_fields::{GhostKey, GhostView};
use crate::World;

impl Class {
    pub(super) fn from_fields(handle: u64, f: &crate::world::unit_class_fields::EeUnitsUnitClassFields) -> Self {
        Self {
            handle,
            kind: f.mUnitType as i32 as i64,
            category: f.mCategory as i64,
            size: f.mTileSize as i64,
            fixed: f.mMaxAngularVelocity == 0.,
            complex: f.mIsComplex == 1,
            overlap: f.mOverlapUnitSet,
        }
    }
    #[cfg(not(test))]
    fn resolve(handle: u64) -> Self {
        super::host_fwd::class_fields_opt(handle).map_or_else(Self::default, |f| Self::from_fields(handle, &f))
    }
}

impl Placement {
    pub(crate) fn read(w: &World, g: u64) -> Option<Self> {
        GhostKey::Handle(g).read(w).map(Self::from_view)
    }

    fn from_view(view: GhostView<'_>) -> Self {
        let GhostView { world: w, ghost: o, class } = view;
        let f = &o.fields;
        let player = f.mPlayer.raw() as u64;
        let owner = w.player_by_handle(player);
        let upgrade = class.and_then(|c| owner?.objects.upgrades.get(c.kind as u32 as usize).copied());
        Self {
            class: class.unwrap_or_default(),
            tile: [f.mTileX, f.mTileY],
            transformation: o.transformation,
            player,
            player_id: owner.map(|p| p.raw_id()),
            free_camera: w.shared.camera.free(),
            placeable: f.mCanPlace,
            no_media: f.mNoMedia,
            upgrade,
            model: upgrade.and_then(|h| w.upgrade(h)).map(|u| u.model_handle()),
        }
    }

    #[cfg(not(test))]
    pub(crate) fn get(owner: &dyn crate::world::game_hooks::GameWorld, g: u64) -> Option<Self> {
        crate::app::ghosts::inspect(owner, GhostKey::Handle(g), |list| list.placement())
    }
}

#[cfg(not(test))]
mod live {
    use super::game::{PlacementQueries, Preview};
    use super::*;
    use crate::app::ghosts;
    use crate::units::{
        host_fwd,
        obj_fields::{self, ghost_id, GhostObj},
        rec, ucn_noted, uu_cloak,
    };
    impl<C: PlacementQueries> Preview<'_, C> {
        // Gate turns emit a capture note. Keep the transform and model together
        // across that call, then publish the frame and orientation in one edit.
        fn pose(&mut self, g: u64, turn: impl FnOnce(&mut ee_base::math::types::GeTransformation) -> i32) {
            let Some((mut placement, graphics)) =
                ghosts::inspect(self.owner, GhostKey::Handle(g), |list| list.pose_source())
            else {
                return;
            };
            let index = turn(&mut placement.transformation);
            let frame = placement
                .model
                .and_then(|model| graphics.fields(model))
                .and_then(|gfx| gfx.mStartFrames.get(index as usize).copied())
                .unwrap_or(0) as i32;
            self.edit(g, |o| {
                o.transformation = placement.transformation;
                o.fields.mFrame = frame;
                o.fields.mAnimation = index;
            });
        }
    }
    impl<C: PlacementQueries> GhostHost for Preview<'_, C> {
        type Guard = ee_base::ts::safe::SectionGuard;
        fn lock(&self) -> Self::Guard {
            self.preview.section.lock()
        }
        fn changed(&mut self, on: bool) {
            self.preview.set_visible(on);
        }
        fn parts<const N: usize>(&self, i: usize) -> (usize, [u64; N]) {
            let (count, parts) = ghosts::parts::<N>(self.owner, i);
            (count, parts.map(|id| id.map_or(0, |id| id.to_raw())))
        }
        fn clear(&mut self) {
            ghosts::clear(self.owner);
        }
        fn create(&mut self, class: Class, player: u64, no_media: bool) -> u64 {
            crate::units::ghost_more::construct(self.owner, class, player, no_media)
        }
        fn classes<const N: usize>(&self, indices: [i64; N]) -> [Class; N] {
            use crate::units::uu::PlacementRead;
            crate::units::uu_host::Game.read_placement(|reader| {
                indices.map(|index| {
                    reader.class_at(index as usize).map(|c| Class::from_fields(c.obj, &c.fields)).unwrap_or_default()
                })
            })
        }
        fn gate_class(&self, handle: u64) -> Class {
            Class::resolve(host_fwd::class_of_kind(handle, crate::units::kinds::EE_CLASS_KIND_GATE))
        }
        fn wall_class(&self, player: u64, tech: i64) -> Class {
            Class::resolve(crate::units::tech_cases::wall_class(player, tech))
        }
        fn farm_type(&self, player: u64) -> i64 {
            i64::from(crate::units::uc_host_fwd::farm_type(player))
        }
        fn wall_piece(&mut self, index: i32) -> (usize, bool) {
            let mut flag = false;
            let part = crate::units::ucb_release::game::ee_units_ucb_wall_piece_part(index, &mut flag);
            (part as usize, flag)
        }
        fn orient_wall(&mut self, g: u64, corner: i32) {
            self.pose(g, |t| crate::units::uu_ffi::orient_wall_piece(t, corner));
        }
        fn animate(&mut self, g: u64, index: i32) {
            self.pose(g, |_| index);
        }
        fn placeable_at(&self, index: usize) -> bool {
            ghosts::inspect(self.owner, GhostKey::Index(index), |list| list.placeable())
        }
        fn placement(&self, g: u64) -> Placement {
            Placement::get(self.owner, g).unwrap_or_default()
        }
        fn edit(&mut self, g: impl Into<obj_fields::GhostEdit>, edit: impl FnOnce(&mut GhostObj)) {
            let target = g.into();
            let mut action = Some(edit);
            self.owner.write(std::panic::Location::caller(), &mut |world| {
                target.apply(world, action.take().expect("one placement edit"));
            });
        }
        fn terrain(&self, x: i64, y: i64) -> Option<i32> {
            self.owner.inspect(|w| rec::MapSource::Active(0).select(w)?.tile(x, y).map(|t| t.terrain_type()))
        }
        fn terrain_height(&self, x: i32, y: i32) -> f32 {
            crate::units::uu_host::ee_units_uu_host_mesh_z(0, x, y)
        }
        fn mesh_height(&self, x: f32, y: f32) -> f32 {
            crate::terrain::ground::mesh_z(x, y)
        }
        fn can_place(&mut self, g: u64, at: [f32; 3], x: i32, y: i32) -> bool {
            let p = self.placement(g);
            crate::units::uu_adapt::ee_units_uu_can_place_at(
                p.free_camera,
                p.player,
                p.class.kind as i32,
                at,
                x,
                y,
                false,
                0,
            )
        }
        fn unblocked(&mut self, g: u64, x: i32, y: i32) -> bool {
            let p = self.placement(g);
            if p.class.handle == 0 {
                return false;
            }
            let tile = self.owner.inspect(|w| {
                rec::MapSource::Active(0)
                    .select(w)
                    .and_then(|m| m.tile(x.into(), y.into()))
                    .map_or(0, |t| t.as_handle())
            });
            crate::units::uu_ffi::ee_units_uu_is_tile_unblocked(p.player, p.class.kind as i32, tile) != 0
        }
        fn edge(&self, x: i32, y: i32) -> bool {
            host_fwd::is_edge_tile(x, y)
        }
        fn volcano_blocked(&self, g: u64, tile: [i32; 2]) -> bool {
            let [x, y] = tile;
            ghosts::inspect(self.owner, GhostKey::Handle(g), |list| list.volcano_immunity()).is_some_and(|search| {
                search.find(ee_base::math::types::Ge2DPoint { x: x as f32, y: y as f32 }).is_some()
            })
        }
        fn space_site_open(&self, g: u64) -> bool {
            let p = self.placement(g);
            let [x, y] = p.tile;
            uu_cloak::space_dock_site_open(&mut uu_cloak::game::Game, x, y, p.player)
        }
        fn space_yaw(&self, g: u64) -> f32 {
            let [x, y] = self.placement(g).tile;
            uu_cloak::space_dock_yaw(&mut uu_cloak::game::Game, x, y)
        }
        fn facing(&self, [x, y]: [i32; 2], airport: bool) -> usize {
            (if airport { ucn_noted::facing_quarter(x, y) } else { ucn_noted::dock_facing(x, y) }) as usize
        }
        fn overlaps(&mut self, g: u64, unit: u64) -> bool {
            self.owner.inspect(|w| {
                let cls = rec::unit_in(w, unit).and_then(|u| w.class(u.unit.mUnitClass?));
                let set = ghost_id(g).and_then(|id| w.ghost(id)).map_or(0, |o| o.fields.mUnitSet);
                cls.is_some_and(|c| crate::app::unit_sets::contains_in(w, set as u32 as usize, c.fields.mUnitType))
            })
        }
        fn units(&self, x: i32, y: i32) -> Vec<u64> {
            self.owner
                .inspect(|w| {
                    rec::MapSource::Active(0).select(w)?.tile(x.into(), y.into()).map(crate::world::Tile::unit_snapshot)
                })
                .unwrap_or_default()
        }
        fn in_view(&self) -> bool {
            self.queries.in_view()
        }
        fn ground(&mut self) -> (bool, [f32; 3]) {
            self.queries.ground()
        }
        fn land_building(&self, class: Class) -> bool {
            crate::units::cls_dispatch::class_is_land_building(class.handle)
        }
        fn farm_slot(&mut self, tile: [i32; 2], direction: i32) -> [i32; 2] {
            crate::units::uu_ffi::slot_tile(tile[0], tile[1], direction)
        }
        fn locate(&mut self, g: u64, position: [f32; 3]) {
            let Some(id) = ghost_id(g) else { return };
            self.owner.write(std::panic::Location::caller(), &mut |world| {
                ghosts::locate(world, id, position);
            });
        }
        fn pick(&self) -> u64 {
            self.queries.pick_unit()
        }
        fn wall(&self, unit: u64) -> Option<Wall> {
            self.owner.inspect(|w| {
                let u = rec::unit_in(w, unit)?;
                let cls = w.class(u.unit.mUnitClass?)?;
                if !cls.fields.mIsWall {
                    return None;
                }
                Some(Wall {
                    tile: [u.rts.mTileX, u.rts.mTileY],
                    marked_direction: u
                        .unit
                        .mComplexUnit
                        .and_then(|id| w.units().get(id))
                        .filter(|cx| cx.complex.mIsTinted)
                        .map(|cx| cx.complex.mGateDirection as i64),
                })
            })
        }
        fn release(&mut self, unit: u64) {
            crate::units::cu_fwd_view::release_unit_ref(unit);
        }
        fn cursor_tile(&self) -> [i32; 2] {
            let mut out = [0; 2];
            self.queries.tile(&mut out);
            out
        }
        fn gate_tiles(&self, [x, y]: [i32; 2], direction: i32) -> Vec<[i32; 2]> {
            let mut points = Vec::new();
            ucn_noted::wall_gate_tiles_into(x, y, direction, &mut points);
            points
        }
        fn turn_gate(&mut self, g: u64, direction: i32, part: i32) {
            self.pose(g, |t| ucn_noted::turn_gate_part(t, direction, part));
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;

    use crate::units::{obj_fields::GhostObj, player_objects::HumanPlayerHandle};

    #[test]
    fn invalid_ghost_has_no_placement() {
        assert!(Placement::read(&World::new(), 0).is_none());
    }

    #[test]
    fn reset_preserves_rotation_and_non_placement_fields() {
        let mut g = GhostObj::default();
        g.transformation.m[0][0] = -1.0;
        g.fields.mUnitSet = 99;
        g.fields.mU332 = 12;
        let mut expected = g;
        expected.fields.mAnimation = 7;
        g.tile(-4, 6);
        g.fields.mFrame = 56;
        g.fields.mAnimation = 4;
        g.position([1., 2., 3.]);
        g.fields.mHeights[143] = 42.0;
        g.fields.mFootprint[11][11] = true;
        g.fields.mCanPlace = true;
        g.fields.mNoMedia = true;
        g.reset();
        assert_eq!(g, expected);
    }

    #[test]
    fn animation_uses_the_owners_upgrade_for_the_unit_type() {
        use crate::world::unit_class_fields::GraphicObjectHandle;
        use crate::world::{Player, UnitClass, UnitClassUpgrade};
        let mut world = World::new();
        let id = crate::ids::ClassId::new(3);
        let mut cls = UnitClass::new();
        cls.fields.mUnitType = 1;
        let class = world.unit_classes_mut().insert(id, cls);
        let mut upgrade = UnitClassUpgrade::new(Some(id));
        upgrade.links.mModel = GraphicObjectHandle::from_raw(47);
        let stats = world.register_upgrade(upgrade);
        let mut owner = Box::new(Player::new());
        owner.rts.mPlayerID = 12;
        owner.objects.upgrades = vec![0, stats];
        let handle = world.register_unplaced_player(owner);
        let id = world.register_ghost(GhostObj::default());
        let ghost = id.to_raw();
        let cid = world.unit_classes().id_of_handle(class);
        world.ghost_mut(id).unwrap().fields.mUnitClass = cid;
        assert!(Placement::read(&world, ghost).unwrap().model.is_none());
        world.ghost_mut(id).unwrap().fields.mPlayer = HumanPlayerHandle::from_raw(handle as usize);
        let p = Placement::read(&world, ghost).unwrap();
        assert_eq!(p.model, Some(47));
        assert_eq!(p.player_id, Some(12));
        assert_eq!(p.upgrade, Some(stats));
        assert_eq!(p.player, handle);
        assert_eq!(p.class.kind, 1);
        world.remove_upgrade(stats).unwrap();
        assert!(Placement::read(&world, ghost).unwrap().model.is_none());
    }

    #[test]
    fn ghost_queries_resolve_in_the_supplied_world_and_reject_stale_handles() {
        let mut world = World::new();
        let mut cls = crate::world::unit_class::UnitClass::new();
        cls.fields.mTileSize = 4;
        cls.fields.mOverlapUnitSet = 17;
        let class = world.unit_classes_mut().insert(crate::ids::ClassId::new(3), cls);
        let id = world.register_ghost(GhostObj::default());
        let g = id.to_raw();
        assert_eq!(Placement::read(&world, g).unwrap().class.handle, 0);
        let cid = world.unit_classes().id_of_handle(class);
        world.ghost_mut(id).unwrap().fields.mUnitClass = cid;
        let p = Placement::read(&world, g).unwrap();
        assert_eq!(p.class.handle, class);
        assert_eq!(p.class.size, 4);
        assert_eq!(p.class.overlap, 17);
        crate::app::ghosts::push_in(&mut world, id);
        let view = GhostKey::Index(0).read(&world).unwrap();
        assert_eq!(Placement::from_view(view).class.handle, class);
        let snapshot = GhostKey::Index(0).read(&world).unwrap().snapshot();
        assert_eq!(snapshot.class.size, 4);
        assert_eq!(snapshot.class.handle, class);
        assert_eq!(GhostKey::Handle(g).read(&world).unwrap().snapshot().class.handle, class);
        assert!(GhostKey::Index(1).read(&world).is_none());
        world.remove_ghost(id).unwrap();
        let next = world.register_ghost(GhostObj::default());
        assert!(GhostKey::Index(0).read(&world).is_none());
        assert!(GhostKey::Handle(g).read(&world).is_none());
        assert_eq!(snapshot.class.size, 4);
        assert!(Placement::read(&world, g).is_none());
        assert_eq!(Placement::read(&world, next.to_raw()).unwrap().tile, [0, 0]);
    }
}
