//! TEST ONLY: the game messages' capture records (was EEMessageCapture.cpp; ee/EEMessageCapture.h;
//! tools/sim_capture.py; docs/RUST_PLAN.md R5b.4). Reads the messages through the cases of EEMessageCapture.cpp's
//! `EECore10OpC3`; writes nothing to the world.
//!
//! - NMIM: every game message the factory builds (EEMessage::BuildEEMessage): its type, ExportSize, the bytes it was
//!   built from, the bytes it exports again, then its members as Import filled them.
//! - NMEX: every game message the physics executes: its type, ExportSize, the bytes it exports, its members; then the
//!   message is built again from those bytes (an NMIM record).
//! - NMSW: the same as NMIM for the sweep's game messages (ee_sim netmsg capture.rs's edge payloads).
//! - NMCU: the box selection's packing (the sweep's items, written whole by the Rust).
//! - NMNE: the engine messages over the sweep's edge payloads, built by NEMessage::BuildNEMessage: the bytes in, the
//!   export, the members as Import filled them (the communications ticks' nested inputs in their order).
//!
//! A record committed while another is open (the NMIM of a message an NMEX or the sweep builds) is written first,
//! as the C++'s were: each record is committed when it is complete.

use std::sync::atomic::{AtomicBool, Ordering};

use ee_base::plat_core::string::PlatMbsLen;
use ee_sim::netmsg::capture::{
    ee_netmsg_capture_sweep, EE_NETMSG_SWEEP_ITEM_ENGINE, EE_NETMSG_SWEEP_ITEM_GAME, EE_NETMSG_SWEEP_NMCU,
};
use ee_sim::netmsg::classes::EE_NETMSG_SELECT_UNITS;
use ee_sim::netmsg::ffi::{
    ee_netmsg_class_of_type, ee_netmsg_field_kind, ee_netmsg_import_fields, EeNetMsgSlot, EE_NETMSG_FIELD_RECORDS,
    EE_NETMSG_FIELD_STRING,
};
use ee_sim::netmsg::ne_records::{
    ee_netmsg_ne_field, ee_netmsg_ne_type, EE_NETMSG_NE_FIELD_INPUTS, EE_NETMSG_NE_FIELD_STRING,
};

use super::calamity_capture::Record;
use super::P;

/// The capture tags (EECaptureTag order: the first letter in the low byte).
const MC_NMSW: u32 = 0x5753_4d4e;
const MC_NMIM: u32 = 0x4d49_4d4e;
const MC_NMEX: u32 = 0x5845_4d4e;
const MC_NMNE: u32 = 0x454e_4d4e;

/// While the sweep builds a game message (its NMIM record is an NMSW).
static SWEEPING: AtomicBool = AtomicBool::new(false);
/// While the engine sweep builds a message (the nested game inputs are in its NMNE record).
static ENGINE_SWEEP: AtomicBool = AtomicBool::new(false);

fn active() -> bool {
    ee_sim::app::capture::ee_app_capture_active()
}

/// `count` bytes at `data` (none when empty).
fn bytes(r: &mut Record, data: *const u8, count: usize) {
    if count > 0 {
        // SAFETY: the C++'s bytes, read before its next call
        r.bytes(super::slice_from_raw(data, count));
    }
}

/// A UWideString: its bytes' length, the bytes, its length in characters.
fn wide(r: &mut Record, string: P) {
    let w = super::wstr::obj(string);
    let b = w.bytes();
    r.u32(b.len() as u32);
    r.bytes(b);
    r.u32(w.length());
}

/// The message's ExportMessage bytes as their length and the bytes (an empty export: the length only).
fn exported_bytes(r: &mut Record, m: P) -> Vec<u8> {
    let mut data: *mut u8 = std::ptr::null_mut();
    let mut size: u32 = 0;
    // SAFETY: the outs above
    crate::lle::nemsg::export(m, &mut data, &mut size);
    r.u32(size as u32);
    let mut copy = Vec::new();
    if !data.is_null() {
        // SAFETY: the export's new[] bytes, freed after the copy
        copy = super::slice_from_raw(data, size as usize).to_vec();
        r.bytes(&copy);
        crate::lle::nemsg::bytes_delete(data);
    }
    copy
}

