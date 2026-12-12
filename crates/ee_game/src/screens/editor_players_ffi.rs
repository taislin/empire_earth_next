//! Live host for the Players tab. The group owns the tab and its model.
use core::ffi::c_void;

use crate::screens::editor_players::{Players, SeplHost};

pub(crate) struct Host;

fn civ_step(op: u32, p: [usize; 3], i: &mut [i32; 4], f: &mut [f32; 4]) -> i32 {
    use crate::screens::{editor_more_direct, editor_sefmx_direct, editor_seunx_direct};
    editor_sefmx_direct::sepx(op, p)
        .or_else(|| editor_seunx_direct::sepx(op, p, i, f))
        .or_else(|| editor_more_direct::sepx(op, p, i))
        .unwrap_or_default()
}

impl SeplHost for Host {
    fn civilizations(&mut self) -> crate::screens::editor_players::civs::Catalog {
        crate::screens::editor_seplx::civ_catalog(&mut civ_step)
    }

    fn civilization(&mut self, player: u32) -> Vec<u8> {
        let mut file = Vec::new();
        crate::screens::editor_world::host(
            crate::screens::editor_players::EE_SCREENS_SEPL_OP_CIV_SELECT,
            &mut [player as i32, 0, 0, 0],
            &mut [0.0; 4],
            |_, _| {
                file = crate::screens::editor_seplx::civ_file(&mut civ_step, player as i32);
                0
            },
        );
        file
    }

    fn apply_civilization(&mut self, player: u32, file: Option<&[u8]>) -> bool {
        crate::screens::editor_world::host(
            crate::screens::editor_players::EE_SCREENS_SEPL_OP_CIV_APPLY,
            &mut [player as i32, 0, 0, 0],
            &mut [0.0; 4],
            |_, _| i32::from(crate::screens::editor_seplx::civ_apply(&mut civ_step, player as i32, file)),
        ) != 0
    }

    fn technology_lists(
        &mut self,
        request: crate::screens::editor_players::tech::Request,
    ) -> crate::screens::editor_players::tech::Lists {
        request.run()
    }

    fn player_changed(&mut self) {
        crate::screens::editor_form_ffi::player_changed();
    }

    fn player_name(&mut self, player: u32) -> Vec<u8> {
        let mut name = Vec::new();
        crate::screens::editor_world::host(
            crate::screens::editor_players::EE_SCREENS_SEPL_OP_NAME_TO_EDIT,
            &mut [player as i32, 0, 0, 0],
            &mut [0.0; 4],
            |_, _| {
                let player = crate::gamecpp::records::g_player(player as usize);
                name = ee_sim::units::player_objects::player_name(player as u64);
                0
            },
        );
        name
    }

    fn set_player_name(&mut self, player: u32, name: &[u8]) {
        crate::screens::editor_world::host(
            crate::screens::editor_players::EE_SCREENS_SEPL_OP_NAME_FROM_EDIT,
            &mut [player as i32, 0, 0, 0],
            &mut [0.0; 4],
            |_, _| {
                let player = crate::gamecpp::records::g_player(player as usize);
                ee_sim::units::player_objects::set_player_name(player as u64, name);
                0
            },
        );
    }

    fn diplomacy_name(&mut self, player: u32) -> String {
        let mut name = String::new();
        crate::screens::editor_world::host(
            crate::screens::editor_players::EE_SCREENS_SEPL_OP_DIPLOMACY_NAME,
            &mut [player as i32, 0, 0, 0],
            &mut [0.0; 4],
            |_, _| {
                let player = crate::gamecpp::records::g_player(player as usize);
                name = String::from_utf8_lossy(&ee_sim::units::player_objects::player_name(player as u64)).into_owned();
                0
            },
        );
        name
    }

    fn op(&mut self, op: u32, p: [usize; 3], i: &mut [i32; 4], f: &mut [f32; 4]) -> i32 {
        let p = p.map(|x| x as *mut c_void);
        unsafe {
            crate::screens::editor_world::host(op, i, f, |i, f| {
                crate::screens::editor_direct::sepl(op, p.as_ptr(), i, f)
            })
        }
    }
}

pub(crate) fn create(form: usize, index: &mut u32) -> std::sync::Arc<Players> {
    let model = crate::screens::editor_form_ffi::building_model(form);
    std::sync::Arc::new(Players::new(&mut Host, index, model))
}
