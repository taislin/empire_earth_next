//! The game messages' host (was EEMessage.cpp's `EENetMsgHost`): what ee_sim's message bodies (netmsg bodies.rs,
//! `EE_NETMSG_OP_*`) ask of the world, the units, the players and the options. Each C++ member or call is a
//! one-statement case of EEMessage.cpp's `EECore11OpC4` (the `C11Nm` ops, `p` the host's call); the bodies' compound
//! answers are gamecpp message.rs's (called here directly).

use ee_sim::netmsg::bodies::*;
use ee_sim::netmsg::decisions::ee_netmsg_capture_decision;

use super::message::*;
use super::{pobj, P};
use crate::app::game_options::EeAppOptionsFields;

/// A unit's fact (`EE_NETMSG_UNIT_*`) its class or the engine answers (`set` the unit set's index); None for another.
fn unit_call_fact(which: i64, u: P, set: i64) -> Option<i64> {
    let class = crate::gamecpp::records::unit_class(u);
    Some(match which {
        EE_NETMSG_UNIT_LAND_BUILDING => crate::gamecpp::gameops_direct::uc_is_land_building(class, &[], &[]),
        EE_NETMSG_UNIT_AS_COMPLEX => crate::gamecpp::gameops_direct::un_cast_complex(u, &[], &[]),
        // gUnitSetManager.GetSet(set)->Contains(the unit's type)
        EE_NETMSG_UNIT_IN_SET => {
            ee_sim::app::unit_sets::ee_unit_sets_contains(set as usize, ucf(class).mUnitType as u32) as i64
        }
        _ => return None,
    })
}

/// The world's facts about `gCommunications` (its engine handles and plain tails): None for the others.
fn net_fact(which: i64) -> Option<i64> {
    use ee_net::net::{ffi_client as cl, ffi_server as sv};
    let comms = super::net::global();
    let object = super::globals::get!(gCommunications) as P;
    let server = comms.server != 0;
    let playing = 3; // kRecordModePlaying
    Some(match which {
        EE_NETMSG_WORLD_EXECUTING_SELECTION => {
            ((comms.is_client() && super::session_objs::with_client_tail(object, |t| t.mIsExecutingSelection))
                || (server && super::session_objs::with_server_tail(object, |t| t.mIsExecutingSelection)))
                as i64
        }
        EE_NETMSG_WORLD_IS_SERVER => server as i64,
        EE_NETMSG_WORLD_HAS_COMMUNICATIONS => super::net::present() as i64,
        EE_NETMSG_WORLD_LOCAL_SEND_SLOT => {
            if comms.is_client() {
                cl::ee_net_cl_my_send_to_slot(comms.client) as i64
            } else {
                0xfe
            }
        }
        EE_NETMSG_WORLD_PLAYBACK => {
            ((comms.is_client() && cl::ee_net_cl_record_playback_mode(comms.client) == playing)
                || (server && sv::ee_net_sv_record_playback_mode(comms.server) == playing)) as i64
        }
        EE_NETMSG_WORLD_LOADED_HUMANS => {
            humans(comms) - super::session_objs::with_server_tail(object, |t| t.mNumDroppedLoaders) as i64
        }
        EE_NETMSG_WORLD_LOAD_RESPONSES => super::session_objs::with_server_tail(object, |t| t.mNumLoadResponses) as i64,
        EE_NETMSG_WORLD_HUMANS => humans(comms),
        _ => return None,
    })
}

/// `GetNumHumanPlayers`.
fn humans(comms: super::net::Net) -> i64 {
    comms.get(ee_net::net::ffi_comms::EeNetCommsField::NumHumanPlayers) as u8 as i64
}

/// Option `which` of the lobby's game options set from the message's value (`EE_NETMSG_OP_OPTION`; 2 the map type,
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

