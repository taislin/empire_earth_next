//! Game effects for network messages, invoked between simulation reads.
use ee_sim::netmsg::bodies::*;

use super::message::*;
use super::{pobj, P};
use crate::app::game_options::EeAppOptionsFields;

/// Borrow only the live role's fast-selection IDs. The edit must not re-enter the session table.
fn with_selection_ids<R>(edit: impl FnOnce(u8, &mut [u8; 16]) -> R) -> R {
    let server = super::net::global().is_server();
    let comms = super::globals::get!(gCommunications) as P;
    if server {
        super::session_objs::with_server_tail(comms, |t| edit(t.mFastSelectionID, &mut t.mFastSelection))
    } else {
        super::session_objs::with_client_tail(comms, |t| edit(t.mFastSelectionID, &mut t.mFastSelection))
    }
}

/// Option `which` of the lobby's game options set from the message's value (2 the map type,
/// the message's string).
fn option(o: &mut EeAppOptionsFields, which: i64, v: i64) -> bool {
    match which {
        0 => o.mLoadType = v as u32,
        1 => o.mMapSize = v as u32,
        3 => o.mResources = v as u32,
        4 => o.mEpochStart = v as i32,
        5 => o.mEpochEnd = v as i32,
        6 => o.mUnitLimit = v as u32,
        7 => o.mWondersForVictory = v as u32,
        8 => o.mVariant = v as u32,
        9 => o.mDifficulty = v as u32,
        10 => o.mGameSpeed = v as u32,
        11 => o.mRecordGames = v != 0,
        12 => o.mAllowCustomCivs = v != 0,
        13 => o.mRevealMap = v != 0,
        14 => o.mLockTeams = v != 0,
        15 => o.mLockSpeed = v != 0,
        16 => o.mCheatCodes = v != 0,
        17 => o.mVictory = v != 0,
        _ => return false,
    }
    true
}

