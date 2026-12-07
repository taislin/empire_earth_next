//! The town host's bodies over the world (AI Thread cluster round 7; were EETown.cpp's, whole since player/tech round 7):
//! a building's facts (`EE_CP_TOWN_UNIT`), `IsTownUnit`, the patrol group's search, making, points and release, the
//! world's flags, the constructor. Absent from a test binary but [`town_unit_kind`].

// `c_long`/`c_ulong` are 32 bits on Windows and 64 elsewhere
#![allow(clippy::unnecessary_cast, clippy::useless_conversion)]

/// What `IsTownUnit`'s first test reads of a unit and its class.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct TownUnit {
    pub has_tile: bool,
    pub family: u32,
    pub land_building: bool,
    pub category: u32,
    pub max_velocity: f32,
    pub wall: bool,
}

/// `IsTownUnit`'s first test: a placed, non-ambient, immobile land building (or category 0x13), no wall unless the
/// owner is human (`human` asked only for a wall, as the original's `||`).
pub(crate) fn town_unit_kind(u: &TownUnit, human: impl FnOnce() -> bool) -> bool {
    u.has_tile
        && u.family != 0x23
        && (u.land_building || u.category == 0x13)
        && u.max_velocity == 0.0
        && (!u.wall || human())
}

/// A packed tile (x in the high word, y in the low one) as two `long`s.
pub(crate) fn unpack(v: i64) -> (i32, i32) {
    ((v >> 32) as i32 as i32, v as i32 as i32)
}

#[cfg(not(test))]
pub(crate) use game::*;

#[cfg(not(test))]
pub(crate) mod game {
    use std::ffi::c_void;

    use super::super::town::{self, EeTownFields, TownIo};
    use super::*;
    use crate::units::patrol_group::{
        ee_units_pg_new, game_dereference, game_set_points, reference, set_town_patrol, EeUnitsPatrolGroup,
    };
    use crate::units::player_lists::{ee_units_lists_add, EE_UNITS_LISTS_PATROLS};
    use crate::world::{UnitView, WorldRead, WorldView};

    fn world_read<R>(f: impl FnOnce(&WorldRead) -> R) -> R {
        crate::cp::cp_world_read(f)
    }

    fn unit_info(unit: u64) -> Option<(crate::ids::UnitId, bool)> {
        crate::cp::cp_world(|w| {
            let id = crate::cp::unit_id_in(w, unit)?;
            let complex = w
                .units()
                .get(id)
                .is_some_and(|u| u.rts.mObjectKind.mValue == crate::units::kinds::EE_OBJECT_COMPLEX_UNIT);
            Some((id, complex))
        })
    }

    /// Unit `id`'s `GetTechTreeNode()`'s `mData->mKind` (its owner's tree's node of its class's technology; -1: no
    /// node).
    fn node_kind(id: crate::ids::UnitId) -> i64 {
        let Some((player, technology)) = world_read(|t| {
            let u = UnitView::of_id(t, id)?;
            Some((u.player().map_or(0, |p| p.handle()), u.class().map_or(0, |c| c.technology())))
        }) else {
            return -1;
        };
        use crate::tech::tree_objects as to;
        // SAFETY: the unit's live player, its tree, and its loaded node data
        unsafe {
            let node = to::tree_get(
                std::ptr::with_exposed_provenance_mut(to::player_tree(player as usize)),
                technology as i32,
            );
            if node.is_null() || (*node).mData.is_null() {
                -1
            } else {
                (*(*node).mData).mKind as i64
            }
        }
    }

    /// Unit `unit`'s `FindAreaTile(true, 1)` (the virtual: EEComplexUnit's for a complex unit, else EEUnit's).
    fn area_tile(unit: u64, complex: bool) -> (i32, i32) {
        let what = if complex {
            crate::units::cu_world::EE_UNITS_CU_DO_FIND_AREA_TILE
        } else {
            crate::units::eu_body::EE_UNITS_EU_DO_FIND_AREA_TILE
        };
        let p = std::ptr::with_exposed_provenance_mut::<c_void>(unit as usize);
        // SAFETY: a live unit of the body's kind; x in the low word, y in the high one
        let v = {
            if complex {
                crate::units::cu_body::game::ee_units_cu_body(what, p, 1, 1, 0)
            } else {
                crate::units::eu_body::game::ee_units_eu_body(what, p, 1, 1, 0)
            }
        };
        (v as i32 as i32, (v >> 32) as i32 as i32)
    }

