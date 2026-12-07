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
///
/// # Safety
/// `data` holds `size` bytes (NULL when 0).
unsafe fn select_ids(data: *const u8, size: usize) -> Vec<i32> {
    let mut buffer = [0u8; 0x100];
    if size != 0 {
        std::ptr::copy_nonoverlapping(data, buffer.as_mut_ptr(), size.min(0x100));
    }
    let mut ids = [0i32; SELECT_IDS];
    let n = ee_netmsg_decompress_units(&buffer, size as u8, &mut ids);
    ids[..n.min(SELECT_IDS)].to_vec()
}

/// `ESVERIFY_AT(expression, line)`'s failure, at the file it was EEMessage.cpp's.
fn verify(line: u32, expression: &std::ffi::CStr) {
    ee_base::error::verify_bytes(b"C:\\EEX\\Empire Earth\\Communications\\EEMessage.cpp", line, expression.to_bytes());
}

/// EEMessage::BuildEEMessage: the game message object of a received buffer from its type byte (a record; NULL and
/// an assert for an unknown type), then the capture's NMIM record (TEST ONLY).
///
/// # Safety
/// `memory` is a received message buffer (its type at byte 1).
pub unsafe fn ee_gamecpp_msg_build(memory: *mut c_void) -> *mut c_void {
    let m = memory as P;
    let kind = *(memory as *const u8).add(1);
    if m == 0 {
        verify(841, c"p != 0");
    }
    let message = if builds_record(ee_netmsg_record_class(kind), ee_netmsg_class_of_type(kind)) {
        super::mrecord::new_record_from(memory as *mut u8)
    } else {
        verify(1275, c"\"Undefined message type\" == NULL");
        0
    };
    // TEST ONLY: NMIM
    super::msg_capture::ee_gamecpp_msgcap_import(message as *mut c_void, memory as *const u8);
    message as *mut c_void
}

/// EENewSelectUnits: the local player's units of a type in the rectangle picked and stored compressed (the count,
/// the blob), the rectangle and the type beside (members 3 and 4, off the wire); the UI fixture's hook sees the ids.
///
/// # Safety
/// `rectangle` is a live GERectangle.
pub unsafe fn ee_gamecpp_msg_select_units(rectangle: *const c_void, unit_type: i32, kind: u8) -> *mut c_void {
    let current = super::records::world_current_player(super::records::g_world());
    // the local player's units of the type (only the low 32 (24) bits of an id count)
    // SAFETY: the caller's rectangle, the live picker and player
    let ids = unsafe {
        super::picker::pick_ids(super::picker::unit_picker(), rectangle, false, current as *mut c_void, unit_type)
    };
    let owner = super::message::prts(crate::gamecpp::gameops_direct::world_current_player(0, &[], &[]) as usize)
        .mPlayerID as u32;
    let mut buffer = [0u8; 0x100];
    let size = ee_netmsg_compress_units(&ids, owner, &mut buffer);
    // the list's size, 0, 0, the unit type (the C++'s `(unsigned char)`, `(long)`)
    let values = [size as u8 as i64, 0, 0, unit_type as i32 as i64].map(super::mrecord::EeGamecppMrValue::integer);
    let message = super::mrecord::new_record(kind as u8, &values);
    // SAFETY: the new record; the buffer's `size` bytes
    super::mrecord::list_assign_slice(message, &buffer[..usize::from(size)]);
    // MSG->Set<GERectangle>(3, rectangle): the type's off-the-wire member 3 (four floats)
    // SAFETY: the record's member and the caller's rectangle
    unsafe {
        std::ptr::copy_nonoverlapping(
            rectangle as *const u8,
            super::mrecord::ee_gamecpp_mrecord_field(message as *const c_void, 3, 16),
            16,
        )
    };
    if crate::fixture::boxsel::LASSO_ON.load(std::sync::atomic::Ordering::SeqCst) {
        // TEST ONLY: the UI fixture's box selection (the message's list, as EESelectUnitsIDs decodes it)
        let ids: Vec<i64> = select_ids(buffer.as_ptr(), size as usize).into_iter().map(i64::from).collect();
        crate::fixture::boxsel::lasso(&ids);
    }
    message as *mut c_void
}

/// EESelectUnitsIDs: a box selection's compact buffer (the live record `m`'s list) decoded into unit ids.
pub(super) fn selection_ids(m: P) -> Vec<i32> {
    let (data, size) = super::mrecord::list_bytes(m);
    let size = size as u8 as usize;
    // SAFETY: the record's list holds `size` bytes
    unsafe { select_ids(data, size) }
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
        let back = unsafe { select_ids(buffer.as_ptr(), size as usize) };
        assert_eq!(back.len(), 3);
        assert!(back.iter().zip(&ids).all(|(&b, &i)| b as u32 & 0xff_ffff == i));
        assert!(unsafe { select_ids(std::ptr::null(), 0) }.is_empty());
    }
}
