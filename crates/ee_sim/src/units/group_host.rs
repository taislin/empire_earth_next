//! Group operations on live game records. World borrows end before a game callback
//! can inspect the same player or unit again.
#![allow(clippy::unnecessary_cast)] // `c_long` is 32 bits on Windows and 64 elsewhere

/// The game's world for the groups.
#[derive(Clone, Copy, Debug, Default)]
pub struct GameGroups;

/// Groups and player operations bound to an explicit simulation [`GameWorld`](crate::world::game_hooks::GameWorld).
#[derive(Clone, Copy)]
pub struct OwnedGroups<'a>(&'a dyn crate::world::game_hooks::GameWorld);

impl GameGroups {
    pub fn for_owner(owner: &dyn crate::world::game_hooks::GameWorld) -> OwnedGroups<'_> {
        OwnedGroups(owner)
    }
}

pub(crate) trait GroupWorld {
    fn world_owner(&self) -> &dyn crate::world::game_hooks::GameWorld;
}

impl GroupWorld for GameGroups {
    fn world_owner(&self) -> &dyn crate::world::game_hooks::GameWorld {
        &crate::astar::world_view::RegisteredWorld
    }
}

impl GroupWorld for OwnedGroups<'_> {
    fn world_owner(&self) -> &dyn crate::world::game_hooks::GameWorld {
        self.0
    }
}

mod live {
    use super::{GameGroups, GroupWorld, OwnedGroups};
    #[cfg(not(test))]
    use std::ffi::c_void;

    #[cfg(not(test))]
    use crate::astar::pm::{FileIn, FileOut, Item, RequestRecord};
    use crate::astar::request;
    use crate::units::group_obj::{self as go, EeUnitsPlayerGroups, GroupHost, GroupUnit, G};
    #[cfg(not(test))]
    use crate::units::group_obj::{EeUnitsGroup, PathWaits, SavedPaths};
    use crate::units::player::PlayerMutation;
    #[cfg(not(test))]
    use crate::units::save_prim::{Primitive, SaveIo};
    use crate::world::{UnitView, WorldView};

    /// A unit's fields the bodies read, over the views (zeros for 0).
    fn unit_of(world: &crate::World, v: &UnitView) -> GroupUnit {
        let (x, y) = v.tile_xy();
        let mut u = GroupUnit {
            id: v.id(),
            hit_points: v.hit_points(),
            valid: v.valid(),
            has_tile: v.tile_in(world).is_some(),
            has_tile_node: v.has_tile_node(),
            resource_amount: if v.is_unit() { v.resource_amount() } else { 0 },
            tile_x: x,
            tile_y: y,
            player: v.player_in(world).map_or(0, |p| p.handle()),
            complex: if v.is_unit() { v.complex_unit_handle_in(world) } else { 0 },
            ..GroupUnit::default()
        };
        if v.is_complex() {
            let c = v.complex_fields();
            u.location = v.location();
            u.disabled = c.mIsDisabled;
            u.built = v.is_built();
            u.container = world.units().handle_of_opt(v.container_id());
            u.active_group = v.active_group_handle();
        }
        if let Some(c) = v.class_in(world) {
            let f = &c.unit_class().fields;
            u.class = c.handle();
            u.unit_type = c.unit_type() as u32 as i32 as i64;
            u.kind_flags = f.mKindFlags as i64;
            u.category = c.category() as u32 as i32 as i64;
            u.land_building = c.land_building();
            u.domains = f.mDomains;
            u.melee = f.mIsMelee;
        }
        if let Some(s) = v.stats() {
            let f = &s.upgrade().fields;
            u.stats = s.handle();
            u.max_hit_points = s.max_hit_points();
            u.range = s.range();
            u.scale = s.scale();
            u.attack = f.mAttack;
            u.max_velocity = f.mMaxVelocity;
            let t = f.mAreaEffectTemplates;
            u.ae_templates = [t[0] as i64, t[1] as i64, t[2] as i64, t[3] as i64];
            u.ae_scale = f.mAreaEffectScale;
        }
        u
    }

    /// Runs `f` on a live player's group lists in `owner`.
    fn with_lists_in<R>(
        owner: &dyn crate::world::game_hooks::GameWorld,
        player: u64,
        f: impl FnOnce(&mut EeUnitsPlayerGroups) -> R,
    ) -> R {
        owner
            .update(|world| {
                crate::units::player::with_player_mut_in(world, player, |pl| pl.group_lists.as_mut().map(f)).flatten()
            })
            .expect("live player for group lists")
    }

    /// Runs `f` on a live player's group lists.
    #[cfg(not(test))]
    pub(crate) fn with_lists<R>(player: u64, f: impl FnOnce(&mut EeUnitsPlayerGroups) -> R) -> R {
        with_lists_in(&crate::astar::world_view::RegisteredWorld, player, f)
    }

    /// Runs `f` on a live path request.
    fn with_request<R>(path: u64, f: impl FnOnce(&request::PathRequest) -> R) -> R {
        request::with_request(path, |q| f(q)).expect("live path request")
    }