    /// Unit `id`'s owner has a human player (`mPlayer->mHumanPlayer != NULL`).
    fn human_owner(id: crate::ids::UnitId) -> bool {
        world_read(|t| {
            UnitView::of_id(t, id).and_then(|u| u.player()).is_some_and(|p| !p.player().objects.mHumanPlayer.is_null())
        })
    }

    /// The operations below in Rust (`None`: the C++ host's).
    pub(crate) fn town_op(town: u64, f: &mut EeTownFields, op: i32, a: u64, io: &mut TownIo) -> Option<i64> {
        Some(match op {
            town::EE_CP_TOWN_UNIT => {
                let (id, complex) = unit_info(a)?;
                let kind = node_kind(id);
                let (x, y) = area_tile(a, complex);
                let (influence, is_wall, unit_type, player) = world_read(|t| {
                    let u = UnitView::of_id(t, id)?;
                    let c = u.class()?;
                    Some((
                        c.unit_class().fields.mInfluence,
                        c.wall(),
                        c.unit_type(),
                        u.player().map_or(0, |p| p.handle()),
                    ))
                })?;
                io.v[0] = influence as i64;
                io.v[1] = i64::from(kind == 4);
                io.v[2] = i64::from(is_wall);
                io.v[3] = unit_type as i64;
                io.v[4] = x as i64;
                io.v[5] = y as i64;
                io.v[6] = player as i64;
                0
            }
            town::EE_CP_TOWN_IS_TOWN_UNIT => i64::from(is_town_unit(a)),
            // the town's record (the town bodies' mock host answers these in the tests)
            town::EE_CP_TOWN_PLAYER => f.mPlayer as usize as i64,
            town::EE_CP_TOWN_HAS_PATROL => i64::from(!f.mPatrolGroup.is_null()),
            town::EE_CP_TOWN_FIND_PATROL => {
                find_patrol(town, f);
                0
            }
            town::EE_CP_TOWN_NEW_PATROL => {
                let g = ee_units_pg_new();
                f.mPatrolGroup = g;
                set_town_patrol(g as usize as u64, true);
                let player = f.mPlayer as usize as u64;
                // mPlayer->AddPatrolGroup(mPatrolGroup)
                // SAFETY: the town's live owner and its lists
                unsafe {
                    let lists = &mut *(*crate::world::player_fields::objects_of(player)).mLists.as_ptr();
                    ee_units_lists_add(lists, EE_UNITS_LISTS_PATROLS, g as usize as u64);
                }
                0
            }
            town::EE_CP_TOWN_SET_PATROL => {
                let player = f.mPlayer as usize as u64;
                let id = world_read(|t| crate::cp::cp_player_view(t, player).map_or(0, |p| p.id()));
                let pairs: Vec<(i64, i64)> = io.input.iter().map(|&(x, y)| (x as i64, y as i64)).collect();
                game_set_points(f.mPatrolGroup as usize as u64, &pairs, id);
                0
            }
            town::EE_CP_TOWN_FLAGS => world_read(|t| {
                WorldView::global(t).map_or(0, |w| i64::from(w.loading_saved_game()) | i64::from(w.clearing()) << 1)
            }),
            town::EE_CP_TOWN_DROP_PATROL => {
                let g = f.mPatrolGroup;
                if !g.is_null() {
                    game_dereference(g as usize as u64);
                    f.mPatrolGroup = std::ptr::null_mut();
                }
                0
            }
            _ => return None,
        })
    }