/// The message's members as Import filled them (0xffffffff for a type the factory does not build), and a box
/// selection's unit ids.
fn members(r: &mut Record, m: P) {
    let message_type = crate::lle::nemsg::message_type(m);
    r.u32(message_type as u32);
    r.u32(u32::from(crate::lle::nemsg::for_specific_slot(m)));
    r.u32(u32::from(crate::lle::nemsg::originating_slot(m)));
    if !crate::lle::nemsg::is_game(m) || ee_netmsg_class_of_type(message_type) == u32::MAX {
        r.u32(u32::MAX);
        return;
    }
    let mut slots = [EeNetMsgSlot { data: std::ptr::null_mut(), size: 0, count: 0, offset: 0 }; 32];
    let (class, _) = super::mrecord::fill_slots(m, &mut slots);
    for i in 0..ee_netmsg_import_fields(class) {
        let slot = slots[4 + i as usize];
        match ee_netmsg_field_kind(class, i) {
            EE_NETMSG_FIELD_STRING => {
                r.u32(slot.size);
                bytes(r, slot.data, slot.size as usize);
                r.u32(exec_mc(McCmd::MbsLen(slot.data)) as u32);
            }
            EE_NETMSG_FIELD_RECORDS => {
                r.u32(slot.count);
                bytes(r, slot.data, (slot.count * slot.size) as usize);
            }
            _ => bytes(r, slot.data, slot.size as usize), // fixed, blob
        }
    }
    if class == EE_NETMSG_SELECT_UNITS {
        // (the record is the game message the type names: EEGameMessageCast's, at the message's address)
        let ids = super::msg_objs::selection_ids(m);
        r.u32(ids.len() as u32);
        for id in ids {
            r.i32(id);
        }
    }
}

/// NMIM (NMSW in the sweep): a game message the factory built from `data`.
pub fn ee_gamecpp_msgcap_import(message: *mut std::ffi::c_void, data: *const u8) {
    let m = message as P;
    if m == 0 || !active() || ENGINE_SWEEP.load(Ordering::Relaxed) {
        return;
    }
    let mut r = Record::default();
    let size = crate::lle::nemsg::export_size(m);
    r.u32(u32::from(crate::lle::nemsg::message_type(m)));
    r.u32(size as u32);
    bytes(&mut r, data, size as u32 as usize);
    exported_bytes(&mut r, m);
    members(&mut r, m);
    r.commit_tag(if SWEEPING.load(Ordering::Relaxed) { MC_NMSW } else { MC_NMIM });
}

enum McCmd {
    MbsLen(*const u8),
    MsgBuild(*mut u8),
    NetBuild(*mut u8),
}

fn exec_mc(cmd: McCmd) -> usize {
    // SAFETY: NUL-terminated string or slack-padded message buffer
    unsafe {
        match cmd {
            McCmd::MbsLen(s) => PlatMbsLen(s) as usize,
            McCmd::MsgBuild(p) => super::msg_objs::ee_gamecpp_msg_build(p.cast()) as usize,
            McCmd::NetBuild(p) => crate::lle::netrecord::build(&mut crate::lle::netrecord::Native, p),
        }
    }
}

/// Builds a game message from a copy of `data` (64 bytes of slack past it); NULL when none.
fn build_game(data: &[u8]) -> P {
    let mut copy = data.to_vec();
    copy.resize(copy.len() + 64, 0);
    exec_mc(McCmd::MsgBuild(copy.as_mut_ptr())) as P
}

/// Lets a built message go.
fn release(m: P) {
    if m != 0 {
        crate::lle::nemsg::release(m);
    }
}

/// NMEX: a game message the physics executes (types 0x41..0xfd), then built again from its export (its NMIM).
pub fn ee_gamecpp_msgcap_executed(message: *mut std::ffi::c_void) {
    let m = message as P;
    if m == 0 || !active() {
        return;
    }
    let message_type = i64::from(crate::lle::nemsg::message_type(m));
    if !(0x41..=0xfd).contains(&message_type) {
        return;
    }
    let mut r = Record::default();
    r.u32(message_type as u32);
    r.u32(crate::lle::nemsg::export_size(m) as u32);
    let mut data: *mut u8 = std::ptr::null_mut();
    let mut size: u32 = 0;
    // SAFETY: the outs above
    crate::lle::nemsg::export(m, &mut data, &mut size);
    r.u32(size as u32);
    bytes(&mut r, data, size as usize);
    members(&mut r, m);
    r.commit_tag(MC_NMEX);
    let copy = if data.is_null() {
        Vec::new()
    } else {
        // SAFETY: the export's bytes
        super::slice_from_raw(data, size as usize).to_vec()
    };
    crate::lle::nemsg::bytes_delete(data);
    release(build_game(&copy));
}

