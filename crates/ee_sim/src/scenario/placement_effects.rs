//! Scenario unit creation and Task Area placement. Each effect run owns its
//! placement point and transforms. Release world and scenario-store borrows
//! before a callback can run another effect.
use crate::scenario::fields::EeScenarioObjectFields;
use ee_base::math::types::{Ge2DPoint, GeTransformation, GeVector};
use ee_base::math::um::um_arctan2;

pub trait PlacementEffects {
    fn create_effect_units(&mut self);
    fn set_area_location(&mut self, point: (f32, f32));
    fn take_off_map(&mut self, unit: u32);
    fn place_in_area(&mut self, unit: u32);
}

#[cfg(test)]
use super::effect_trace::Trace;
#[cfg(test)]
impl<T: crate::scenario::host::Host> PlacementEffects for T {
    fn create_effect_units(&mut self) {
        self.record(Trace::CreateUnits, &[]);
    }
    fn set_area_location(&mut self, (x, y): (f32, f32)) {
        self.record(Trace::AreaLocation, &[i64::from(x.to_bits()), i64::from(y.to_bits())]);
    }
    fn take_off_map(&mut self, unit: u32) {
        self.record(Trace::AreaTakeOffMap, &[i64::from(unit)]);
    }
    fn place_in_area(&mut self, unit: u32) {
        self.record(Trace::AreaPlace, &[i64::from(unit)]);
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct AreaFilter {
    check: u32,
    area: u32,
    near: u32,
}
impl AreaFilter {
    fn replace(self, object: &mut EeScenarioObjectFields) -> Self {
        Self {
            check: std::mem::replace(&mut object.mInAreaCheck, self.check),
            area: std::mem::replace(&mut object.mArea, self.area),
            near: std::mem::replace(&mut object.mNearCheck, self.near),
        }
    }
}

/// Mobile units detach twice. Taking one off the map can change its air
/// traffic controller and selection group, so resolve both again afterwards.
fn depart(land_building: bool, mut detach: impl FnMut(), take_off: impl FnOnce()) {
    if !land_building {
        detach();
        take_off();
    }
    detach();
}

fn heading_to_center(size: f32, Ge2DPoint { x, y }: Ge2DPoint) -> f32 {
    let mut direction = GeVector { x: size * 0.5 - x, y: size * 0.5 - y, z: 0.0 };
    direction.normalize();
    um_arctan2(-direction.x, direction.y)
}

fn set_tile_position(
    transform: &mut GeTransformation,
    point: Ge2DPoint,
    terrain: Option<f32>,
    air: bool,
    cruise: impl FnOnce() -> f32,
) {
    let m = &mut transform.m;
    if point.x == -10000.0 {
        m[0][3] = -10000.0;
        m[1][3] = -10000.0;
        return;
    }
    m[0][3] = point.x + 0.5;
    m[1][3] = point.y + 0.5;
    if let Some(height) = terrain {
        if !air {
            m[2][3] = height;
        } else if m[2][3] < height {
            m[2][3] = cruise();
        }
    }
}

fn placement_action(category: u32, flight_time: i64, home_base: impl FnOnce() -> bool) -> i64 {
    // Airplanes and planet spaceships with fuel or a base circle instead of idling.
    if matches!(category, 3 | 0x22) && (flight_time != 0 || home_base()) {
        1008
    } else {
        5000
    }
}

/// Read the original complex transform, placement class and destination terrain together.
/// Terrain tilt and the subsequent unit callbacks run after this borrow ends.
fn begin_placement(
    world: &crate::World,
    handle: u64,
    s: &mut super::run_state::EeScenarioRunState,
    off_map: bool,
) -> (bool, bool) {
    use crate::unit_ids::EEUnitMovementFlag::kMovementAir;
    let unit = crate::world::UnitView::from_world_handle(world, handle);
    let class = unit.and_then(|u| u.class_in(world)).map(|k| &k.unit_class().fields);
    let complex = unit.and_then(|u| u.complex_unit_in(world));
    if let Some(cx) = complex {
        s.mTransformation.m = cx.transform_in(world);
    }
    if off_map {
        let p = complex.map(|c| c.complex_fields().mU0DC).unwrap_or_default();
        s.mTransformation.m[0][3] = p.x;
        s.mTransformation.m[1][3] = p.y;
    } else {
        let point = s.mPlace;
        let terrain = if point.x == -10000.0 {
            None
        } else {
            world
                .map()
                .and_then(|map| map.tile(i64::from(point.x as i32), i64::from(point.y as i32)))
                .map(crate::world::Tile::height)
        };
        let air = class.is_some_and(|k| k.mDomains & kMovementAir as u8 != 0);
        set_tile_position(&mut s.mTransformation, point, terrain, air, || class.map_or(0., |k| k.mCruiseAltitude));
    }
    class.map_or((false, false), |k| (k.mPitchesWithTerrain, k.mRollsWithTerrain))
}

#[cfg(not(test))]
pub(super) use live::create_unit;

#[cfg(not(test))]
mod live {
    use super::*;
    use crate::ids::ScenarioElementId;
    use crate::scenario::{
        entry::{self, ScenarioGame},
        host::EeScenarioHost,
        lists::ScenarioElementKind,
        run_state::{EeScenarioRun, EeScenarioRunState},
        store, world_views as views,
    };
    use crate::unit_ids::EEUnitMovementFlag::kMovementAir;
    use crate::units::{self, rec};
    use ee_base::math::transform::RotationOrder;
    use ee_base::math::types::Ge3DPoint;

    impl<G: ScenarioGame> PlacementEffects for EeScenarioHost<'_, G> {
        fn create_effect_units(&mut self) {
            entry::ee_scenario_en_effect_create_units::<G>(self.scene, self.ctx.host().effect);
        }
        fn set_area_location(&mut self, (x, y): (f32, f32)) {
            self.ctx.run_state_mut().expect("effect run").mPlace = Ge2DPoint { x, y };
        }
        fn take_off_map(&mut self, id: u32) {
            let s = self.ctx.run_state_mut().expect("effect run");
            let scene = self.scene;
            let building = scene.owner().update(|world| {
                let handle = units::uu_cases::world_unit_in(world, id);
                let Some((_, cid)) =
                    views::unit_id_in(world, handle).and_then(|uid| views::complex_of_id_in(world, uid))
                else {
                    return false;
                };
                let building = world
                    .units()
                    .get(cid)
                    .and_then(|u| world.class(u.unit.mUnitClass?))
                    .is_some_and(|k| k.fields.mIsLandBuildingClass);
                if let Some(unit) = world.units_mut().get_mut(cid) {
                    s.mTransformation = unit.physical_model.location;
                    let m = &s.mTransformation.m;
                    if building {
                        unit.complex.mLastMapPosition = Ge3DPoint { x: m[0][3], y: m[1][3], z: m[2][3] };
                    }
                    let pos = &mut unit.complex.mU0DC;
                    if pos.x != m[0][3] || pos.y != m[1][3] {
                        pos.x = m[0][3];
                        pos.y = m[1][3];
                    }
                }
                building
            });
            depart(
                building,
                || leave_airport(scene, id),
                || {
                    units::cu_misc::take_off_map(&mut units::cu_body::game::Game::default(), scene.complex_unit(id));
                    scene.owner().update(|world| {
                        let Some((complex, cid)) = views::ScenarioUnit::PlayerBucket(id).complex_in(world) else {
                            return;
                        };
                        let player = world.units().get(cid).and_then(|u| u.rts.mPlayer);
                        if let Some(info) = player
                            .and_then(|p| world.player_mut(p))
                            .and_then(|p| p.lists.as_deref_mut())
                            .and_then(|l| l.off_map_find(complex))
                        {
                            info.mReason = 2;
                        }
                    });
                },
            );
        }
        fn place_in_area(&mut self, id: u32) {
            let run = self.ctx.run_mut().expect("effect run");
            let scene = self.scene;
            let Some((object, area, saved)) = scene.owner().update(|world| {
                let store = world.scenario_mut();
                let effect = store.element(ScenarioElementId::from_raw(run.ctx.effect as u64)?)?.as_effect()?.mFields;
                let lists = store::ScenarioLists::new(store, scene.manager());
                let object = *lists.list(ScenarioElementKind::Objects).get(effect.mObject as usize)?;
                let filter = AreaFilter { check: 1, area: effect.mTaskArea, near: 0 };
                let saved = filter.replace(&mut store.element_mut(object)?.as_object_mut()?.mFields);
                Some((object, effect.mTaskArea, saved))
            }) else {
                return;
            };
            // Finding a location can re-enter scenario code and change the area.
            let off_map = || {
                scene.owner().inspect(|world| {
                    store::ScenarioLists::new(world.scenario(), scene.manager())
                        .area(area as usize)
                        .is_some_and(|area| area.mFields.is_off_map())
                })
            };
            let s = &mut run.state;
            if off_map() || {
                let kind = scene
                    .saved_unit(id as i32, |world, handle| {
                        let unit = world.units().get_by_handle(handle)?;
                        Some(world.class(unit.unit.mUnitClass?)?.fields.mUnitType)
                    })
                    .unwrap_or_default();
                entry::ee_scenario_en_find_placement::<G>(
                    self.scene,
                    core::ptr::with_exposed_provenance_mut(object.to_raw() as usize),
                    kind,
                    &mut s.mPlace.x,
                    &mut s.mPlace.y,
                    true,
                )
            } {
                place(scene, id, s, off_map());
            }
            scene.owner().update(|world| {
                if let Some(o) = world.scenario_mut().element_mut(object).and_then(|e| e.as_object_mut()) {
                    saved.replace(&mut o.mFields);
                }
            });
        }
    }

    fn airport(scene: views::ScenarioContext<'_>, id: u32, add: bool) {
        let controller = scene.saved_unit(id as i32, |w, handle| {
            let uid = views::unit_id_in(w, handle)?;
            let kind = w.class(w.units().get(uid)?.unit.mUnitClass?)?.fields.mAirTrafficType as usize;
            let (complex, cid) = views::complex_of_id_in(w, uid)?;
            let cu = w.units().get(cid)?;
            if !w.class(cu.unit.mUnitClass?)?.fields.is_air_base() {
                return None;
            }
            let atc = w.player(cu.rts.mPlayer?)?.objects.mAirTraffic.get(kind.checked_sub(1)?)?.as_ref()?;
            Some((complex, *atc))
        });
        if let Some((complex, atc)) = controller {
            let airport = core::ptr::with_exposed_provenance_mut(complex as usize);
            if add {
                units::atc::host_add_airport(atc, airport);
            } else {
                units::atc::ee_units_atc_remove_airport(atc, airport);
            }
        }
    }

    fn leave_airport(scene: views::ScenarioContext<'_>, id: u32) {
        airport(scene, id, false);
        if let Some(owner) = units::player_units::UnitQuery::ComplexById(id).selected_panel_owner() {
            if let Some(ui) = owner.ui.current() {
                ui.icon_bar_once();
            }
        }
    }

    fn place(scene: views::ScenarioContext<'_>, id: u32, s: &mut EeScenarioRunState, off_map: bool) {
        use crate::terrain::ground::{terrain_tilt, SlopeAxis};
        let (handle, (pitch, roll)) =
            scene.saved_unit(id as i32, |world, handle| (handle, begin_placement(world, handle, s, off_map)));
        if s.mTransformation.m[0][3] == -10000.0 {
            return;
        }
        s.reset_ground();
        if pitch {
            s.mPitch = terrain_tilt(rec::MapSource::Active(0), &s.mGround, SlopeAxis::Pitch);
        }
        if roll {
            s.mRoll = terrain_tilt(rec::MapSource::Active(0), &s.mGround, SlopeAxis::Roll);
        }
        let (cx, unit_id, container) = scene
            .complex(handle, |world, cx, u| {
                let t = &u.physical_model.location;
                let yaw = um_arctan2(t.m[1][0], t.m[0][0]);
                s.mTransformation.set_orientation(RotationOrder::Ypr, yaw, s.mPitch, s.mRoll);
                (cx, u.rts.mUnitID, u.complex.mContainer.map(|owner| world.units().handle_of(owner).unwrap_or(0)))
            })
            .unwrap_or((0, 0, Some(0)));
        if let Some(container) = container {
            units::cu_body::game::unload_cargo_by_id_matrix(container, i64::from(unit_id), &s.mTransformation.m);
        } else {
            units::u12a_small::game::ee_units_cu_set_transformation(cx, &s.mTransformation.m, true);
        }
        let (handle, size) = scene.saved_unit(id as i32, |world, handle| {
            let size = crate::world::UnitView::from_world_handle(world, handle)
                .and_then(|u| u.class_in(world))
                .map_or(0, |k| k.tile_size() as i32);
            (handle, size)
        });
        if size > 1 {
            let offset = size as f32 * 0.5;
            s.mTransformation.m[0][3] += offset;
            s.mTransformation.m[1][3] += offset;
            scene.edit_complex(handle, |u| u.physical_model.location = s.mTransformation);
        }
        airport(scene, id, true);
        let (cx, action) = scene
            .saved_unit(id as i32, |world, handle| {
                let unit = crate::world::UnitView::from_world_handle(world, handle)?;
                let complex = unit.complex_unit_in(world)?;
                let action = unit.class_in(world).map_or(5000, |k| {
                    placement_action(k.category() as u32, complex.complex_fields().mFlightTime as i64, || {
                        world.units().handle_of_opt(complex.home_base_id()) != 0
                    })
                });
                Some((complex.handle(), action))
            })
            .unwrap_or((0, 5000));
        units::cu_body::start_action(&mut units::cu_body::game::Game::default(), cx, action);
        let (cx, class) = scene
            .saved_unit(id as i32, |world, handle| {
                let complex = crate::world::UnitView::from_world_handle(world, handle)?.complex_unit_in(world)?;
                Some((complex.handle(), complex.class_in(world).map_or(0, |k| k.handle())))
            })
            .unwrap_or_default();
        units::uck_kinds::game::action_for_owner(scene.owner(), class, cx);
    }

    fn is_wall(scene: views::ScenarioContext<'_>, player: i32, class: u64) -> bool {
        use crate::units::player::PlayerQuery;
        scene.owner().inspect(|world| {
            let tech = world.unit_classes().by_handle(class).map_or(0, |k| k.fields.mTechnology);
            let owner = scene.player(player as usize).unwrap_or_default();
            crate::tech::nodes::PlayerTechnology(tech)
                .read(world, owner)
                .and_then(|n| world.tech().node_data(n))
                .is_some_and(|d| d.fields.mKind == 6)
        })
    }

    fn finish_building<G: ScenarioGame>(unit: u64) {
        units::cu_body::game::set_built_with_input(unit, true, false, true, |unit_id| {
            G::unit_action(units::uu_body::UnitAction::Replant { unit_id });
        });
    }

    fn create_wall<G: ScenarioGame>(
        scene: views::ScenarioContext<'_>,
        run: &mut EeScenarioRun,
        class: u64,
        player: i32,
    ) -> u64 {
        let point = &mut run.state.mCreateLocation;
        point.x += 0.5;
        point.y += 0.5;
        units::uu_ffi::plan_wall(
            point.x,
            point.y,
            point.x,
            point.y,
            class,
            scene.player(player as usize).unwrap_or_default(),
            units::uu_world::WallPlacement::Complete(&mut finish_building::<G>),
            true,
            &mut run.wall_pieces,
        );
        let wall = run.wall_pieces[0];
        run.wall_pieces.clear();
        wall
    }

    fn initialize_aircraft(scene: views::ScenarioContext<'_>, unit: u64, s: &mut EeScenarioRunState) {
        let (size, transform, handle) = scene.owner().update(|w| {
            let size = crate::world::WorldView::from_world(w).and_then(|v| v.map()).map_or(0., |map| map.size() as f32);
            let Some(uid) = views::unit_id_in(w, unit) else {
                return (size, None, 0);
            };
            let Some((handle, cid)) = views::complex_of_id_in(w, uid) else {
                return (size, None, 0);
            };
            let Some(u) = w.units().get(uid) else {
                return (size, None, 0);
            };
            let fuel = u.unit.mStats.and_then(|h| w.upgrade(h.raw() as u64)).map(|stats| stats.fields.mFlightTime);
            let ammo = u.unit.mUnitClass.and_then(|id| w.class(id)).map(|k| k.fields.mAmmunition as u32);
            if let Some(complex) = w.units_mut().get_mut(cid) {
                if let Some(value) = fuel {
                    complex.complex.mFlightTime = value;
                }
                if let Some(value) = ammo {
                    complex.complex.mAmmunition = value;
                }
            }
            (size, views::unit_transform(w, unit), handle)
        });
        let heading = heading_to_center(size, s.mCreateLocation);
        if let Some(t) = transform {
            s.mCreateTransform = t;
        }
        s.mCreateTransform.set_orientation(RotationOrder::Ypr, heading, 0., 0.);
        units::u12a_small::game::ee_units_cu_set_transformation(handle, &s.mCreateTransform.m, true);
    }

    fn set_initial_power(scene: views::ScenarioContext<'_>, unit: u64) {
        scene.owner().update(|w| {
            let Some(uid) = views::unit_id_in(w, unit) else {
                return;
            };
            let Some((_, cid)) = views::complex_of_id_in(w, uid) else {
                return;
            };
            if !w.units().get(uid).is_some_and(|unit| unit.rts.mTileNode.is_some()) {
                return;
            }
            let power = |id| {
                w.units().get(id)?.unit.mStats.and_then(|h| w.upgrade(h.raw() as u64)).map(|stats| stats.fields.mPower)
            };
            if power(cid).is_some_and(|v| v > 0) {
                if let Some(value) = power(uid) {
                    if let Some(u) = w.units_mut().get_mut(cid) {
                        u.complex.mPower = value;
                    }
                }
            }
        });
    }

    pub(in crate::scenario) fn create_unit<G: ScenarioGame>(
        host: &mut EeScenarioHost<'_, G>,
        player: i32,
        unit_type: i32,
        copy_from: Option<u32>,
    ) {
        use crate::world::unit_arrays::VecMember;
        let run = host.ctx.run_mut().expect("effect run");
        let object = ScenarioElementId::from_raw(run.ctx.object as u64);
        let class = host.scene.owner().inspect(|world| match copy_from {
            Some(index) => {
                let id = object
                    .and_then(|oid| {
                        world.scenario().element(oid)?.as_object().map(|o| o.mUnits.as_slice()[index as usize])
                    })
                    .unwrap_or_default();
                let handle = crate::units::uu_cases::world_unit_in(world, id);
                crate::world::UnitView::from_world_handle(world, handle)
                    .and_then(|u| u.class_in(world))
                    .map_or(0, |k| k.handle())
            }
            None => {
                usize::try_from(unit_type).ok().and_then(|index| world.unit_classes().handle_at(index)).unwrap_or(0)
            }
        });
        let point = &mut run.state.mCreateLocation;
        if !entry::ee_scenario_en_find_placement::<G>(
            host.scene,
            run.ctx.object,
            unit_type as u32,
            &mut point.x,
            &mut point.y,
            true,
        ) {
            return;
        }
        let unit = if is_wall(host.scene, player, class) {
            create_wall::<G>(host.scene, run, class, player)
        } else {
            units::uck_dispatch::game::create_unit(class, 0, [point.x as i32, point.y as i32], player, false) as u64
        };
        let scene = host.scene;
        let initial = scene.owner().inspect(|world| {
            let uid = views::unit_id_in(world, unit)?;
            world.units().get(uid)?.rts.mTileNode?;
            Some(views::complex_of_id_in(world, uid).map_or(0, |(handle, _)| handle))
        });
        if let Some(complex) = initial {
            finish_building::<G>(complex);
        }
        let air = scene.owner().inspect(|world| {
            let class =
                world.units().get_by_handle(unit).and_then(|u| u.unit.mUnitClass).and_then(|id| world.class(id));
            class.is_some_and(|k| k.fields.mDomains & kMovementAir as u8 != 0)
        });
        if air {
            initialize_aircraft(scene, unit, &mut run.state);
        }
        set_initial_power(scene, unit);
        units::player_units::add_pending_units(host.scene.player(player as usize).unwrap_or_default(), false, true);
        units::placement::flush_in(scene.owner());
        units::cu_more::game::place_unit_on_ground(unit);
        if let Some(o) = scene
            .owner()
            .inspect(|world| Some(world.scenario().element(object?)?.as_object()?.mFields))
            .filter(|o| o.mHasAttributeCheck != 0)
        {
            entry::ee_scenario_en_change_unit::<G>(
                host.scene,
                unit,
                crate::scenario::effect_types::AttributeChange {
                    attribute: o.mAttribute,
                    percent: o.mIsAttributePercent,
                    amount: o.mAttributeMin as i32,
                    mode: crate::scenario::ids::EE_SCENARIO_SM_ATTRIBUTE_MODE_EXACTLY,
                },
                o.mAttributeMax,
                o.mHasAttributeCheck == 2,
            );
        }
        // Attribute changes can remove a unit. Resolve its id, owner and
        // creation sound together only after those callbacks have finished.
        let (id, sound, owner) = host.scene.owner().inspect(|world| {
            let Some(u) = world.units().get_by_handle(unit) else { return (0, 0, None) };
            let sound =
                u.unit.mStats.and_then(|h| world.upgrade(h.raw_u64())).map_or(0, |up| up.links.mCreationSound.raw());
            let owner = u.rts.mPlayer.and_then(|id| world.player(id)).map(|p| p.rts.mPlayerID);
            (u.rts.mUnitID, sound, owner)
        });
        if copy_from.is_none() {
            run.state.lists().created.push(id);
        }
        if sound != 0
            && owner.is_some_and(|owner| {
                owner == crate::scenario::player_effects::PlayerEffects::current_player(host) as u32
            })
        {
            G::play_creation_sound(sound as u64);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn taking_an_airport_off_map_rechecks_its_controller_and_selection() {
        let removed = std::cell::Cell::new(false);
        let mut checks = Vec::new();
        depart(false, || checks.push(removed.get()), || removed.set(true));
        assert_eq!(checks, [false, true]);
        checks.clear();
        depart(true, || checks.push(removed.get()), || panic!("land buildings keep their map position"));
        assert_eq!(checks, [true]);
    }

    #[test]
    fn area_placement_restores_filters_and_preserves_other_edits() {
        let mut o = EeScenarioObjectFields { mInAreaCheck: 5, mArea: u32::MAX, mNearCheck: 7, ..Default::default() };
        let saved = AreaFilter { check: 1, area: 6, near: 0 }.replace(&mut o);
        assert_eq!((o.mInAreaCheck, o.mArea, o.mNearCheck), (1, 6, 0));
        o.mMinCount = 42;
        saved.replace(&mut o);
        assert_eq!((o.mInAreaCheck, o.mArea, o.mNearCheck), (5, u32::MAX, 7));
        assert_eq!(o.mMinCount, 42);
    }

    #[test]
    fn a_created_aircraft_faces_the_map_centre() {
        let heading = heading_to_center(100., Ge2DPoint { x: 50., y: 10. });
        assert_eq!(heading.to_bits(), um_arctan2(-0., 1.).to_bits());
    }

    #[test]
    fn placement_borrows_the_class_transform_and_map_without_reentering_the_world() {
        use crate::unit_ids::EEUnitMovementFlag::kMovementAir;
        let f = crate::world::view_tests::fixture();
        super::super::world_views::write_world(|world| {
            let class = world.unit_classes_mut().get_mut(crate::ids::ClassId::new(0)).unwrap();
            class.fields.mDomains = kMovementAir as u8;
            class.fields.mCruiseAltitude = 9.5;
            class.fields.mPitchesWithTerrain = true;
            class.fields.mRollsWithTerrain = false;
            let unit = world.units_mut().get_mut(f.soldier_id).unwrap();
            unit.physical_model.location.m[2][3] = 0.25;
            unit.complex.mU0DC.x = 5.0;
            unit.complex.mU0DC.y = 4.0;

            let handle = f.soldier_addr as u64;
            let mut state = crate::scenario::run_state::EeScenarioRunState::default();
            state.mPlace.x = 1.;
            state.mPlace.y = 1.;
            let position = |s: &crate::scenario::run_state::EeScenarioRunState| {
                let m = &s.mTransformation.m;
                [m[0][3], m[1][3], m[2][3]]
            };
            assert_eq!(begin_placement(world, handle, &mut state, false), (true, false));
            assert_eq!(position(&state), [1.5, 1.5, 9.5]);
            state.mPlace.y = 0.;
            begin_placement(world, handle, &mut state, false);
            assert_eq!(position(&state), [1.5, 0.5, 0.25]);
            begin_placement(world, handle, &mut state, true);
            assert_eq!(position(&state), [5., 4., 0.25]);
        });
    }

    #[test]
    fn aircraft_placement_centres_the_tile_and_uses_cruise_only_below_ground() {
        let mut t = GeTransformation::IDENTITY;
        t.m[2][3] = -1.;
        let p = Ge2DPoint { x: 6., y: 2. };
        set_tile_position(&mut t, p, Some(0.25), true, || 3.125);
        assert_eq!([t.m[0][3], t.m[1][3], t.m[2][3]], [6.5, 2.5, 3.125]);
        set_tile_position(&mut t, p, Some(3.125), true, || panic!("already high enough"));
        assert_eq!(t.m[2][3], 3.125);
        set_tile_position(&mut t, p, Some(-2.5), false, || panic!("land"));
        assert_eq!(t.m[2][3], -2.5);
        set_tile_position(&mut t, Ge2DPoint { x: -10000., y: 1. }, None, false, || panic!("unset"));
        assert_eq!([t.m[0][3], t.m[1][3], t.m[2][3]], [-10000., -10000., -2.5]);
    }

    #[test]
    fn only_planes_and_planet_spaceships_with_fuel_or_a_base_circle() {
        for category in [3, 0x22] {
            assert_eq!(placement_action(category, 0, || false), 5000);
            assert_eq!(placement_action(category, 1, || panic!("airborne with fuel")), 1008);
            assert_eq!(placement_action(category, 0, || true), 1008);
        }
        assert_eq!(placement_action(0, 1, || panic!("land unit")), 5000);
    }
}