/// The host ee_sim's bodies call (`EeNetMsgHostFn`).
///
/// # Safety
/// `c`'s object pointers are the world's live objects.
pub fn netmsg_host(op: u32, c: &mut EeNetMsgCall, ids: &[i32]) -> i64 {
    let (m, a, b) = (c.message as P, c.a as P, c.b as P);
    let i = c.i;
    match op {
        EE_NETMSG_OP_SENDER => player_by_slot(i64::from(crate::lle::nemsg::originating_slot(m))) as i64,
        EE_NETMSG_OP_PLAYER => crate::gamecpp::records::g_player(i[0] as usize) as i64,
        EE_NETMSG_OP_CURRENT => crate::gamecpp::gameops_direct::world_current_player(0, &[], &[]),
        // `static_cast<EEGroup*>(mActiveGroup)`: the group base at offset 0 (EEWorldLayout.cpp checks it)
        EE_NETMSG_OP_GROUP => pobj(a).mActiveGroup.raw() as i64,
        EE_NETMSG_OP_SAVED_GROUP => super::msg_direct::saved_group(a, i[0]) as i64,
        EE_NETMSG_OP_GROUP_COUNT => group_len(a) as i64,
        EE_NETMSG_OP_GROUP_UNIT => group_unit(a, i[0] as i32) as i64,
        EE_NETMSG_OP_GROUP_FIRST => group_unit(a, 0) as i64,
        EE_NETMSG_OP_GROUP_CONTAINS => group_contains(a, b) as i64,
        EE_NETMSG_OP_UNIT => crate::gamecpp::gameops_direct::world_unit(0, &[i[0]], &[]),
        EE_NETMSG_OP_GROUP_ADD => {
            group_do(a, 0, b);
            0
        }
        EE_NETMSG_OP_GROUP_CLEAR => {
            group_do(a, 2, 0);
            0
        }
        EE_NETMSG_OP_KILL => {
            crate::gamecpp::gameops_direct::un_kill(b, &[i[0], 0, 0], &[]);
            0
        }
        EE_NETMSG_OP_UNIT_FACT if i[0] == EE_NETMSG_UNIT_CAN_DELETE => {
            (cu(ee_sim::units::cu_world::EE_UNITS_CU_DO_CAN_DELETE, b, 0) != 0) as i64
        }
        EE_NETMSG_OP_UNIT_FACT => unit_call_fact(i[0], b, i[1]).unwrap_or(0),
        EE_NETMSG_OP_WORLD_FACT => match i[0] {
            EE_NETMSG_WORLD_COLLISION_SPHERE_MODE => super::globals::get!(gCollisionSphereMode) as i64,
            EE_NETMSG_WORLD_STRING_LENGTH => ee_base::plat_core::utf8::char_len(&super::mrecord::string(m)) as i64,
            _ => net_fact(i[0]).unwrap_or(0),
        },
        EE_NETMSG_OP_DECISION => {
            let count = (i[1] as usize).min(c.i.len().saturating_sub(2));
            ee_netmsg_capture_decision(i[0] as u32, &c.i[2..2 + count]);
            0
        }
        EE_NETMSG_OP_CHAT_TEXT => {
            msg_chat_text(i[0], i[1], i[2]);
            0
        }
        EE_NETMSG_OP_SOUND => {
            msg_sound(i[0]);
            0
        }
        EE_NETMSG_OP_BODY => {
            msg_body(i[0], m);
            0
        }
        EE_NETMSG_OP_SELECT_LIST => {
            msg_select_list(a, i[0], ids);
            0
        }
        EE_NETMSG_OP_SELECT => {
            msg_select(a, i[0], i[1]);
            0
        }
        EE_NETMSG_OP_RESOURCE => {
            msg_resource(a, i[0], i[1], i[2], i[3]);
            0
        }
        EE_NETMSG_OP_DISBAND => {
            msg_disband(a, b, c.f[0]);
            0
        }
        EE_NETMSG_OP_DELETE_REFUND => {
            msg_delete_refund(b);
            0
        }
        EE_NETMSG_OP_UNIT_ACT => {
            msg_unit_act(&c.i, a, b);
            0
        }
        EE_NETMSG_OP_PLAYER_ACT => {
            msg_player_act(&c.i, a);
            0
        }
        EE_NETMSG_OP_WORLD_ACT => {
            msg_world_act(m, &c.i, &c.f, a, b);
            0
        }
        EE_NETMSG_OP_OPTION => {
            if i[0] == 2 {
                // gWorld.mLobbyOptions.mMapType = the message's string
                let map_type = super::records::lobby_options_ptr() + super::global_objects::OPT_MAP_TYPE;
                super::wstr::assign(map_type, &super::mrecord::string(m));
            } else {
                option(super::records::lobby_options(), i[0], i[1]);
            }
            0
        }
        EE_NETMSG_OP_SELECTION => msg_selection(&c.i, a),
        EE_NETMSG_OP_CAN_PLACE => msg_can_place(a, i[0], i[1], i[2], i[3], i[4]) as i64,
        _ => 0,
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