/// An engine message's export: its type, ExportSize, the export's bytes.
fn exported(r: &mut Record, m: P) {
    r.u32(u32::from(crate::lle::nemsg::message_type(m)));
    r.u32(crate::lle::nemsg::export_size(m) as u32);
    exported_bytes(r, m);
}

/// A communications tick's player inputs: their count, then each (an engine message whole, a game message's export
/// and members).
fn inputs(r: &mut Record, m: P) {
    let n = crate::lle::netrecord::input_count(m as usize) as i64;
    r.u32(n as u32);
    for i in 0..n {
        let input = crate::lle::netrecord::input_at(m as usize, i as usize) as P;
        let input_type = i64::from(crate::lle::nemsg::message_type(input));
        if (0x20..=0x3c).contains(&input_type) {
            engine_message(r, input);
        } else {
            exported(r, input);
            members(r, input);
        }
    }
}

/// An engine message: its export, its slots, its wire members (strings, inputs, raw bytes).
fn engine_message(r: &mut Record, m: P) {
    exported(r, m);
    r.u32(u32::from(crate::lle::nemsg::for_specific_slot(m)));
    r.u32(u32::from(crate::lle::nemsg::originating_slot(m)));
    let message_type = crate::lle::nemsg::message_type(m);
    for i in 0..ee_netmsg_ne_type(message_type).wire_fields {
        let field = ee_netmsg_ne_field(message_type, i);
        if field.kind == EE_NETMSG_NE_FIELD_STRING {
            wide(r, crate::lle::netrecord::string(&mut crate::lle::netrecord::Native, m, i));
        } else if field.kind == EE_NETMSG_NE_FIELD_INPUTS {
            inputs(r, m);
        } else {
            let record = crate::lle::netrecord::record_block(m) as *const u8;
            // SAFETY: the record's member, inside its new[] block
            bytes(r, record.wrapping_add(field.offset as usize), field.size as usize);
        }
    }
}

/// NMNE: an engine message built from the sweep's bytes (0xffffffff when the engine builds none).
fn build_engine(data: &[u8]) {
    let mut copy = data.to_vec();
    copy.resize(copy.len() + 64, 0);
    let mut r = Record::default();
    r.u32(data.len() as u32);
    r.bytes(data);
    ENGINE_SWEEP.store(true, Ordering::Relaxed);
    let m = exec_mc(McCmd::NetBuild(copy.as_mut_ptr()));
    ENGINE_SWEEP.store(false, Ordering::Relaxed);
    if m != 0 {
        engine_message(&mut r, m);
        release(m);
    } else {
        r.u32(u32::MAX);
    }
    r.commit_tag(MC_NMNE);
}

/// One item of the sweep: a game message (NMSW), an engine message (NMNE) or a packing record (NMCU) of its bytes.
fn sweep_item(kind: u8, data: &[u8]) {
    if kind == EE_NETMSG_SWEEP_ITEM_GAME {
        SWEEPING.store(true, Ordering::Relaxed);
        let m = build_game(data);
        SWEEPING.store(false, Ordering::Relaxed);
        release(m);
    } else if kind == EE_NETMSG_SWEEP_ITEM_ENGINE {
        build_engine(data);
    } else {
        let mut r = Record::default();
        r.bytes(data);
        r.commit_tag(EE_NETMSG_SWEEP_NMCU);
    }
}

/// The sweep (EEMessageCaptureSweep): ee_sim's edge payloads, each item built.
pub fn ee_gamecpp_msgcap_sweep() {
    if !active() {
        return;
    }
    ee_netmsg_capture_sweep(sweep_item);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_tags_are_the_capture_names() {
        let tag = |s: &[u8; 4]| u32::from_le_bytes(*s);
        assert_eq!(MC_NMSW, tag(b"NMSW"));
        assert_eq!(MC_NMIM, tag(b"NMIM"));
        assert_eq!(MC_NMEX, tag(b"NMEX"));
        assert_eq!(MC_NMNE, tag(b"NMNE"));
    }

    #[test]
    fn empty_bytes_append_nothing() {
        let mut r = Record::default();
        bytes(&mut r, std::ptr::null(), 0);
        assert!(r.payload().is_empty());
    }
}