    impl go::GroupRecords for crate::World {
        fn fill_members(&self, player: u64, ids: &[u32], slot: i64) -> crate::units::ffi::SelectedMembers {
            crate::units::ffi::Selection::Fill { player: Some(player), slot }.read(self, ids)
        }
        type Layout<'a> = crate::formations::units::PathFormation<'a>;
        fn path_layout<'a>(&self, formation: u64, units: &'a [u64]) -> Self::Layout<'a> {
            crate::formations::units::PathFormation::new(self, formation, units)
        }

        fn member_by_id(&self, id: u32) -> u64 {
            crate::units::uu_cases::world_unit_in(self, id)
        }

        fn player_unit(&self, player: u64, id: u32) -> u64 {
            crate::units::player_units::player_unit_in(self, player, id).map_or(0, |unit| unit.as_handle())
        }

        fn is_complex(&self, unit: u64) -> bool {
            self.units()
                .get_by_handle(unit)
                .is_some_and(|u| u.rts.mObjectKind.mValue == crate::units::kinds::EE_OBJECT_COMPLEX_UNIT)
        }

        fn path_member(&self, id: u32) -> Option<u64> {
            let handle = self.member_by_id(id);
            let unit = UnitView::from_world_handle(self, handle)?;
            (unit.is_complex()
                && unit.hit_points() > 0
                && !unit.complex_fields().mIsDisabled
                && unit.tile_in(self).is_some())
            .then_some(handle)
        }

        fn keeps(&self, test: u32, unit: u64) -> bool {
            use crate::units::group::{keeps_citizen, keeps_ground_attacker, keeps_non_citizen};
            let id = UnitView::from_world_handle(self, unit).map_or(0, |u| u.id());
            let record = self.unit_record(id);
            match test {
                0 => keeps_non_citizen(record.as_ref()),
                1 => keeps_ground_attacker(record.as_ref()),
                _ => keeps_citizen(record.as_ref()),
            }
        }
        fn snapshot(&self, unit: u64) -> GroupUnit {
            UnitView::from_world_handle(self, unit).map_or_else(GroupUnit::default, |view| unit_of(self, &view))
        }

        fn next_validation(
            &self,
            _: &crate::world::group::Groups,
            pending: &[u64],
            start: usize,
        ) -> Option<(usize, go::Validation)> {
            go::next_validation_in(self, pending, start)
        }

        fn player_group_slots(&self, player: u64) -> go::PlayerGroupSlots {
            self.player_by_handle(player)
                .map(|pl| go::PlayerGroupSlots {
                    active: pl.objects.mActiveGroup.raw() as u64,
                    selected: pl.objects.mSelectedGroup.raw() as u64,
                    hot_keys: pl.objects.mGroups.map(|g| g.raw() as u64),
                })
                .unwrap_or_default()
        }
        fn world_players(&self) -> Vec<u64> {
            let Some(view) = WorldView::from_world(self) else { return Vec::new() };
            let header = view.rts().get();
            // During reload the published slots can differ from the installed
            // arena. Keep empty slots, which also have two saved list lengths.
            (0..header.mNumPlayers as usize).map(|i| header.mPlayers.get(i).map_or(0, |&p| p as usize as u64)).collect()
        }
        fn player_groups(&self, player: u64, list: go::GroupList) -> &[u64] {
            self.player_by_handle(player)
                .and_then(|p| p.group_lists.as_ref())
                .expect("live player for group lists")
                .get(list)
        }
        fn current_selection(&self) -> Option<(u64, u64)> {
            let p = WorldView::from_world(self)?.current_player()?;
            Some((p.handle(), p.selected_group_handle()))
        }
    }

    macro_rules! impl_group_hosts {
    ($($ty:tt)+) => {
        impl GroupHost for $($ty)+ {
            type Records = crate::World;
            fn inspect<R>(&self, read: impl FnOnce(&crate::World, &Self::Records) -> R) -> R {
                self.world_owner().inspect(|world| read(world, world))
            }
            fn try_update_world(&self, f: &mut dyn FnMut(&mut crate::World)) -> bool {
                self.world_owner().update(f);
                true
            }
            fn append_member(&mut self, group: u64, unit: u64, sort: bool, update_speeds: bool) -> go::AddedMember {
                let speeds = update_speeds.then(|| GroupSpeeds::new(group));
                    self.world_owner().update(|world| {
                        let mut step = crate::units::step::UnitStep::for_tick(world, unit);
                        let member = go::GroupRecords::snapshot(step.world, unit);
                    let added = step.append_member(group, &member, sort);
                    if let Some(speeds) = speeds {
                        speeds.apply_in(step.world);
                    }
                    added
                })
            }
            fn reference_unit(&mut self, unit: u64) {
                #[cfg(not(test))]
                crate::units::cu_fwd_view::add_unit_ref_in(self.world_owner(), unit);
                #[cfg(test)]
                self.world_owner().update(|w| crate::units::step::UnitStep::for_tick(w, unit).retain());
            }
            fn dereference_unit(&mut self, unit: u64) {
                #[cfg(not(test))]
                crate::units::cu_fwd_view::release_unit_ref_in(self.world_owner(), unit);
                #[cfg(test)]
                self.world_owner().update(|w| {
                    let _ = crate::units::step::UnitStep::for_tick(w, unit).release(|_, _| ());
                });
            }
            fn change_membership(&mut self, unit: u64, change: go::Membership) -> Option<u64> {
                let speeds = match change {
                    go::Membership::Remove(group) => Some(GroupSpeeds::new(group)),
                    _ => None,
                };
                self.world_owner().update(|world| {
                    let mut step = crate::units::step::UnitStep::for_tick(world, unit);
                    let id = step.change_membership(change);
                    let speeds = speeds?;
                    let group = speeds.group;
                    speeds.apply_in(step.world);
                    go::remove_path_member(step.world, group as G, id)
                })
            }
            fn terrain_flags(&mut self, unit: u64) -> [u8; 17] {
                #[cfg(not(test))]
                {
                    // the unit's class's GetTerrainFlags (gather_spot.rs)
                    let class = self.world_owner().inspect(|w| {
                        crate::world::UnitView::from_world_handle(w, unit)
                            .and_then(|u| u.class_in(w))
                            .map_or(0, |c| c.handle())
                    });
                    crate::units::gather_spot::class_terrain_flags(class, unit).map(u8::from)
                }
                #[cfg(test)]
                {
                    let _ = unit;
                    [1; 17]
                }
            }
            fn continent_of(&mut self, unit: u64) -> u16 {
                self.world_owner()
                    .inspect(|w| crate::astar::world_view::RegisteredManager::in_world(w).record())
                    .map_or(0, |manager| manager.unit_continent_id(unit))
            }
            fn continent_at(&mut self, x: i64, y: i64) -> u16 {
                // `gContinentManager.GetContinent(EETileCoordinate(x, y), kAIPathNonSpace)` (cm_queries.rs)
                self.world_owner().inspect(|w| {
                    crate::astar::world_view::RegisteredManager::in_world(w)
                        .record()
                        .map_or(0, |r| {
                            r.region_id_in(
                                w,
                                crate::astar::continent_grid::EePoint { x: x as i32, y: y as i32 },
                                4,
                            )
                        })
                })
            }
            fn subsector_at(&mut self, x: i64, y: i64) -> (i64, i64) {
                // `gContinentManager.GetPathSubSectorAt(x, y)->GetLocation()` (cm_inline.rs)
                self.world_owner().inspect(|w| {
                    let pt = crate::astar::continent_grid::EePoint { x: x as i32, y: y as i32 };
                    let sub = crate::astar::world_view::RegisteredManager::in_world(w)
                        .record()
                        .map_or(0, |r| r.sub_sector_of_id(r.sub_sector_id_at_in(w, pt)));
                    w.areas().sub(sub).map_or((0, 0), |s| (s.location.x as i64, s.location.y as i64))
                })
            }
            fn path_area_at(&mut self, x: i64, y: i64) -> u16 {
                path_area_id_at_in(self.world_owner(), x as i32, y as i32)
            }
            fn slot_area_at(&mut self, x: i64, y: i64) -> Option<u16> {
                // `(unsigned long)` of the tile's `long` coordinates against the map's size
                let (ux, uy) = (x as i32 as u32, y as i32 as u32);
                let (w, h) = map_dimensions_in(self.world_owner());
                if (ux as u64) < (w as u32 as u64) && (uy as u64) < (h as u32 as u64) {
                    Some(self.path_area_at(x, y))
                } else {
                    None
                }
            }
            fn path_request(&mut self, player_id: u32, from: (i64, i64), to: (i64, i64), flags: &[u8; 17]) -> u64 {
                // `RequestPath(player, from, to, flags, 1, -1, NULL, 0)` (the flags' player 0)
                let f = request::EePathAsgFlags { player: 0, flags: flags.map(|b| b != 0) };
                request::request_path(player_id as i32 as i64, from, to, &f, 1, -1, 0, false)
            }
            fn path_cancel(&mut self, path: u64) {
                request::cancel(path);
            }
            fn path_reference(&mut self, path: u64) {
                // SAFETY: the group's live request
                request::reference(path);
            }
            fn path_dereference(&mut self, path: u64) {
                // SAFETY: the group's reference
                request::dereference(path);
            }
            fn path_done(&mut self, path: u64) -> bool {
                with_request(path, |r| r.r.done)
            }
            fn path_id(&mut self, path: u64) -> i64 {
                with_request(path, |r| i64::from(r.r.id))
            }
            fn path_tiles(&mut self, path: u64) -> Vec<(i64, i64)> {
                with_request(path, |r| r.path.iter().map(|t| (i64::from(t[0]), i64::from(t[1]))).collect())
            }
            fn set_group_path(&mut self, unit: u64, points: &[[f32; 3]]) {
                // `unit->SetGroupPathGoals(points)` (waypoints.rs)
                #[cfg(not(test))]
                crate::units::waypoints::ee_units_waypoints_group_path_goals(unit, points);
                #[cfg(test)]
                let _ = (unit, points);
            }
            fn clear_build_targets(&mut self, unit: u64) {
                #[cfg(not(test))]
                crate::units::cu_world::clear_build_targets(&mut crate::units::cu_body::game::Game::default(), unit);
                #[cfg(test)]
                let _ = unit;
            }
            fn post_selection(&mut self, owner: &crate::world::game_hooks::SharedWorld) {
                if let Some(ui) = owner.ui.current() {
                    ui.icon_bar_once();
                }
            }
            fn post_saved_group(&mut self, owner: &crate::world::game_hooks::SharedWorld, index: i32) {
                // (the C++ tests `gUserInterface != NULL` first)
                if let Some(ui) = owner.ui.current() {
                    ui.saved_group(i64::from(index));
                }
            }
            fn player_group(&mut self, player: u64, index: i64) -> u64 {
                let Ok(index) = usize::try_from(index) else { return 0 };
                self.world_owner()
                    .inspect(|world| {
                        crate::units::player::with_player_in(world, player, |pl| {
                            pl.objects.mGroups.get(index).map_or(0, |group| group.raw() as u64)
                        })
                    })
                    .unwrap_or(0)
            }
            fn player_id(&mut self, player: u64) -> u32 {
                self.inspect(|world, _| world.player_by_handle(player).map_or(0, crate::world::Player::raw_id))
            }
            fn player_groups_clear(&mut self, player: u64, list: go::GroupList) {
                with_lists_in(self.world_owner(), player, |l| l.get_mut(list).clear())
            }
            fn player_groups_erase(&mut self, player: u64, list: go::GroupList, group: u64) {
                with_lists_in(self.world_owner(), player, |l| l.erase_first(list, group))
            }
            fn player_selection(&mut self, player: u64) -> go::SelectionPair {
                self.world_owner()
                    .inspect(|world| {
                        crate::units::player::with_player_in(world, player, |pl| go::SelectionPair {
                            active: pl.objects.mActiveGroup.raw() as u64,
                            selected: pl.objects.mSelectedGroup.raw() as u64,
                        })
                    })
                    .unwrap_or_default()
            }
            fn player_groups_push(&mut self, player: u64, list: go::GroupList, group: u64) {
                with_lists_in(self.world_owner(), player, |l| l.get_mut(list).push(group))
            }
            fn compute_values(&mut self, group: u64) {
                self.world_owner().update(|world| GroupSpeeds::new(group).apply_in(world));
            }
            fn goal_location(&mut self, goal: u64) -> [f32; 3] {
                let mut io = crate::units::rust_goal::EeUnitsGoalIo::default();
                crate::units::goal_obj::invoke_io_in(
                    self.world_owner(),
                    goal,
                    crate::units::rust_goal::GoalAction::Location,
                    (0, 0),
                    &mut io,
                );
                [io.f[0], io.f[1], io.f[2]]
            }
            fn delete_goal(&mut self, goal: u64) {
                crate::units::goal_obj::delete_goal_in(self.world_owner(), goal);
            }
            fn goal_moves_together(&mut self, goal: u64) -> bool {
                self.inspect(|world, _| {
                    world.goals().get_raw(goal).is_some_and(|g| {
                        g.kind == GOAL_LOCATION
                            && matches!(&g.state,crate::world::goal::GoalKind::Location(l) if l.group_movement)
                    })
                })
            }
            fn clear_area_outlines_if_shown(&mut self) {
                self.world_owner().update(|w| {
                    crate::units::rec::MapWrite::ClearOutlines.edit_in(w, |m| m.tile_runs.clear());
                });
            }
            fn area_outlines(&mut self, areas: &[[i64; 4]], continents: &[u16]) {
                // Resolve the RTS map once. The continent lookup may re-enter the world,
                // so detach the output buffer until the last edge has been visited.
                use crate::units::rec::{MapSource, MapWrite};
                let Some((handle, space, mut runs)) = self.world_owner().update(|w| {
                    MapWrite::Plain(MapSource::Published)
                        .edit_in(w, |m| (m.as_handle(), m.terrain.is_space_map(), std::mem::take(&mut m.tile_runs)))
                }) else {
                    // The selection still needs a matching clear even if no map was published.
                    self.world_owner().update(|w| {
                        MapWrite::ShowOutlines(None).edit_in(w, |_| ());
                    });
                    return;
                };
                crate::terrain::raise::selection_runs(
                    areas,
                    continents,
                    space,
                    &mut |x, y| {
                        self.world_owner().inspect(|w| {
                            crate::astar::world_view::RegisteredManager::in_world(w)
                                .record()
                                .expect("the continent manager's record is registered")
                                .region_id_in(w, crate::astar::continent_grid::EePoint { x, y }, 4)
                        })
                    },
                    &mut runs,
                );
                self.world_owner().update(|w| {
                    MapWrite::ShowOutlines(Some(handle)).edit_in(w, |m| m.tile_runs = runs);
                });
            }
            fn area_effect_radius(&mut self, records: &crate::tech::area_records::AreaRecords, template: i64) -> f32 {
                records.template_radius(template as u32)
            }
            fn player_units(&mut self, player: u64) -> Vec<u64> {
                self.world_owner().inspect(|w| crate::units::player_units::Roster::Player(player).handles_in(w, false))
            }
        }

        #[cfg(not(test))]
        impl crate::units::selection::SelectionHost for $($ty)+ {
            fn selectable(&mut self, unit: u64) -> bool {
                self.world_owner()
                    .inspect(|w| {
                        let u = crate::units::rec::unit_in(w, unit)?;
                        let c = w.class(u.unit.mUnitClass?)?;
                        let f = &c.fields;
                        Some(crate::units::cls_dispatch::selectable(f.mCategory as usize, f.mUnitType, f.mIsFlare))
                    })
                    .unwrap_or(true)
            }
            fn has_doppelganger(&mut self, player: u64, unit: u64) -> bool {
                self.inspect(|world, _| {
                    let position = world.units().get_by_handle(unit).and_then(|u| u.rts.mTile);
                    let tile = crate::units::rec::tile_handle_in(world, position);
                    let id = world.player_by_handle(player).map_or(0, |p| p.raw_id());
                    tile != 0 && crate::units::dm_body::get_doppelganger(world, tile, unit, i64::from(id)).is_some()
                })
            }
            fn play_sound(&mut self, player: u64, unit: u64, cue: crate::units::selection::Sound) {
                crate::units::upgrade_media::GroupCue::Command { unit, cue }.play(player);
            }
            fn acknowledgement_delay(&mut self) -> u32 {
                // `gWorldTable.GetLongValue(kWorldAcknowledgementDelay)`
                ee_data::tables::ee_data_world_entry(
                    ee_data::world_constants::EEWorldConstant::kWorldAcknowledgementDelay as u32,
                )
                .mLongValue as u32
            }
            fn viewed_unit(&mut self, player: u64) -> u64 {
                self.inspect(|world, _| world.player_by_handle(player).map_or(0, |p| p.objects.mViewedUnit.raw() as u64))
            }
            fn set_viewed_unit(&mut self, player: u64, unit: u64) {
                self.world_owner().update(|world| {
                    crate::units::player::with_player_mut_in(world, player, |p| {
                        p.objects.mViewedUnit = crate::units::player_objects::RtsUnitHandle::from_raw(unit as usize);
                    });
                });
            }
            fn sees_all(&mut self, player: u64) -> bool {
                self.inspect(|world, _| world.player_by_handle(player).is_some_and(|p| p.rts.mSeesAll))
            }
            fn acknowledged(&mut self, player: u64) -> (i32, i32) {
                self.world_owner()
                    .inspect(|world| {
                        crate::units::player::with_player_in(world, player, |p| {
                            (p.fields.mLastAcknowledgedGroup, p.fields.mLastAcknowledgementTime)
                        })
                    })
                    .unwrap_or_default()
            }
            fn set_acknowledged(&mut self, player: u64, group: i32, time: i32) {
                self.world_owner().update(|world| {
                    crate::units::player::with_player_mut_in(world, player, |p| {
                        p.fields.mLastAcknowledgedGroup = group;
                        p.fields.mLastAcknowledgementTime = time;
                    });
                });
            }
            fn select_pick(&mut self, player: u64, ids: &[u32]) -> Vec<u32> {
                self.inspect(|world, _| crate::units::ffi::Selection::Pick(player).read(world, ids)).finish()
            }
        }

        #[cfg(not(test))]
        impl crate::units::selection::UpgradesHost for $($ty)+ {
            fn refresh_next(
                &mut self,
                player: u64,
                cursor: &mut crate::units::selection::UpgradeCursor,
            ) -> Option<(crate::units::selection::UpgradeValues, crate::units::selection::UpgradeValues)> {
                crate::units::uc_rest::refresh_upgrade(&mut crate::units::uc_body::game::Game::default(), player, cursor)
            }
            fn set_hit_points(&mut self, unit: u64, value: i32) {
                crate::units::eu_body::game::set_hit_points_in(self.world_owner(), unit, i64::from(value));
            }
            fn rescale_flight_time(&mut self, complex: u64, old: i32, new: i32) {
                self.world_owner().update(|world| {
                    crate::units::step::UnitStep::for_tick(world, complex).rescale_flight_time(old, new);
                });
            }
            fn make_area_effects(&mut self, complex: u64) {
                crate::units::cu_world::make_area_effects(&mut crate::units::cu_body::game::Game::default(), complex);
            }
        }

        #[cfg(not(test))]
        impl PathWaits for $($ty)+ {
            fn await_path(&mut self, request_id: i64, group: G, key: i64) {
                // the group referenced for the wait (group_obj.rs restore_active); the attach releases it
                let g = group as u64;
                request::await_request(
                    request_id as i32 as i64,
                    Box::new(move |r| {
                        // SAFETY: the waiting group, referenced until now
                        go::path_resolved(&mut GameGroups, g as G, key, r)
                    }),
                );
            }
        }
    };
}

    impl_group_hosts!(GameGroups);
    impl_group_hosts!(OwnedGroups<'_>);

    /// `kGoalLocation`
    const GOAL_LOCATION: u8 = 1;

    fn path_area_id_at_in(owner: &dyn crate::world::game_hooks::GameWorld, x: i32, y: i32) -> u16 {
        owner.inspect(|w| {
            let area = crate::astar::world_view::RegisteredManager::in_world(w).record().map_or(0, |r| {
                r.area_at_in(
                    w,
                    crate::astar::cm_queries::CmArea::PathArea,
                    crate::astar::continent_grid::EePoint { x, y },
                )
            });
            w.areas().path_area(area).map_or(0, |pa| pa.rec.id)
        })
    }

    fn map_dimensions_in(owner: &dyn crate::world::game_hooks::GameWorld) -> (i64, i64) {
        owner.inspect(|w| {
            crate::astar::world_view::RegisteredManager::in_world(w)
                .record()
                .map_or((0, 0), |r| (r.width as i64, r.height as i64))
        })
    }

    struct GroupSpeeds {
        group: u64,
        cap: f32,
    }

    impl GroupSpeeds {
        fn new(group: u64) -> Self {
            let cap = ee_data::tables::ee_data_world_entry(
                ee_data::world_constants::EEWorldConstant::kWorldGroupSpeedCapFactor as u32,
            )
            .mFloatValue;
            Self { group, cap }
        }
    }

    impl PlayerMutation for GroupSpeeds {
        type Output = ();
        fn apply_in(self, world: &mut crate::World) {
            let Self { group, cap } = self;
            let members = world.groups().get_raw(group).map_or(&[][..], |g| g.units.as_slice());
            let values = crate::units::ag::compute_values(
                cap,
                members.iter().map(|&handle| {
                    let Some(unit) = UnitView::from_world_handle(world, handle) else { return [0.0; 4] };
                    let Some(stats) = unit.stats() else { return [0.0; 4] };
                    let f = &stats.upgrade().fields;
                    [f.mMaxVelocity, f.mAcceleration, f.mMaxAngularVelocity, f.mAngularAcceleration]
                }),
            );
            if let Some(gr) = world.groups_mut().get_raw_mut(group) {
                gr.fields.set_values(&values);
            }
        }
    }

    #[cfg(not(test))]
    mod entry_points {
        use super::*;

        /// The saved game's file (the player save's primitives, `EESaveFilePrimitive` over the `FSFile`) and its path
        /// requests.
        struct SaveFile {
            file: *mut c_void,
        }
        impl SaveIo for SaveFile {
            fn transfer(&mut self, field: Primitive<'_>) -> i32 {
                crate::units::player_save::SaveCtx::from_ptr(self.file).transfer(field)
            }
        }

        impl FileOut for SaveFile {
            fn put(&mut self, item: Item) {
                match item {
                    Item::I32(v) => self.write_long(v),
                    Item::U32(v) => self.write_ulong(v),
                    Item::Bool(v) => self.write_bool(v),
                    _ => unreachable!("a request's record is longs, unsigned longs and bools"),
                };
            }
        }
        impl FileIn for SaveFile {
            fn u32(&mut self) -> Result<u32, i32> {
                let mut v = Default::default();
                match self.read_ulong(&mut v) {
                    0 => Ok(v),
                    error => Err(error),
                }
            }
            fn i32(&mut self) -> Result<i32, i32> {
                let mut v = Default::default();
                match self.read_long(&mut v) {
                    0 => Ok(v),
                    error => Err(error),
                }
            }
            fn u16(&mut self) -> Result<u16, i32> {
                unreachable!("not in a request's record")
            }
            fn bool(&mut self) -> Result<bool, i32> {
                let mut v = Default::default();
                match self.read_bool(&mut v) {
                    0 => Ok(v),
                    error => Err(error),
                }
            }
            fn f32(&mut self) -> Result<f32, i32> {
                unreachable!("not in a request's record")
            }
            fn bytes(&mut self, _len: usize) -> Result<Vec<u8>, i32> {
                unreachable!("not in a request's record")
            }
        }

        impl SavedPaths for SaveFile {
            fn save_path(&mut self, path: u64) {
                // `EESaveAutoPathRequest`: every field (save 0.277)
                // SAFETY: the group's live request
                let rr = { request::record(path) };
                rr.write(self);
            }
            fn load_path(&mut self) -> (i32, u64) {
                // `EELoadAutoPathRequest`: a new request (one reference, the caller's), none on an error
                match RequestRecord::read(self) {
                    Ok(rr) => (0, request::from_record(&rr)),
                    Err(e) => (e, 0),
                }
            }
        }

        // ---- the entry points (the C++ names' members; `g` the group)

        /// `GetNumUnits()`.
        ///
        /// # Safety
        /// `g` is a live group (as for every entry point below).
        pub fn ee_units_group_len(g: *mut EeUnitsGroup) -> u32 {
            GameGroups.inspect(|world, _| go::len(world, g)) as u32
        }

        /// `GetUnit(i)`.
        ///
        /// # Safety
        /// As [`ee_units_group_reference`].
        pub fn ee_units_group_unit(g: *mut EeUnitsGroup, i: i32) -> *mut c_void {
            GameGroups.inspect(|world, _| go::unit_at(world, g, i as usize)) as usize as *mut c_void
        }

        /// `Contains(unit)`.
        ///
        /// # Safety
        /// As [`ee_units_group_reference`].
        pub fn ee_units_group_contains(g: *mut EeUnitsGroup, unit: *mut c_void) -> bool {
            GameGroups.inspect(|world, _| go::contains(world, g, unit as u64))
        }

        /// `GetBounds(out)`: `out` the rectangle's bottom, left, right, top.
        pub fn ee_units_group_bounds(g: *mut EeUnitsGroup, out: &mut [f32; 4]) {
            go::bounds(&mut GameGroups, g, out)
        }

        /// `GetFlags()`'s 17 flags.
        pub fn ee_units_group_flags(g: *mut EeUnitsGroup) -> [u8; 17] {
            go::flags(&mut GameGroups, g)
        }

        /// `Load(major, minor, file)` / `Save(major, minor, file)` (`save`) using the active save file.
        pub fn ee_units_group_file(g: *mut EeUnitsGroup, save: bool, file: *mut c_void) -> i32 {
            let mut s = SaveFile { file };
            if save {
                go::save(&mut GameGroups, g, &mut s)
            } else {
                go::load(&GameGroups, g, &mut s)
            }
        }

        /// `SetGoal(goal, queued)`.
        pub fn ee_units_group_set_goal(g: *mut EeUnitsGroup, goal: u64, queued: bool) {
            go::set_goal(&mut GameGroups, g, goal, queued)
        }

        /// `TellGroup(unit, location)`.
        pub fn ee_units_group_tell(g: *mut EeUnitsGroup, unit: *mut c_void, location: [f32; 3]) {
            crate::units::step::UnitStep::live(unit as u64, |step| step.reserve_destination(Some(g), location));
        }

        /// Record a reserved destination only while the unit belongs to an active group.
        pub(crate) fn notify_group(unit: u64, point: [f32; 3]) {
            crate::units::step::UnitStep::live(unit, |step| step.reserve_destination(None, point));
        }

        /// `EESaveActiveGroups(file)` using the active save file.
        ///
        /// # Safety
        /// `file` the primitive's open file.
        pub fn ee_units_groups_save_active(file: *mut c_void) {
            go::save_all(&mut GameGroups, &mut SaveFile { file })
        }

        /// `EELoadActiveGroups(file)`: the first read error; the groups come back at the loaded game's first tick.
        ///
        /// # Safety
        /// As [`ee_units_groups_save_active`].
        pub fn ee_units_groups_load_active(file: *mut c_void, fixups: &crate::world::game_hooks::LoadQueue) -> i32 {
            match go::load_all(&mut GameGroups, &mut SaveFile { file }) {
                Err(e) => e as i32,
                Ok(lists) => {
                    // at the first tick (the units are back), before the graph searches are resolved (EEAfterLoadLast)
                    fixups.after_load(
                        crate::world::game_hooks::LoadPhase::Restore,
                        Box::new(move || go::restore_all(&mut GameGroups, &mut { lists })),
                    );
                    0
                }
            }
        }

        /// `gContinentManager.GetPathAreaIDAt(EETileLocation(x, y))`: the path area's id at the tile, 0 if none (was
        /// EEGroup.cpp's C++; units round 20).
        pub(crate) fn path_area_id_at(x: i32, y: i32) -> u16 {
            path_area_id_at_in(&crate::astar::world_view::RegisteredWorld, x, y)
        }
    }

    #[cfg(not(test))]
    pub use entry_points::*;
    #[cfg(not(test))]
    pub(crate) use entry_points::{notify_group, path_area_id_at};
}

