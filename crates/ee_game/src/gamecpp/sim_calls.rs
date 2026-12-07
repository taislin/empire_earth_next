//! The game core's direct calls of other crates' C exports whose Rust modules are not visible from here (ee_sim's
//! `game` submodules), and the one-line bodies that were Empire Earth.cpp's host cases (game core round 27: the
//! cases went, the Rust callers call these).

use std::ffi::c_void;

use super::P;

/// cbindgen:ignore
mod sys {
    pub(crate) use ee_sim::units::u12a_small::game::ee_units_cu_tiny;
    pub(crate) use ee_ui::bgtableobj::ee_ui_initialize;

    pub(crate) use ee_sim::units::uc_class::game::ee_units_uc_class;
    pub(crate) use ee_sim::units::uc_rest::game::call as uc_rest_call;
    pub(crate) use ee_sim::units::uck_dispatch::game::ee_units_uck_dispatch;
    pub(crate) use ee_sim::units::unit_calls::game::ee_units_unit_call;
    pub(crate) use ee_sim::units::uu_cloak::game::ee_units_ck_body;
}

/// `ee_units_cu_tiny(EE_UNITS_CU_T_DO_SET_POOL_SIZE, NULL, NULL, units, goals, 0, 0, 0)`
pub fn cu_set_pool_size(units: i64, goals: i64) {
    use ee_sim::units::u12a_small::EE_UNITS_CU_T_DO_SET_POOL_SIZE as OP;
    // SAFETY: the units' pool (main thread)
    sys::ee_units_cu_tiny(OP, std::ptr::null_mut(), std::ptr::null(), units, goals, 0.0, 0.0, 0.0);
}

/// `ee_units_cu_tiny(EE_UNITS_CU_T_DO_RELEASE_POOL, ...)`
pub fn cu_release_pool() {
    use ee_sim::units::u12a_small::EE_UNITS_CU_T_DO_RELEASE_POOL as OP;
    // SAFETY: as cu_set_pool_size
    sys::ee_units_cu_tiny(OP, std::ptr::null_mut(), std::ptr::null(), 0, 0, 0.0, 0.0, 0.0);
}

/// `EEUnitClass::CreateUnitClasses()`
pub fn create_unit_classes() {
    use ee_sim::units::uc_class::EE_UNITS_UC_DO_CREATE_UNIT_CLASSES as OP;
    // SAFETY: the db tables loaded (main thread)
    sys::ee_units_uc_class(OP, std::ptr::null_mut(), std::ptr::null_mut(), 0, std::ptr::null_mut());
}

/// `EEUnitClass::ReleaseUnitClasses()`
pub fn release_unit_classes() {
    use ee_sim::units::uc_rest::EE_UNITS_UC_DO_R_RELEASE_CLASSES as OP;
    // SAFETY: the classes made (main thread)
    sys::uc_rest_call(OP, (0, 0), (0, 0, 0));
}

/// `ee_units_unit_call(what, unit, a, 0, 0, 0)` (the unit's once-virtual calls: LoadMedia, SightOnHere, ...)
pub fn unit_call(what: i32, unit: P, a: i64) {
    // SAFETY: a live unit
    sys::ee_units_unit_call(what, unit as *mut c_void, a, 0, 0, 0);
}

/// `ee_units_uck_dispatch(row, class, NULL, unit, 0, 0, NULL)` (AddToTile, AddToRegion)
pub fn class_dispatch(row: usize, class: P, unit: P) {
    // SAFETY: a live class and unit
    unsafe {
        sys::ee_units_uck_dispatch(
            row,
            class as *mut c_void,
            std::ptr::null_mut(),
            unit as u64,
            0,
            0,
            std::ptr::null_mut(),
        )
    };
}

