//! The HUD's reads over synthetic world/player/unit fixtures.

use ee_sim::world::unit::Unit;

use super::*;

type FakeClass = ee_sim::world::unit_class::UnitClass;
type FakeStats = ee_sim::world::unit_class_upgrade::UnitClassUpgrade;

#[derive(Default)]
struct FakeWorld {
    rts: ee_sim::records::EeRtsWorldFields,
    fields: ee_sim::records::EeWorldFields,
}

fn addr<T>(v: &T) -> usize {
    v as *const T as usize
}

/// A two-unit selection of the local player (1): a land citizen (complex, on the map, cargo of one, a queue of two)
/// and an enemy's airport (player 2) without a complex unit.
#[test]
fn hud_reads_over_the_views() {
    let mut world = Box::<FakeWorld>::default();
    let me_id = ee_sim::ids::PlayerId::new(1).unwrap();
    let enemy_id = ee_sim::ids::PlayerId::new(2).unwrap();
    let citizen_cid = ee_sim::ids::ClassId::new(10);
    let airport_cid = ee_sim::ids::ClassId::new(11);
    let base_cid = ee_sim::ids::ClassId::new(12);

    let mut me = Box::new(ee_sim::world::Player::new());
    let mut enemy = Box::new(ee_sim::world::Player::new());
    me.rts.mPlayerID = 1;
    enemy.rts.mPlayerID = 2;
    enemy.saved.mEnemies[1] = 1;
    me.saved.mResourceCaps = [0, 0, 10, 20, 30, 40, 50];
    me.saved.mGameResult = 3;
    me.fields.mQueued.map.insert(7, (0.25, vec![17, 19]));
    let me_addr = me.as_handle() as usize;
    let enemy_addr = enemy.as_handle() as usize;
    world.rts.mPlayers[1] = me_addr as *mut _;
    world.rts.mPlayers[2] = enemy_addr as *mut _;
    world.fields.mCurrentPlayer = 1;
    world.fields.mInCinematic = true;
    let _world = with_test_world(&world.rts, &world.fields);

    let mut citizen_class = FakeClass::new();
    citizen_class.fields.mCategory = CATEGORY_LAND_CITIZEN as u32;
    citizen_class.fields.mUnitType = 7;
    citizen_class.fields.mL294 = -5;
    citizen_class.fields.mCommands = [1, 2, 3, 4, 5, 6, 7, 8, 9];
    citizen_class.fields.mNameStringID = 4321;
    citizen_class.fields.mHitPoints = 25;
    citizen_class.fields.mTransportCapacity = 2;
    citizen_class.fields.mUpgradesGunArmor = true;
    let mut base_class = FakeClass::new();
    base_class.fields.mAttack = 9;
    base_class.fields.mRange = 1.5;
    let mut stats = FakeStats::new(Some(base_cid));
    stats.links.mButton = ee_sim::world::unit_class_fields::ButtonHandle::from_raw(0xb00);
    stats.fields.mMaxHitPoints = 40;
    stats.fields.mBuildTimeScale = 0.0;
    stats.fields.mAttack = 3.25;
    stats.fields.mPower = 11;
    let mut airport_class = FakeClass::new();
    airport_class.fields.mUnitType = TYPE_AIRPORT as u32;
    airport_class.fields.mCategory = CATEGORY_GATE as u32;

    let mut map = Box::new(ee_sim::world::Map::new(1.0));
    map.rts.mSize = 1;
    map.reserve_tiles(1);
    map.reset_grid(1);
    let (tile_idx, _) = map.take_next_tile(0.0).unwrap();
    map.set_grid_slot(0, 0, Some(tile_idx));

    ee_sim::world::game_hooks::with_world_mut(|w| {
        w.set_player(me_id, me);
        w.set_player(enemy_id, enemy);
        w.unit_classes_mut().insert(citizen_cid, citizen_class);
        w.unit_classes_mut().insert(airport_cid, airport_class);
        w.unit_classes_mut().insert(base_cid, base_class);
        w.install_map(map);
    });

    let stats_handle = ee_sim::world::game_hooks::with_world_mut(|w| w.register_upgrade(stats));
    let (cargo_id, cargo_h) = ee_sim::world::game_hooks::with_world_mut(|w| {
        w.units_mut().insert(
            {
                let mut u = Box::new(Unit::new(true));
                u.rts.mObjectKind.mValue = 2;
                u
            },
            false,
        )
    });
    let (citizen_id, citizen_h) = ee_sim::world::game_hooks::with_world_mut(|w| {
        w.units_mut().insert(
            {
                let mut u = Box::new(Unit::new(true));
                u.rts.mObjectKind.mValue = 2;
                u.rts.mTileNode = ee_sim::ids::TileNodeHandle::from_raw(1);
                u.rts.mPlayer = Some(me_id);
                u.unit.mUnitClass = Some(citizen_cid);
                u.unit.mStats = ee_sim::ids::StatsHandle::from_raw(stats_handle as usize);
                u.rts.mUnitID = 77;
                u.rts.mTileX = 5;
                u.rts.mTileY = -3;
                u.unit.mHitPoints = 19;
                u.complex.mProductionTime = 1234;
                u.complex.mCurrentResearch = -1;
                u.complex.mPower = 6;
                u.complex.mCargo = vec![Some(cargo_id)];
                u.complex.mBuildQueue = vec![
                    ee_sim::world::unit_fields::EeUnitsProductionEntry { mTechnology: 101, mFlag: 0 },
                    ee_sim::world::unit_fields::EeUnitsProductionEntry { mTechnology: 202, mFlag: 0 },
                ];
                u
            },
            false,
        )
    });
    ee_sim::world::game_hooks::with_world_mut(|w| {
        w.units_mut().get_mut(citizen_id).unwrap().unit.mComplexUnit = Some(citizen_id)
    });
    let (airport_id, airport_h) = ee_sim::world::game_hooks::with_world_mut(|w| {
        w.units_mut().insert(
            {
                let mut u = Box::new(Unit::new(false));
                u.rts.mObjectKind.mValue = 1;
                u.rts.mPlayer = Some(enemy_id);
                u.unit.mUnitClass = Some(airport_cid);
                u.unit.mStats = ee_sim::ids::StatsHandle::from_raw(stats_handle as usize);
                u
            },
            false,
        )
    });
    {
        let t = WorldScope::read();
        ee_sim::world::game_hooks::with_world(|w| {
            let v = UnitView::of_id_in(t.token(), w, citizen_id).expect("arena citizen view");
            assert_eq!((v.id(), v.hit_points(), v.complex_unit_handle()), (77, 19, citizen_h));
            assert_eq!(v.complex_unit_in(w).map(|u| u.id()), Some(77));
        });
    }
    let selection: Vec<usize> = vec![citizen_h as usize, airport_h as usize];
    let units: Vec<u64> = selection.iter().map(|&u| u as u64).collect();
    let group = ee_sim::units::group_obj::detached(&units);
    ee_sim::world::game_hooks::with_world_mut(|w| {
        let me = w.player_mut(me_id).unwrap();
        me.objects.upgrades = vec![stats_handle];
        me.objects.mSelectedGroup = ee_sim::units::player_objects::SelectedGroupHandle::from_raw(group as usize);
        me.objects.mSelectedViewedUnit = ee_sim::units::player_objects::RtsUnitHandle::from_raw(airport_h as usize);
    });
    {
        use crate::screens::uit_direct::{portrait_build_scale, portrait_unit_alive};
        use crate::tech_tree::objects as tt;
        let unit = citizen_h as usize;
        assert!(portrait_unit_alive(unit));
        assert!(!portrait_unit_alive(airport_h as usize));
        use ee_sim::tech::store;
        let id = store::with_mut(|s| s.new_node(false));
        let node = tt::handle_of(Some(id));
        assert_eq!(portrait_build_scale(unit, node), None);
        store::with_mut(|s| {
            let data = s.new_data();
            s.fields_mut(id).mData = Some(data);
            let d = s.node_data_mut(id).unwrap();
            d.fields.mUnitClass = 0;
            d.fields.mMakesUnit = false;
        });
        assert_eq!(portrait_build_scale(unit, node), None);
        store::with_mut(|s| s.node_data_mut(id).unwrap().fields.mMakesUnit = true);
        assert_eq!(portrait_build_scale(unit, node), Some(0.0));
        assert_eq!(portrait_build_scale(airport_h as usize, node), None);
        store::with_mut(|s| {
            s.delete_data(id);
            s.remove_node(id);
        });
        assert_eq!(portrait_build_scale(unit, node), None);
    }
    let c = citizen_h as i64;
    let p = airport_h as i64;

    let scope = WorldScope::read();
    let mut form = crate::screens::hud_direct::FormCallHead::new(&scope);
    let selection_read = cursor_selection(form.scope).expect("the local player has a selected group");
    assert_eq!(selection_read.player as usize, me_addr);
    assert_eq!(selection_read.group as usize, group as usize);
    assert_eq!(selection_read.first as u64, citizen_h);
    assert_eq!(local_player_id(), 1);
    assert_eq!(hot_key_group(u32::MAX), 0);
    assert_eq!(computer_player(1), None);
    assert_eq!(computer_player(u32::MAX), None);
    assert_eq!(portrait_queue(citizen_h as usize), (Some(17), 0.25));
    assert_eq!(portrait_queue(airport_h as usize), (None, 0.0));
    ee_sim::world::game_hooks::with_world_mut(|w| {
        w.player_mut(me_id).unwrap().fields.mQueued.map.get_mut(&7).unwrap().1.clear();
    });
    assert_eq!(portrait_queue(citizen_h as usize), (None, 0.25));

    // the main panel group
    assert_eq!(main_group(form.scope, EE_SCREENS_MGR_OP_IN_CINEMATIC, 0, 0, 0), Some(1));
    assert_eq!(main_group(form.scope, EE_SCREENS_MGR_OP_SELECTED_COUNT, 0, 0, 0), Some(2));
    assert_eq!(main_group(form.scope, EE_SCREENS_MGR_OP_SELECTED_UNIT, 1, 0, 0), Some(p));
    assert_eq!(main_group(form.scope, EE_SCREENS_MGR_OP_VIEWED_UNIT, 0, 0, 0), Some(p));
    assert_eq!(main_group(form.scope, EE_SCREENS_MGR_OP_UNIT_HP, c, 0, 0), Some(19));
    assert_eq!(main_group(form.scope, EE_SCREENS_MGR_OP_UNIT_ID, c, 0, 0), Some(77));
    assert_eq!(main_group(form.scope, EE_SCREENS_MGR_OP_UNIT_KIND, c, 0, 0), Some(1 | 2 | 4));
    assert_eq!(main_group(form.scope, EE_SCREENS_MGR_OP_UNIT_KIND, p, 0, 0), Some(0));
    assert_eq!(main_group(form.scope, EE_SCREENS_MGR_OP_UNIT_L294, c, 0, 0), Some(-5));
    assert_eq!(main_group(form.scope, EE_SCREENS_MGR_OP_AIRPORT, c, 0, 0), Some(0));
    assert_eq!(main_group(form.scope, EE_SCREENS_MGR_OP_COMPLEX_LOCAL, c, 0, 0), Some(1));
    assert_eq!(main_group(form.scope, EE_SCREENS_MGR_OP_COMMAND, c, 8, 0), Some(9));
    assert_eq!(main_group(form.scope, EE_SCREENS_MGR_OP_ON_MAP_LOCAL, c, 0, 0), Some(1));
    assert_eq!(main_group(form.scope, EE_SCREENS_MGR_OP_ON_MAP_LOCAL, p, 0, 0), Some(0));
    assert_eq!(main_group(form.scope, EE_SCREENS_MGR_OP_WORKER, c, 0, 0), Some(1));
    assert_eq!(main_group(form.scope, EE_SCREENS_MGR_OP_QUEUE_SIZE, c, 0, 0), Some(2));
    assert_eq!(main_group(form.scope, EE_SCREENS_MGR_OP_QUEUE_KEY, c, 0, 1), Some(202));
    // the citizens' queue and the C++'s own ops stay the host's
    assert_eq!(main_group(form.scope, EE_SCREENS_MGR_OP_QUEUE_SIZE, c, 1, 0), None);
    assert_eq!(main_group(form.scope, EE_SCREENS_MGR_OP_FIELD, 0, 0, 0), None);

    // the icon bar, the portrait, the improvement and command buttons
    assert_eq!(icon_bar(EE_SCREENS_IB_OP_GROUP_COUNT, 0, 0), Some(2));
    assert_eq!(icon_bar(EE_SCREENS_IB_OP_GROUP_UNIT, 0, 0), Some(c));
    assert_eq!(icon_bar(EE_SCREENS_IB_OP_CARGO_COUNT, c, 0), Some(1));
    assert_eq!(icon_bar(EE_SCREENS_IB_OP_CARGO, c, 0), Some(cargo_h as i64));
    assert_eq!(icon_bar(EE_SCREENS_IB_OP_UNIT_TYPE, c, 0), Some(7));
    assert_eq!(icon_bar(EE_SCREENS_IB_OP_TILE, c, 0), Some(5 | -3i64 << 32));
    assert_eq!(icon_bar(EE_SCREENS_IB_OP_MAX_HIT_POINTS, c, 0), Some(40));
    assert_eq!(icon_bar(EE_SCREENS_IB_OP_BUTTON, c, 0), Some(0xb00));
    assert_eq!(portrait(EE_SCREENS_PT_OP_LOCAL, c), Some(1));
    assert_eq!(portrait(EE_SCREENS_PT_OP_PRODUCTION, c), Some(1234));
    assert_eq!(portrait(EE_SCREENS_PT_OP_RESEARCH, c), Some(-1));
    assert_eq!(upgrade(EE_SCREENS_UP_OP_FIRST_UNIT), Some(c));
    assert_eq!(upgrade(EE_SCREENS_UP_OP_GROUP_COUNT), Some(2));
    assert_eq!(status_button(form.scope, EE_SCREENS_SB_OP_UNIT_TYPE, 1), Some(TYPE_AIRPORT as i64));
    assert_eq!(status_button(form.scope, EE_SCREENS_SB_OP_UNIT, 2), Some(0));
    let mut cpp = crate::screens::game_cpp::Fake::default();
    let mut class_op = |op, slot| crate::screens::status_button_calls::call(&mut cpp, &mut form, op, slot, 0, 0);
    assert_eq!(class_op(EE_SCREENS_SB_OP_CLASS_PRESENT, citizen_cid.index() as i64), 0);
    form.owner = Some(crate::sim_world::cell());
    let mut class_op = |op, slot| crate::screens::status_button_calls::call(&mut cpp, &mut form, op, slot, 0, 0);
    assert_eq!(class_op(EE_SCREENS_SB_OP_CLASS_PRESENT, citizen_cid.index() as i64), 1);
    assert_eq!(class_op(EE_SCREENS_SB_OP_CLASS_GATE, airport_cid.index() as i64), 1);
    assert_eq!(class_op(EE_SCREENS_SB_OP_CLASS_NAME_ID, citizen_cid.index() as i64), 4321);
    assert_eq!(class_op(EE_SCREENS_SB_OP_CLASS_PRESENT, citizen_cid.index() as i64 + 65536), 0);

    // the main form
    assert_eq!(main_form(form.scope, EE_SCREENS_MF_OP_HAS_PLAYER, 0), Some(1));
    assert_eq!(main_form(form.scope, EE_SCREENS_MF_OP_GROUP_HAS_FIRST, 0), Some(1));
    assert_eq!(main_form(form.scope, EE_SCREENS_MF_OP_RESOURCE, 1), Some(20));
    assert_eq!(main_form(form.scope, EE_SCREENS_MF_OP_GAME_RESULT, 0), Some(3));
    assert_eq!(main_form(form.scope, EE_SCREENS_MF_OP_VICTORY_ENABLED, 0), Some(0));

    // the box selection's, the command's and the mouse modes' reads (round 6)
    {
        use crate::screens::command_units::{EE_SCREENS_CU_CATEGORY, EE_SCREENS_CU_GROUP_COUNT};
        use crate::screens::mouse_modes::*;
        use crate::screens::select_units::{
            EE_SCREENS_SU_DRAW_LINES, EE_SCREENS_SU_HAS_COMPLEX, EE_SCREENS_SU_OWN_LIVE,
        };
        assert_eq!(select_units(EE_SCREENS_SU_OWN_LIVE, c), Some(1));
        assert_eq!(select_units(EE_SCREENS_SU_OWN_LIVE, p), Some(0));
        assert_eq!(select_units(EE_SCREENS_SU_HAS_COMPLEX, c), Some(1));
        assert_eq!(select_units(EE_SCREENS_SU_HAS_COMPLEX, p), Some(0));
        assert_eq!(select_units(EE_SCREENS_SU_DRAW_LINES, c), None);
        assert!(selection_takes_facing());
        assert_eq!(command_units(EE_SCREENS_CU_GROUP_COUNT, 0), Some(2));
        assert_eq!(command_units(EE_SCREENS_CU_CATEGORY, 0), Some(CATEGORY_LAND_CITIZEN as i64));
        assert_eq!(command_units(EE_SCREENS_CU_CATEGORY, 1), Some(CATEGORY_GATE as i64));
        form.o.mFirst = Some(citizen_id);
        let mut unit = |field, picked| {
            form.o.mPicked = picked;
            mouse_mode(&form, EE_SCREENS_MF_OP_MD_UNIT, field)
        };
        assert_eq!(unit(EE_SCREENS_MF_UNIT_ID, None), Some(0));
        assert_eq!(unit(EE_SCREENS_MF_UNIT_ID, Some(citizen_id)), Some(77));
        assert_eq!(unit(EE_SCREENS_MF_UNIT_TILE_X, Some(citizen_id)), Some(5));
        assert_eq!(unit(EE_SCREENS_MF_UNIT_TILE_Y, Some(citizen_id)), Some(-3));
        assert_eq!(unit(EE_SCREENS_MF_UNIT_HAS_COMPLEX, Some(citizen_id)), Some(1));
        assert_eq!(unit(EE_SCREENS_MF_UNIT_HAS_COMPLEX, Some(airport_id)), Some(0));
        assert_eq!(unit(EE_SCREENS_MF_UNIT_COMPLEX_BUILT, Some(citizen_id)), Some(0));
        assert_eq!(unit(EE_SCREENS_MF_UNIT_SAME_PLAYER, Some(citizen_id)), Some(1));
        assert_eq!(unit(EE_SCREENS_MF_UNIT_IS_WALL, Some(citizen_id)), Some(0));
        // the visibility, attack and wonder set reads stay the C++'s
        assert_eq!(unit(EE_SCREENS_MF_UNIT_HOSTILE_SEEN, Some(citizen_id)), None);
        let first = |field| mouse_mode(&form, EE_SCREENS_MF_OP_MD_FIRST_FIELD, field);
        assert_eq!(first(EE_SCREENS_MF_FIRST_ALIVE), Some(1));
        assert_eq!(first(EE_SCREENS_MF_FIRST_HAS_COMPLEX), Some(1));
        assert_eq!(first(EE_SCREENS_MF_FIRST_CAN_RALLY), Some(0));
        assert_eq!(first(EE_SCREENS_MF_FIRST_IN_RANGE), None);
    }

    // the status box's view: the class's, the stats', the stats' class's values; the enemy is not friendly
    let v = status_box_view(c, true, true);
    assert_eq!((v.category, v.unit_type, v.class_hit_points, v.hit_points), (6, 7, 25, 19));
    assert_eq!((v.max_hit_points, v.stats_attack, v.stats_class_attack, v.stats_class_range), (40, 3.25, 9, 1.5));
    assert_eq!(v.upgrades_armor, [false, false, false, true, false, false]);
    assert!(v.friendly && v.complex && v.two_bars);
    assert_eq!((v.power, v.stats_power, v.complex_class_transport), (6, 11, 2));
    let (_, enemy_box_h) = ee_sim::world::game_hooks::with_world_mut(|w| {
        w.units_mut().insert(
            {
                let mut u = Box::new(Unit::new(false));
                u.rts.mObjectKind.mValue = 1;
                u.rts.mPlayer = Some(enemy_id);
                u.unit.mUnitClass = Some(citizen_cid);
                u.unit.mStats = ee_sim::ids::StatsHandle::from_raw(stats_handle as usize);
                u
            },
            false,
        )
    });
    let e = status_box_view(enemy_box_h as i64, false, true);
    assert!(!e.friendly && !e.complex && !e.two_bars);
    assert!(status_box_view(enemy_box_h as i64, false, false) == EeScreensHudUnit { friendly: false, ..e });
    // the read view's airport question: player 2 has none selected, player 1 has the airport in its selection
    {
        let screen = ScreenWorld::new(form.scope);
        let world = screen.hud().unwrap();
        assert!(screen.in_cinematic());
        {
            let mut replaced = world.fields;
            replaced.mInCinematic = false;
            replaced.mCurrentPlayer = -1;
            let _replacement = with_test_world(&world.rts, &replaced);
            assert!(!screen.in_cinematic());
            assert!(screen.hud().unwrap().current_player().is_none());
        }
        assert!(screen.in_cinematic());
        let owner = unit_owner(crate::gamecpp::records::UnitKey::Id(citizen_id), |_, _, player| Some(player.id()));
        assert_eq!(owner, Some(1));
        assert!(world.current_player().is_some_and(|p| airport_selected(screen.owner, p)));
        assert!(world.player(1).is_some_and(|p| airport_selected(screen.owner, p)));
        assert!(!world.player(2).is_some_and(|p| airport_selected(screen.owner, p)));
        assert!(!world.player(17).is_some_and(|p| airport_selected(screen.owner, p)));
        use super::super::game_view::{EeScreensGameView, EE_SCREENS_VIEW_CURRENT, EE_SCREENS_VIEW_PLAYER};
        for (slot, present, airport) in [(EE_SCREENS_VIEW_CURRENT, true, true), (2, true, false), (17, false, false)] {
            let mut snapshot = EeScreensGameView::default();
            screen.fill_game_view(EE_SCREENS_VIEW_PLAYER, slot, &mut snapshot);
            assert_eq!((snapshot.present, snapshot.airport_selected), (present, airport));
        }
    }

    // the diplomacy form's player: the enemy's enemies, resources from food on, the tribute fee
    ee_sim::world::game_hooks::with_world_mut(|w| {
        let enemy = w.player_mut(enemy_id).unwrap();
        enemy.saved.mResourceCaps = [9, 9, 1, 2, 3, 4, 5];
        enemy.saved.mSendChatMessage[4] = true;
        enemy.fields.mTributeFee = 0.25;
        enemy.rts.mSlot = 3;
    });
    let d = diplomacy_player(2, || true).unwrap();
    assert_eq!((d.player_id, d.slot, d.human, d.resources, d.enemies[1]), (2, 3, true, [1, 2, 3, 4, 5], 1));
    assert!(d.send_chat[4] && !d.send_chat[3] && d.tribute_fee == 0.25);
    assert!(diplomacy_player(5, || true).is_none());

    // the hot keys' snapshot: the citizen (alive, on a tile, selected, carried, with a goal) then a dead unit
    // without a complex unit; the aircraft's distance from the target
    let goal = ee_sim::world::game_hooks::with_world_mut(|w| {
        let g = ee_sim::units::goal_obj::goal_new_in(w, 7, false, 0);
        ee_sim::units::goal_obj::goal_set_id_in(w, g, 3);
        g
    });
    let container_id = ee_sim::world::game_hooks::with_world_mut(|w| {
        let (id, _) = w.units_mut().insert(
            {
                let mut u = Box::new(Unit::new(true));
                u.rts.mObjectKind.mValue = 2;
                u.physical_model.location.m[0][3] = 4.0;
                u.physical_model.location.m[1][3] = 6.0;
                u
            },
            false,
        );
        id
    });
    {
        let t = WorldScope::read();
        let cv = UnitView::of(t.token(), container_id).expect("arena container view");
        assert_eq!(cv.location(), [4.0, 6.0, 0.0]);
    }
    let dead_id = ee_sim::world::game_hooks::with_world_mut(|w| {
        let (id, _) = w.units_mut().insert(
            {
                let mut u = Box::new(Unit::new(false));
                u.rts.mObjectKind.mValue = 1;
                u.rts.mUnitID = 88;
                u
            },
            false,
        );
        id
    });
    let action = Box::new(ee_sim::units::script::Action::new(5));
    ee_sim::world::game_hooks::with_world_mut(|w| {
        let citizen = w.units_mut().get_mut(citizen_id).unwrap();
        citizen.rts.mNext = Some(dead_id);
        citizen.rts.mTile = Some(ee_sim::ids::TilePos::new(0, 0));
        citizen.complex.mGoalState = ee_sim::ids::GoalId::from_raw(goal);
        citizen.complex.mCommand = ee_sim::ids::ActionHandle::from_raw(addr(&*action));
        citizen.complex.mContainer = Some(container_id);
        citizen.complex.mIsCommandable = true;
        citizen.rts.mTileX = -10000;
    });
    ee_sim::world::game_hooks::with_world_mut(|w| {
        w.upgrade_mut(stats_handle).unwrap().fields.mMaxVelocity = 2.5;
        w.player_mut(me_id).unwrap().objects.mFirstUnit =
            ee_sim::units::player_objects::UnitPtrHandle::from_raw(citizen_h as usize);
    });
    let mut keep = Vec::new();
    let units = hot_key_units(true, [1.0, 2.0], &mut keep);
    assert_eq!(keep, vec![Some(citizen_id), None]);
    assert_eq!(units.len(), 2);
    let u = units[0];
    let want = EE_SCREENS_HK_F_COMPLEX
        | EE_SCREENS_HK_F_ALIVE
        | EE_SCREENS_HK_F_ON_TILE
        | EE_SCREENS_HK_F_SELECTED
        | EE_SCREENS_HK_F_C_COMMANDABLE
        | EE_SCREENS_HK_F_C_CONTAINER
        | EE_SCREENS_HK_F_C_GOAL;
    assert_eq!((u.unit_id, u.complex_id, u.flags, u.unit_type, u.category), (77, 77, want, 7, 6));
    assert_eq!((u.max_velocity, u.c_goal_kind, u.c_max_hit_points, u.command), (2.5f32.to_bits(), 7, 40, 5));
    assert_eq!(u.distance, (9.0f32 + 16.0).to_bits());
    assert_eq!(units[1], EeScreensHotKeyUnit { unit_id: 88, ..Default::default() });
    assert_eq!(hot_key_units(false, [0.0; 2], &mut keep)[0].distance, 0);

    // A stale next link ends the walk. The removed record must
    // not leave an extra ID in the companion list.
    assert!(ee_sim::world::game_hooks::with_world_mut(|w| w.units_mut().remove(dead_id).is_some()));
    assert_eq!(hot_key_units(true, [1.0, 2.0], &mut keep), vec![u]);
    assert_eq!(keep, vec![Some(citizen_id)]);

    // the sends' reads: the current player's index, a unit's id
    assert_eq!((current_player_index(), unit_id(c), unit_id(0)), (1, 77, 0));

    // no current player, no group
    world.fields.mCurrentPlayer = 3;
    let _missing_player = with_test_world(&world.rts, &world.fields);
    assert_eq!(main_form(form.scope, EE_SCREENS_MF_OP_HAS_PLAYER, 0), Some(0));
    assert_eq!(icon_bar(EE_SCREENS_IB_OP_GROUP_COUNT, 0, 0), Some(-1));
    assert_eq!(upgrade(EE_SCREENS_UP_OP_HAS_GROUP), Some(0));
    assert!(hot_key_units(false, [0.0; 2], &mut keep).is_empty());
    // SAFETY: the test's group
    ee_sim::units::group_obj::free_detached(group);
    ee_sim::world::game_hooks::with_world_mut(|w| {
        w.player_mut(me_id).unwrap().objects.upgrades.clear();
        w.units_mut().remove(cargo_id);
        w.units_mut().remove(container_id);
    });
    // Nested callbacks may have removed the picked object while the action
    // remains live. The old ID must not be converted into a replacement handle.
    form.o.mPicked = Some(cargo_id);
    {
        use crate::screens::mouse_modes::{EE_SCREENS_MF_OP_MD_UNIT, EE_SCREENS_MF_UNIT_ID};
        assert_eq!(mouse_mode(&form, EE_SCREENS_MF_OP_MD_UNIT, EE_SCREENS_MF_UNIT_ID), Some(0));
    }
    ee_sim::world::game_hooks::with_world_mut(|w| w.remove_upgrade(stats_handle)).unwrap();
    assert!(status_box_view(c, true, true) == EeScreensHudUnit::default());
    drop(selection);
}