#[cfg(not(test))]
pub use live::*;
#[cfg(not(test))]
pub(crate) use live::{notify_group, path_area_id_at, with_lists};

#[cfg(test)]
mod tests {
    use super::GameGroups;
    use crate::ids::{ClassId, GroupId, PlayerId};
    use crate::units::group_obj;
    use crate::units::kinds::EE_OBJECT_COMPLEX_UNIT;
    use crate::world::game_hooks::GameWorld;
    use crate::world::goal::GoalKind;
    use crate::world::group::GroupKind;
    use crate::world::{Player, Unit, UnitClass, World};

    struct IsolatedOwner(std::sync::Mutex<World>);

    impl IsolatedOwner {
        fn new() -> Self {
            Self(std::sync::Mutex::new(World::new()))
        }
    }

    impl GameWorld for IsolatedOwner {
        fn read(&self, _: &'static std::panic::Location<'static>, f: &mut dyn FnMut(&World)) {
            match self.0.try_lock() {
                Ok(guard) => f(&guard),
                Err(std::sync::TryLockError::Poisoned(e)) => f(&e.into_inner()),
                Err(std::sync::TryLockError::WouldBlock) => panic!("no nested group_host world borrow"),
            }
        }
        fn write(&self, _: &'static std::panic::Location<'static>, f: &mut dyn FnMut(&mut World)) {
            match self.0.try_lock() {
                Ok(mut guard) => f(&mut guard),
                Err(std::sync::TryLockError::Poisoned(e)) => f(&mut e.into_inner()),
                Err(std::sync::TryLockError::WouldBlock) => panic!("no nested group_host world borrow"),
            }
        }
    }

