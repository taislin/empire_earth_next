//! The game messages' factory and the box selection's record (were EEMessage.cpp's `EEMessage::BuildEEMessage`,
//! `EENewSelectUnits`, `EESelectUnitsIDs`): the received buffer's record by its type byte, the local player's picked
//! units compressed into a new selection record (ee_sim netmsg units.rs), a selection's ids decoded, and the farm
//! sorts' orders (EETileDistanceLess's and EEFarmDistanceGreater's over complex units). Each C++ call
//! or member is a one-statement case of EEMessage.cpp's `EECore11OpC4` ([`super::EeGameCpp`]'s `C11Msg` ops).

use std::ffi::c_void;

use ee_sim::netmsg::ffi::{ee_netmsg_class_of_type, ee_netmsg_compress_units, ee_netmsg_decompress_units};
use ee_sim::netmsg::records::ee_netmsg_record_class;

use super::P;

/// The capacity of a selection's decoded ids (the C++'s `int32_t theIDs[0x100]`).
const SELECT_IDS: usize = 0x100;

/// Whether the factory builds a record for a type: a record type of a game class (not EEMEndCinematic's 0x9d).
pub fn builds_record(record_class: u32, message_class: u32) -> bool {
    record_class != u32::MAX && message_class != u32::MAX
}

/// The ids of a selection's compact buffer (at most 256).
fn select_ids(data: &[u8]) -> Vec<i32> {
    let mut buffer = [0u8; 0x100];
    let n_in = data.len().min(0x100);
    buffer[..n_in].copy_from_slice(&data[..n_in]);
    let mut ids = [0i32; SELECT_IDS];
    let n = ee_netmsg_decompress_units(&buffer, data.len() as u8, &mut ids);
    ids[..n.min(SELECT_IDS)].to_vec()
}

/// `ESVERIFY_AT(expression, line)`'s failure, at the file it was EEMessage.cpp's.
fn verify(line: u32, expression: &std::ffi::CStr) {
    ee_base::error::verify_bytes(b"C:\\EEX\\Empire Earth\\Communications\\EEMessage.cpp", line, expression.to_bytes());
}

/// Build a game message and capture the original bytes during replay tracing.
pub fn ee_gamecpp_msg_build(memory: &[u8]) -> P {
    let Some(&kind) = memory.get(1) else { return 0 };
    let message = if builds_record(ee_netmsg_record_class(kind), ee_netmsg_class_of_type(kind)) {
        super::mrecord::new_record_from(memory)
    } else {
        verify(1275, c"\"Undefined message type\" == NULL");
        0
    };
    super::msg_capture::ee_gamecpp_msgcap_import(message, memory);
    message
}

/// EENewSelectUnits: the local player's units of a type in the rectangle picked and stored compressed (the count,
/// the blob), the rectangle and the type beside (members 3 and 4, off the wire); the UI fixture's hook sees the ids.
pub fn ee_gamecpp_msg_select_units(rectangle: ee_base::math::types::GeRectangle, unit_type: i32, kind: u8) -> P {
    let current = super::records::world_current_player(super::records::g_world());
    // the local player's units of the type (only the low 32 (24) bits of an id count)
    let ids = super::picker::pick_ids(&rectangle, false, current as *mut c_void, unit_type);
    let owner = super::message::prts(crate::gamecpp::gameops_direct::world_current_player(0, &[], &[]) as usize)
        .mPlayerID as u32;
    let mut buffer = [0u8; 0x100];
    let size = ee_netmsg_compress_units(&ids, owner, &mut buffer);
    // the list's size, 0, 0, the unit type (the C++'s `(unsigned char)`, `(long)`)
    let values = [size as u8 as i64, 0, 0, unit_type as i32 as i64].map(super::mrecord::EeGamecppMrValue::integer);
    let message = super::mrecord::new_record(kind as u8, &values);
    super::mrecord::list_assign_slice(message, &buffer[..usize::from(size)]);
    // MSG->Set<GERectangle>(3, rectangle): the type's off-the-wire member 3 (four floats)
    super::mrecord::set_rectangle(message, rectangle);
    if crate::fixture::boxsel::LASSO_ON.load(std::sync::atomic::Ordering::SeqCst) {
        // TEST ONLY: the UI fixture's box selection (the message's list, as EESelectUnitsIDs decodes it)
        let ids: Vec<i64> = select_ids(&buffer[..usize::from(size)]).into_iter().map(i64::from).collect();
        crate::fixture::boxsel::lasso(&ids);
    }
    message
}

/// EESelectUnitsIDs: a box selection's compact buffer (the live record `m`'s list) decoded into unit ids.
pub(super) fn selection_ids(m: P) -> Vec<i32> {
    super::mrecord::with_list(m, |bytes| select_ids(&bytes[..bytes.len() as u8 as usize]))
}

// (the farms' sort key and order: ee_sim units uh_body.rs, units round 22)

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_game_record_type_is_built() {
        assert!(builds_record(1, 2));
        assert!(!builds_record(u32::MAX, 2));
        assert!(!builds_record(1, u32::MAX));
    }

    #[test]
    fn the_ids_round_trip_through_the_compact_buffer() {
        let ids = [0x0102_0304u32 & 0xff_ffff, 0x0102_0305 & 0xff_ffff, 0x0102_0400 & 0xff_ffff];
        let mut buffer = [0u8; 0x100];
        let size = ee_netmsg_compress_units(&ids, 2, &mut buffer);
        let back = select_ids(&buffer[..size as usize]);
        assert_eq!(back.len(), 3);
        assert!(back.iter().zip(&ids).all(|(&b, &i)| b as u32 & 0xff_ffff == i));
        assert!(select_ids(&[]).is_empty());
    }
}