/// `ee_units_cu_tiny(EE_UNITS_CU_T_DO_SET_SCALED_MODEL, complex, model, ...)`
pub fn cu_set_scaled_model(complex: P, model: P) {
    use ee_sim::units::u12a_small::EE_UNITS_CU_T_DO_SET_SCALED_MODEL as OP;
    // SAFETY: a live complex unit and model
    sys::ee_units_cu_tiny(OP, complex as *mut c_void, model as *const c_void, 0, 0, 0.0, 0.0, 0.0);
}

/// `ee_units_ck_body(EE_UNITS_CK_DO_TRANSLUCENT, complex, opacity, own, 0)` (the unit's translucency)
pub fn ck_translucent(complex: P, opacity: u64, own: bool) -> i64 {
    // SAFETY: a live complex unit; `opacity` the caller's out value
    {
        sys::ee_units_ck_body(
            ee_sim::units::uu_cloak::EE_UNITS_CK_DO_TRANSLUCENT,
            complex as u64,
            opacity,
            own as i64,
            0,
        )
    }
}

/// `ee_units_uck_dispatch(row, class, NULL, 0, 0, 0, NULL)` (IsPickable)
pub fn class_ask(row: usize, class: P) -> i64 {
    // SAFETY: a live class
    unsafe {
        sys::ee_units_uck_dispatch(row, class as *mut c_void, std::ptr::null_mut(), 0, 0, 0, std::ptr::null_mut())
    }
}

/// `ee_units_group_len(group)`
pub fn group_len(group: P) -> u64 {
    // SAFETY: a live group (an EEGroup is its record)
    ee_sim::units::group_host::ee_units_group_len(group as *mut _) as u64
}

/// `ee_units_group_contains(player->mSelectedGroup, complex)`
pub fn selected_contains(player: P, complex: P) -> bool {
    // SAFETY: a live player's objects
    let group = unsafe { (*ee_sim::units::player_objects::objects_of(player as u64)).mSelectedGroup };
    // SAFETY: the player's live group
    ee_sim::units::group_host::ee_units_group_contains(group.cast(), complex as *mut c_void)
}

/// `ee_gamecpp_picker_reset(&gUnitPicker)`
pub fn picker_reset() {
    super::picker::ee_gamecpp_picker_reset(super::picker::unit_picker() as *mut c_void);
}

/// `ee_won_wonnet_call(gWonNet, call, 0, 0, 0)` (gWonNet is the Rust object)
pub fn won_call(call: ee_won_lobby::wonnet::EeWonNetCall) {
    let won = super::globals::get!(gWonNet);
    // SAFETY: the live WON front end (the callers checked it, or it is set while a lobby runs)
    unsafe { ee_won_lobby::wonnet::ee_won_wonnet_call(won as *const _, call, 0, 0, 0) };
}

/// `ee_screens_aem_clear(&gAEManager)` (`effects` false) or `ee_screens_aem_clear_effects(&gAEManager)` (true)
pub fn ae_clear(effects: bool) {
    let m = std::ptr::addr_of!(super::global_objects::gAEManager) as usize;
    #[cfg(not(test))]
    if effects {
        crate::screens::area_effect_ffi::ee_screens_aem_clear_effects(m)
    } else {
        crate::screens::area_effect_ffi::ee_screens_aem_clear(m)
    }
    #[cfg(test)]
    panic!("no area effects in the tests ({m}, {effects})")
}

/// `ee_rts_unit_link(unit, after)`: the unit chained after `after` (rts units.rs)
pub fn unit_link(unit: P, after: P) {
    #[cfg(not(test))]
    crate::rts::units::ffi::ee_rts_unit_link(unit as *mut c_void, after as *mut c_void);
    #[cfg(test)]
    panic!("no units in the tests ({unit}, {after})")
}

/// `UIInitialize()` (ee_ui's).
pub fn ui_initialize() -> i64 {
    sys::ee_ui_initialize() as i64
}

/// `ee_gamecpp_state_clear(&gGameState)`
pub fn game_state_clear() {
    super::state::ee_gamecpp_state_clear(super::global_objects::gGameState.as_mut_ptr().cast::<c_void>());
}