pub struct Network<'a> {
    pub(super) owner: &'a dyn ee_sim::world::game_hooks::GameWorld,
    pub(super) shared: &'a ee_sim::world::game_hooks::SharedWorld,
}
impl MsgHost for Network<'_> {
    type Server = P;
    fn decision(&mut self, kind: ee_sim::netmsg::decisions::DecisionKind, values: &[i64]) {
        ee_sim::netmsg::decisions::capture_decision(&self.shared.recording, kind, values);
    }
    fn loading_server(&mut self) -> P {
        super::globals::get!(gCommunications) as P
    }
    fn with_replies<R>(&mut self, server: P, edit: impl FnOnce(&mut LoadingReplies) -> R) -> Option<R> {
        super::session_objs::with_replies(server, edit)
    }

    fn executing_selection(&mut self) -> bool {
        let comms = super::net::global();
        let object = super::globals::get!(gCommunications) as P;
        (comms.is_client() && super::session_objs::with_client_tail(object, |t| t.mIsExecutingSelection))
            || (comms.server != 0 && super::session_objs::with_server_tail(object, |t| t.mIsExecutingSelection))
    }
    fn is_server(&mut self) -> bool {
        super::net::global().server != 0
    }
    fn is_playback(&mut self) -> bool {
        use ee_net::net::{ffi_client as cl, ffi_server as sv};
        let comms = super::net::global();
        let playing = 3;
        (comms.is_client() && cl::ee_net_cl_record_playback_mode(comms.client) == playing)
            || (comms.server != 0 && sv::ee_net_sv_record_playback_mode(comms.server) == playing)
    }
    fn collision_mode(&mut self) -> i32 {
        super::globals::get!(gCollisionSphereMode)
    }
    fn loaded_humans(&mut self) -> i16 {
        let object = super::globals::get!(gCommunications) as P;
        i16::from(self.humans()) - i16::from(super::session_objs::with_server_tail(object, |t| t.mNumDroppedLoaders))
    }
    fn load_responses(&mut self) -> u8 {
        super::session_objs::with_server_tail(super::globals::get!(gCommunications) as P, |t| t.mNumLoadResponses)
    }
    fn humans(&mut self) -> u8 {
        super::net::global().get(ee_net::net::ffi_comms::EeNetCommsField::NumHumanPlayers) as u8
    }
    fn sender(&mut self, message: u64) -> u64 {
        player_by_slot(i64::from(crate::lle::nemsg::originating_slot(message as P))) as u64
    }
    fn player(&mut self, index: i64) -> u64 {
        crate::gamecpp::records::g_player(index as usize) as u64
    }
    fn current(&mut self) -> u64 {
        crate::gamecpp::gameops_direct::world_current_player(0, &[], &[]) as u64
    }
    fn group(&mut self, player: u64) -> u64 {
        pobj(player as P).mActiveGroup.raw() as u64
    }
    fn saved_group(&mut self, player: u64, index: i64) -> u64 {
        super::msg_direct::saved_group(player as P, index) as u64
    }
    fn group_add(&mut self, handle: u64, unit: u64) {
        ee_sim::units::group_obj::add(
            &mut ee_sim::units::group_host::GameGroups::for_owner(self.owner),
            group(handle as P),
            unit,
        );
    }
    fn group_clear(&mut self, handle: u64) {
        ee_sim::units::group_obj::clear(
            &mut ee_sim::units::group_host::GameGroups::for_owner(self.owner),
            group(handle as P),
        );
    }
    fn kill(&mut self, unit: u64) {
        crate::gamecpp::gameops_direct::un_kill(unit as P, &[1, 0, 0], &[]);
    }
    fn can_delete(&mut self, unit: u64) -> bool {
        ee_sim::units::cu_world::can_delete(&mut ee_sim::units::cu_body::game::Game::default(), unit)
    }
    fn as_complex(&mut self, unit: u64) -> u64 {
        crate::gamecpp::gameops_direct::un_cast_complex(unit as P, &[], &[]) as u64
    }
    fn chat_text(&mut self, text: ChatText, unless_empty: bool) {
        msg_chat_text(text, unless_empty);
    }
    fn sound(&mut self, sound: MessageSound) {
        msg_sound(sound);
    }
    fn game_message(&mut self, message: u64, body: GameMessage) {
        msg_body(self.owner, body, message as P, self.shared);
    }
    fn select_list(&mut self, player: u64, how: SelectionList, ids: &[i32]) {
        msg_select_list(self.owner, player as P, how, ids);
    }
    fn select(&mut self, player: u64, how: SingleSelection, id: i64) {
        msg_select(self.owner, player as P, how, id);
    }
    fn resource(&mut self, player: u64, change: ResourceChange, resource: i64, amount: i64) {
        msg_resource(player as P, change, resource, amount);
    }
    fn disband(&mut self, player: u64, unit: u64, fraction: f32) {
        msg_disband(player as P, unit as P, fraction, self.shared);
    }
    fn delete_refund(&mut self, unit: u64) {
        msg_delete_refund(unit as P);
    }
    fn unit_command(&mut self, unit: u64, command: UnitCommand) {
        msg_unit_act(command, unit as P);
    }
    fn player_command(&mut self, player: u64, command: PlayerCommand) {
        msg_player_act(self.owner, command, player as P, &self.shared.recording);
    }
    fn world_command(&mut self, message: u64, command: WorldCommand) {
        msg_world_act(message as P, command, self.shared, self.owner);
    }
    fn option(&mut self, message: u64, key: i64, value: i64) {
        if key == 2 {
            let map_type = super::records::lobby_options_ptr() + super::global_objects::OPT_MAP_TYPE;
            super::wstr::assign(map_type, &super::mrecord::string(message as P));
        } else {
            option(super::records::lobby_options(), key, value);
        }
    }
    fn lock_selection(&mut self, lock: bool) {
        super::msg_direct::fast_selection_lock(lock);
    }
    fn mark_local_selection(&mut self, local: bool) {
        ee_sim::units::player_body::game::mark_local_selection(local);
    }
    fn selection_id(&mut self) -> u8 {
        with_selection_ids(|current, _| current)
    }
    fn last_selection_id(&mut self, player: u64) -> u8 {
        let index = prts(player as P).mPlayerID as u8 as usize;
        with_selection_ids(|_, ids| ids[index])
    }
    fn set_last_selection_id(&mut self, player: u64, id: u8) {
        let index = prts(player as P).mPlayerID as u8 as usize;
        with_selection_ids(|_, ids| ids[index] = id);
    }
    fn copy_selection(&mut self, player: u64) {
        copy_local_selection(self.owner, player as P);
    }
    fn reset_selection(&mut self, player: u64) {
        reset_local_selection(self.owner, player as P);
    }
    fn disable_jit(&mut self, player: u64) {
        disable_player_jit(player as P);
    }
    fn can_place(&mut self, player: u64, kind: i64, at: [i64; 2], tile: [i64; 2]) -> bool {
        if crate::gamecpp::gameops_direct::map_tile(0, &tile, &[]) == 0 {
            return false;
        }
        let free_camera = self.shared.camera.free();
        ee_sim::units::uu_adapt::ee_units_uu_can_place_at(
            free_camera,
            player,
            kind as i32,
            [at[0] as f32, at[1] as f32, 0.0],
            tile[0] as i32,
            tile[1] as i32,
            false,
            0,
        )
    }
    fn order(&mut self, player: u64, group: u64, order: Order) -> OrderResult {
        unit_order(
            self.owner,
            player,
            group,
            order,
            super::unit_ai_host::apply_unit_action,
            super::message::group_marker,
        )
    }
}
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_options_are_set_as_the_cpp_set_them() {
        let mut o = EeAppOptionsFields::default();
        assert!(option(&mut o, 4, -1));
        assert_eq!(o.mEpochStart, -1);
        assert!(option(&mut o, 13, 5));
        assert!(o.mRevealMap);
        assert!(option(&mut o, 0, 2));
        assert_eq!(o.mLoadType, 2);
        assert!(!option(&mut o, 2, 1));
        assert!(!option(&mut o, 18, 1));
    }
}