    /// `IsTownUnit`: a town's building (`town_unit_kind`) whose area tile is on the map and on a land continent.
    fn is_town_unit(unit: u64) -> bool {
        let Some((id, complex)) = unit_info(unit) else { return false };
        let facts = world_read(|t| {
            UnitView::of_id(t, id).and_then(|u| {
                let c = u.class()?;
                let f = &c.unit_class().fields;
                Some(TownUnit {
                    has_tile: u.tile().is_some(),
                    family: c.family() as u32,
                    land_building: c.land_building(),
                    category: c.category() as u32,
                    max_velocity: f.mMaxVelocity,
                    wall: c.wall(),
                })
            })
        });
        let Some(facts) = facts else { return false };
        if !town_unit_kind(&facts, || human_owner(id)) {
            return false;
        }
        let (x, y) = area_tile(unit, complex);
        let Some(r) = crate::astar::world_view::cm() else { return false };
        // gMapWidth, gMapHeight: the continent manager's record's
        if !((x as u32) < r.width && (y as u32) < r.height) {
            return false;
        }
        let id = r.continent_id_at(x, y);
        if id == 0 {
            return false;
        }
        let c = r.tables().tables[crate::astar::cm::EeAStarCmTable::Continents as usize].get(id as usize).copied();
        match c {
            Some(c) if c != 0 => crate::astar::objects::with_continent(c, |r| r.category == 1).unwrap_or(false),
            _ => false,
        }
    }

    /// `FindPatrolGroup` (0xac116): an own path point's group on a hull vertex, referenced.
    fn find_patrol(town: u64, f: &mut EeTownFields) {
        let player = f.mPlayer as usize as u64;
        let hull: Vec<(i64, i64)> = crate::astar::objects::with_area(town, |a, _| {
            a.hull_points().iter().map(|p| (p.x as i64, p.y as i64)).collect()
        })
        .unwrap_or_default();
        for (x, y) in hull {
            if !f.mPatrolGroup.is_null() {
                break;
            }
            let Some(found): Option<Vec<u64>> = world_read(|t| {
                let tile = WorldView::global(t).and_then(|w| w.map()).and_then(|m| m.tile(x, y))?;
                Some(
                    tile.units()
                        .flatten()
                        .filter(|u| {
                            u.class().is_some_and(|c| c.unit_type() == 0xdf)
                                && u.player().map_or(0, |p| p.handle()) == player
                        })
                        .map(|u| u.complex_unit().map_or(0, |c| c.patrol_group_handle()))
                        .collect(),
                )
            }) else {
                continue;
            };
            for g in found {
                if !f.mPatrolGroup.is_null() {
                    break;
                }
                if g != 0 {
                    let g = std::ptr::with_exposed_provenance_mut::<EeUnitsPatrolGroup>(g as usize);
                    f.mPatrolGroup = g;
                    reference(g as usize as u64);
                }
            }
        }
    }

    /// `EETown::IsTownUnit`.
    pub fn ee_cp_town_is_town_unit(unit: u64) -> bool {
        is_town_unit(unit)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_town_unit_is_an_immobile_building_and_a_wall_only_for_humans() {
        let b =
            TownUnit { has_tile: true, family: 1, land_building: true, category: 1, max_velocity: 0.0, wall: false };
        assert!(town_unit_kind(&b, || unreachable!()));
        assert!(town_unit_kind(&TownUnit { land_building: false, category: 0x13, ..b }, || unreachable!()));
        assert!(!town_unit_kind(&TownUnit { land_building: false, ..b }, || unreachable!()));
        assert!(!town_unit_kind(&TownUnit { family: 0x23, ..b }, || unreachable!()));
        assert!(!town_unit_kind(&TownUnit { max_velocity: 1.0, ..b }, || unreachable!()));
        assert!(!town_unit_kind(&TownUnit { has_tile: false, ..b }, || unreachable!()));
        assert!(town_unit_kind(&TownUnit { wall: true, ..b }, || true));
        assert!(!town_unit_kind(&TownUnit { wall: true, ..b }, || false));
    }

    #[test]
    fn a_packed_tile_unpacks_signed() {
        let v = ((-3i64 as u32 as i64) << 32) | (7u32 as i64);
        assert_eq!(unpack(v), (-3, 7));
    }
}