    #[test]
    fn two_worlds_isolate_group_new_add_order_remove_and_clear_without_global_world() {
        let cell_a = IsolatedOwner::new();
        let cell_b = IsolatedOwner::new();
        let owner_a: &dyn GameWorld = &cell_a;
        let owner_b: &dyn GameWorld = &cell_b;

        let setup = |owner: &dyn GameWorld, (unit_type, kind_flags): (u32, i32), group_movement: bool| {
            owner.update(|w| {
                let cid = ClassId::new(1);
                let mut cls = UnitClass::new();
                cls.fields.mUnitType = unit_type;
                cls.fields.mKindFlags = kind_flags;
                w.unit_classes_mut().insert(cid, cls);

                let slot = PlayerId::new(1).unwrap();
                let mut pl = Box::new(Player::new());
                pl.rts.mPlayerID = 1;
                pl.group_lists = Some(Default::default());
                let player = pl.as_handle();
                w.set_player(slot, pl);

                let mut make_unit = |uid: u32| {
                    let mut u = Box::new(Unit::new(true));
                    u.rts.mObjectKind.mValue = EE_OBJECT_COMPLEX_UNIT;
                    u.rts.mIsValid = true;
                    u.rts.mUnitID = uid;
                    u.rts.mPlayer = Some(slot);
                    u.unit.mHitPoints = 50;
                    u.unit.mUnitClass = Some(cid);
                    let (id, handle) = w.units_mut().insert(u, true);
                    w.units_mut().get_mut(id).unwrap().unit.mComplexUnit = Some(id);
                    (id, handle)
                };
                let (id1, u1) = make_unit(101);
                let (id2, u2) = make_unit(102);

                let goal = w.goals_mut().alloc(1, true, 0).to_raw();
                w.goals_mut().set_kind_state(
                    goal,
                    GoalKind::Location(crate::units::location::EeUnitsLocationGoal {
                        group_movement,
                        ..Default::default()
                    }),
                );
                (player, (id1, u1), (id2, u2), goal)
            })
        };

        let (player_a, (id1_a, u1_a), (id2_a, u2_a), goal_a) = setup(owner_a, (10, 0x4), true);
        let (player_b, (id1_b, u1_b), (_, u2_b), goal_b) = setup(owner_b, (20, 0x8), false);

        let mut host_a = GameGroups::for_owner(owner_a);
        let mut host_b = GameGroups::for_owner(owner_b);

        let sel_a = group_obj::new(&mut host_a, GroupKind::Selected, player_a, 0);
        let sel_b = group_obj::new(&mut host_b, GroupKind::Selected, player_b, 0);
        let act_a = group_obj::new(&mut host_a, GroupKind::Active, player_a, 0);
        let act_b = group_obj::new(&mut host_b, GroupKind::Active, player_b, 0);
        let saved_a = group_obj::new(&mut host_a, GroupKind::Saved, player_a, 1);
        let saved_b = group_obj::new(&mut host_b, GroupKind::Saved, player_b, 1);
        assert_eq!(sel_a as usize, sel_b as usize);
        assert_eq!(act_a as usize, act_b as usize);
        assert_eq!(saved_a as usize, saved_b as usize);

        group_obj::set_saved_group_in(&host_a, sel_a as usize as u64, saved_a as usize as u64);
        group_obj::add(&mut host_a, sel_a, u1_a);
        group_obj::add(&mut host_b, sel_b, u1_b);
        group_obj::add(&mut host_b, sel_b, u2_b);
        group_obj::add(&mut host_a, saved_a, u1_a);
        group_obj::add(&mut host_b, saved_b, u2_b);

        assert_eq!(owner_a.inspect(|w| group_obj::units(w, sel_a)), vec![u1_a]);
        assert_eq!(owner_a.inspect(|w| group_obj::saved_group_of(w, sel_a as usize as u64)), 0);
        assert_eq!(owner_b.inspect(|w| group_obj::units(w, sel_b)), vec![u1_b, u2_b]);
        assert_eq!(owner_a.inspect(|w| group_obj::type_counts(w, sel_a)), vec![(10, 1)]);
        assert_eq!(owner_b.inspect(|w| group_obj::type_counts(w, sel_b)), vec![(20, 2)]);
        assert_eq!(owner_a.inspect(|w| group_obj::kind_flags_of(w, sel_a as usize as u64)), 0x4);
        assert_eq!(owner_b.inspect(|w| group_obj::kind_flags_of(w, sel_b as usize as u64)), 0x8);

        group_obj::add(&mut host_a, act_a, u1_a);
        group_obj::add(&mut host_a, act_a, u2_a);
        group_obj::add(&mut host_b, act_b, u1_b);
        assert_eq!(
            owner_a.inspect(|w| w.units().get(id2_a).unwrap().complex.mActiveGroup),
            GroupId::from_raw(act_a as usize as u64)
        );
        assert_eq!(
            owner_b.inspect(|w| w.units().get(id1_b).unwrap().complex.mActiveGroup),
            GroupId::from_raw(act_b as usize as u64)
        );

        group_obj::order_goal(&mut host_a, act_a, goal_a, true, Some(77));
        group_obj::order_goal(&mut host_b, act_b, goal_b, false, Some(88));
        assert_eq!(
            owner_a.inspect(|w| {
                let f = group_obj::active_group_fields(w, act_a as usize as u64);
                (group_obj::goal_of(w, act_a as usize as u64), f.mAction, f.mIsQueued, f.mMovesTogether)
            }),
            (goal_a, 77, true, true)
        );
        assert_eq!(
            owner_b.inspect(|w| {
                let f = group_obj::active_group_fields(w, act_b as usize as u64);
                (group_obj::goal_of(w, act_b as usize as u64), f.mAction, f.mIsQueued, f.mMovesTogether)
            }),
            (goal_b, 88, false, false)
        );

        group_obj::remove_unit(&mut host_a, act_a, u1_a);
        assert_eq!(owner_a.inspect(|w| group_obj::units(w, act_a)), vec![u2_a]);
        assert_eq!(owner_a.inspect(|w| w.units().get(id1_a).unwrap().complex.mActiveGroup), None);
        assert_eq!(owner_b.inspect(|w| group_obj::units(w, act_b)), vec![u1_b]);

        group_obj::clear(&mut host_a, sel_a);
        group_obj::clear(&mut host_a, act_a);
        group_obj::clear(&mut host_a, saved_a);
        assert_eq!(owner_a.inspect(|w| group_obj::len(w, sel_a)), 0);
        assert_eq!(owner_a.inspect(|w| group_obj::len(w, act_a)), 0);
        assert_eq!(owner_a.inspect(|w| group_obj::len(w, saved_a)), 0);
        assert_eq!(owner_b.inspect(|w| group_obj::len(w, sel_b)), 2);
        assert_eq!(owner_b.inspect(|w| group_obj::len(w, act_b)), 1);
        assert_eq!(owner_b.inspect(|w| group_obj::len(w, saved_b)), 1);

        group_obj::clear(&mut host_b, sel_b);
        group_obj::clear(&mut host_b, act_b);
        group_obj::clear(&mut host_b, saved_b);
        for g in [sel_a, act_a, saved_a] {
            group_obj::dereference(&mut host_a, g);
        }
        for g in [sel_b, act_b, saved_b] {
            group_obj::dereference(&mut host_b, g);
        }
        assert!(owner_a.inspect(|w| w.groups().is_empty()));
        assert!(owner_b.inspect(|w| w.groups().is_empty()));
        assert!(crate::world::game_hooks::with_world(|w| w.groups().is_empty()));
    }
}
