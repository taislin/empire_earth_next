//! Engine messages have opaque, odd handles. The table owns their fields,
//! byte strings and player inputs. Wire layout comes from ee_sim.
use std::sync::Arc;

use super::message_store::{Message, Messages};
use super::nemsg;
use super::nemsg::MessageHeader;
use ee_sim::netmsg::ffi::{Incoming, Input, Member, Outgoing};
use ee_sim::netmsg::ne_records::{
    ee_netmsg_ne_field, ee_netmsg_ne_type, EeNetMsgNeField, EE_NETMSG_NE_FIELD_BOOL, EE_NETMSG_NE_FIELD_INPUTS,
    EE_NETMSG_NE_FIELD_INTEGER, EE_NETMSG_NE_FIELD_NONE, EE_NETMSG_NE_FIELD_STRING, EE_NETMSG_NE_NONE,
};

struct EeNeRecordObj {
    header: MessageHeader,
    record: Arc<[u8]>,
    strings: [Vec<u8>; 2],
    player_inputs: Vec<usize>,
}

impl Message for EeNeRecordObj {
    fn header(&mut self) -> &mut MessageHeader {
        &mut self.header
    }
}

static RECORDS: Messages<EeNeRecordObj> = Messages::new(1);

pub(super) fn is_engine_handle(id: usize) -> bool {
    id & 1 != 0
}

pub(super) fn with_header<R>(id: usize, f: impl FnOnce(&mut MessageHeader) -> R) -> R {
    RECORDS.with_header(id, f)
}

pub(super) fn release(id: usize) {
    RECORDS.release(id);
}

fn text(bytes: &[u8]) -> Vec<u8> {
    bytes.split(|&byte| byte == 0).next().unwrap_or_default().to_vec()
}

impl EeNeRecordObj {
    fn new(message_type: u8) -> Self {
        let ty = ee_netmsg_ne_type(message_type);
        verify(ty.class_id != u32::MAX, c"theType.class_id != 0xffffffffu");
        Self {
            header: MessageHeader::new(message_type),
            record: vec![0; ty.record_size as usize + 1].into(),
            strings: Default::default(),
            player_inputs: Vec::new(),
        }
    }
    fn fixed(&mut self, index: u32, size: usize) -> &mut [u8] {
        let f = field(self.header.message_type, index);
        verify(
            f.kind != EE_NETMSG_NE_FIELD_NONE && f.size as usize == size && size != 0,
            c"theField.kind != EE_NETMSG_NE_FIELD_NONE && theField.size == inSize && inSize != 0",
        );
        &mut Arc::make_mut(&mut self.record)[f.offset as usize..][..size]
    }
}

impl Drop for EeNeRecordObj {
    fn drop(&mut self) {
        while let Some(input) = self.player_inputs.pop() {
            nemsg::release(input);
        }
    }
}

/// Build an engine record from a received packet or the remaining part of a tick.
pub fn build(data: &[u8], recording: Option<&ee_sim::app::capture::Recording>) -> usize {
    let Some(&t) = data.get(1) else { return 0 };
    let class = ee_netmsg_ne_type(t).class_id;
    if class == u32::MAX {
        verify_at(false, 227, c"\"Undefined message type\" == NULL");
        return 0;
    }
    let Ok(imported) = ee_sim::netmsg::ffi::try_import(class, data) else { return 0 };
    let mut r = EeNeRecordObj::new(t);
    r.header.import(imported.header);
    for (i, member) in imported.members.iter().enumerate() {
        let f = field(t, i as u32);
        match *member {
            Incoming::Fixed(wire) => {
                Arc::make_mut(&mut r.record)[f.offset as usize..][..wire.len()].copy_from_slice(wire);
            }
            Incoming::Str { offset, len } if f.kind == EE_NETMSG_NE_FIELD_STRING => {
                r.strings[f.offset as usize] = text(&data[offset + 4..][..len]);
            }
            Incoming::Inputs { offset, count } => {
                let mut rest = &data[offset + 1..];
                for _ in 0..count {
                    // The original walk never advances past an unknown input.
                    // Keep the inputs before it, but reject a truncated header.
                    if rest.len() < 4 {
                        return 0;
                    }
                    if !matches!(rest[1],0x20..=0x3c|0x41..=0xfd) {
                        break;
                    }
                    let input = nemsg::convert_memory(rest, recording);
                    if input == 0 {
                        return 0;
                    }
                    r.player_inputs.push(input);
                    let Some(tail) = rest.get(nemsg::export_size(input) as usize..) else { return 0 };
                    rest = tail;
                }
            }
            _ => {}
        }
    }
    RECORDS.insert(r)
}

pub fn new_filled(message_type: u8, values: &[i64], strings: &[&[u8]]) -> usize {
    let mut r = EeNeRecordObj::new(message_type);
    fill(&mut r, values, strings);
    RECORDS.insert(r)
}

pub fn input_count(record: usize) -> usize {
    RECORDS.with(record, |r| r.player_inputs.len())
}
pub fn input_at(record: usize, index: usize) -> usize {
    RECORDS.with(record, |r| r.player_inputs[index])
}

/// `kErrorOK`, `kErrorBadPath`, `kErrorBeyondEnd`.
const OK: i32 = 0;
/// (round 8 had 0x10 and 6, kErrorNotReadable and kErrorBusy: tests/net's ne_message_test golden has the original's)
const BAD_PATH: i32 = ee_base::lle_enums::ESError::kErrorBadPath as i32;
const BEYOND_END: i32 = ee_base::lle_enums::ESError::kErrorBeyondEnd as i32;

/// The verifies' file (the original's `__FILE__`).
#[cfg(not(test))]
const NEMESSAGE_CPP: &core::ffi::CStr = c"C:\\EEX\\Low-Level Engine\\Network Engine\\NEMessage.cpp";

/// `ESVERIFY_AT` of NEMessage.cpp (no line: the owner dropped line-number parity).
fn verify(ok: bool, expression: &core::ffi::CStr) {
    verify_at(ok, 0, expression)
}

/// `ESVERIFY_AT` of NEMessage.cpp at the original's line (tests/net's golden_message.txt traces the factory's).
pub(crate) fn verify_at(ok: bool, line: u32, expression: &core::ffi::CStr) {
    if ok {
        return;
    }
    #[cfg(not(test))]
    ee_base::error::verify_bytes(NEMESSAGE_CPP.to_bytes(), line, expression.to_bytes());
    #[cfg(test)]
    panic!("verify: {expression:?} {line}");
}

fn field(t: u8, i: u32) -> EeNetMsgNeField {
    ee_netmsg_ne_field(t, i)
}

fn fill(r: &mut EeNeRecordObj, values: &[i64], strings: &[&[u8]]) {
    let t = r.header.message_type;
    let ty = ee_netmsg_ne_type(t);
    let slice = Arc::make_mut(&mut r.record);
    let (mut v, mut s) = (values.iter(), strings.iter());
    let (mut v_left, mut s_left) = (values.len(), strings.len());
    for i in 0..ty.fields {
        let f = field(t, i);
        if f.kind == EE_NETMSG_NE_FIELD_STRING && s_left > 0 {
            s_left -= 1;
            r.strings[f.offset as usize] = text(s.next().expect("a string"));
        } else if (f.kind == EE_NETMSG_NE_FIELD_INTEGER || f.kind == EE_NETMSG_NE_FIELD_BOOL) && v_left > 0 {
            v_left -= 1;
            let mut value = *v.next().expect("a value");
            if f.kind == EE_NETMSG_NE_FIELD_BOOL {
                value = (value != 0) as i64;
            }
            let le = value.to_le_bytes();
            let off = f.offset as usize;
            let sz = f.size as usize;
            slice[off..off + sz].copy_from_slice(&le[..sz]);
        }
    }
    verify(v_left == 0 && s_left == 0, c"inValue == inValuesEnd && inString == inStringsEnd");
}

pub(crate) fn with_field<R>(record: usize, spec: (u32, usize), f: impl FnOnce(&mut [u8]) -> R) -> R {
    RECORDS.with(record, |r| f(r.fixed(spec.0, spec.1)))
}

pub(crate) fn integer(record: usize, index: u32, size: usize) -> u64 {
    with_field(record, (index, size), |bytes| {
        let mut out = [0; 8];
        out[..bytes.len()].copy_from_slice(bytes);
        u64::from_le_bytes(out)
    })
}

/// Scalar fields and input counts only. Transfer blocks are copied while the record is live.
pub fn value(record: usize, index: u32) -> usize {
    let f = field(nemsg::message_type(record), index);
    if f.kind == EE_NETMSG_NE_FIELD_INPUTS {
        return input_count(record);
    }
    assert!(f.size <= 8, "block requested as a scalar message field");
    integer(record, index, f.size as usize) as usize
}

pub fn string(record: usize, index: u32) -> Vec<u8> {
    RECORDS.with(record, |r| {
        let f = field(r.header.message_type, index);
        verify(f.kind == EE_NETMSG_NE_FIELD_STRING, c"theField.kind == EE_NETMSG_NE_FIELD_STRING");
        r.strings[f.offset as usize].clone()
    })
}

/// `GetSendToAllAndWaitMessageID`: the type's id member, if it has one.
pub fn s2aw_id(record: usize, out: &mut u32) -> bool {
    let ty = ee_netmsg_ne_type(nemsg::message_type(record));
    if ty.s2aw_field == EE_NETMSG_NE_NONE {
        return false;
    }
    *out = get_u32(record, ty.s2aw_field as u32);
    true
}

/// `SetSendToAllAndWaitMessageID`.
pub fn set_s2aw_id(record: usize, id: u32) {
    let ty = ee_netmsg_ne_type(nemsg::message_type(record));
    if ty.s2aw_field != EE_NETMSG_NE_NONE {
        with_field(record, (ty.s2aw_field as u32, 4), |b| b.copy_from_slice(&id.to_le_bytes()));
    }
}

/// `IsResponse`: the type's rule (a tick and the response for its tick, a pause or an unpause and the response with
/// its unique id).
pub fn is_response(record: usize, other: usize) -> bool {
    let ty = ee_netmsg_ne_type(nemsg::message_type(record));
    ty.response_type != 0
        && nemsg::message_type(other) == ty.response_type
        && get_u32(record, ty.response_mine as u32) == get_u32(other, ty.response_theirs as u32)
}

fn get_u32(record: usize, index: u32) -> u32 {
    integer(record, index, 4) as u32
}

pub fn add_player_input(record: usize, input: usize) -> i32 {
    RECORDS.with(record, |r| {
        if r.player_inputs.len() >= 255 {
            return BAD_PATH;
        }
        r.player_inputs.push(input);
        OK
    })
}

pub fn player_input(record: usize, index: u32, out: &mut usize) -> i32 {
    RECORDS.with(record, |r| match r.player_inputs.get(index as usize) {
        Some(&input) => {
            *out = input;
            OK
        }
        None => BEYOND_END,
    })
}

/// Borrow the record and any nested exports only while the codec is running.
pub(super) fn with_outgoing<R>(record: usize, encode: bool, run: impl FnOnce(u32, &Outgoing<'_>) -> R) -> R {
    // Never hold the registry lock while exporting nested inputs or running
    // the codec. Transfer blocks are shared until a writer changes them.
    let (header, fields, strings, inputs) =
        RECORDS.with(record, |r| (r.header.clone(), r.record.clone(), r.strings.clone(), r.player_inputs.clone()));
    let buffers: Vec<_> = inputs
        .iter()
        .map(|&m| {
            if encode {
                let bytes = nemsg::export_msg_bytes(m);
                (bytes.len(), Some(bytes))
            } else {
                (nemsg::export_size(m) as usize, None)
            }
        })
        .collect();

    let ty = ee_netmsg_ne_type(header.message_type);
    let mut members = Vec::with_capacity(ty.wire_fields as usize);
    for i in 0..ty.wire_fields {
        let f = field(header.message_type, i);
        members.push(match f.kind {
            EE_NETMSG_NE_FIELD_STRING => Member::Str(&strings[f.offset as usize]),
            EE_NETMSG_NE_FIELD_INPUTS => Member::Inputs(
                buffers.iter().map(|(size, bytes)| Input { size: *size, bytes: bytes.as_deref() }).collect(),
            ),
            _ => Member::Fixed(&fields[f.offset as usize..][..f.size as usize]),
        });
    }
    let header = header.wire();
    run(ty.class_id, &Outgoing { header, members })
}

pub fn export_size(record: usize) -> u32 {
    with_outgoing(record, false, ee_sim::netmsg::ffi::export_size)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn request_strings_outlive_their_input_and_are_bounded_by_the_first_nul() {
        let name = b"Ren\xc3\xa9\0junk".to_vec();
        let request = new_filled(0x22, &[1, 0xfeed_beef], &[b"v1", &name]);
        drop(name);
        assert!(is_engine_handle(request));
        let copy = build(&nemsg::export_msg_bytes(request), None);
        let version = string(request, 1);
        nemsg::release(request);
        assert_ne!(request, copy);
        assert!(!RECORDS.contains(request));
        assert_eq!(version, b"v1");
        assert_eq!(string(copy, 2), b"Ren\xc3\xa9");
        assert_eq!(value(copy, 3), 0xfeed_beef);
        nemsg::release(copy);
    }

    #[test]
    fn tick_export_callback_can_release_the_tick_and_its_inputs() {
        let tick = new_filled(0x26, &[], &[]);
        let input = new_filled(0x22, &[0, 7], &[b"version", b"player"]);
        assert_eq!(add_player_input(tick, input), OK);
        let wire = nemsg::export_msg_bytes(tick);
        with_outgoing(tick, true, |class, outgoing| {
            nemsg::release(tick);
            assert!(!RECORDS.contains(input));
            let mut actual = vec![0; wire.len()];
            ee_sim::netmsg::ffi::export(class, outgoing, &mut actual);
            assert_eq!(actual, wire);
        });
    }

    #[test]
    fn concurrent_references_and_nested_ticks_release_their_inputs_once() {
        let outer = new_filled(0x26, &[], &[]);
        let inner = new_filled(0x26, &[], &[]);
        let request = new_filled(0x22, &[0, 7], &[b"1", b"A"]);
        assert_eq!(add_player_input(inner, request), OK);
        assert_eq!(add_player_input(outer, inner), OK);
        let wire = nemsg::export_msg_bytes(outer);
        std::thread::scope(|scope| {
            for _ in 0..4 {
                scope.spawn(|| {
                    nemsg::reference(outer);
                    assert_eq!(nemsg::export_msg_bytes(outer), wire);
                    nemsg::release(outer);
                });
            }
        });
        assert_eq!(export_size(outer) as usize, wire.len());
        nemsg::release(outer);
        for id in [request, inner, outer] {
            assert!(!RECORDS.contains(id));
        }
    }

    #[test]
    fn every_engine_layout_round_trips_with_owned_fields() {
        let mut checked = 0;
        for t in 0x20..=0x3c {
            let ty = ee_netmsg_ne_type(t);
            if ty.class_id == u32::MAX {
                continue;
            }
            let m = new_filled(t, &[], &[]);
            RECORDS.with(m, |r| {
                r.header.for_specific_slot = 3;
                r.header.originating_slot = 4;
                r.strings[0] = b"version".to_vec();
                r.strings[1] = b"player".to_vec();
            });
            if (0..ty.wire_fields).any(|i| field(t, i).kind == EE_NETMSG_NE_FIELD_INPUTS) {
                assert_eq!(add_player_input(m, new_filled(0x22, &[1, 42], &[b"one", b"two"])), OK);
            }
            let wire = nemsg::export_msg_bytes(m);
            assert_eq!(wire.len(), export_size(m) as usize);
            assert_eq!(&wire[..4], &[0, t, 3, 4]);
            nemsg::release(m);
            for len in 0..wire.len() {
                assert_eq!(build(&wire[..len], None), 0, "type {t:#x} length {len}");
            }
            let copy = build(&wire, None);
            assert_ne!(copy, 0);
            assert_eq!(nemsg::export_msg_bytes(copy), wire, "type {t:#x}");
            nemsg::release(copy);
            checked += 1;
        }
        assert_eq!(checked, 28);
    }

    #[test]
    fn unknown_input_preserves_the_preceding_inputs_only() {
        let tick = new_filled(0x26, &[], &[]);
        let mut wire = nemsg::export_msg_bytes(tick);
        nemsg::release(tick);
        *wire.last_mut().unwrap() = 3;
        let known = [0, 0x21, 0xff, 0xff];
        wire.extend_from_slice(&known);
        wire.extend_from_slice(&[0, 0xfe, 0, 0]);
        wire.extend_from_slice(&known);
        let rebuilt = build(&wire, None);
        assert_ne!(rebuilt, 0);
        assert_eq!(input_count(rebuilt), 1);
        assert_eq!(nemsg::export_msg_bytes(input_at(rebuilt, 0)), known);
        nemsg::release(rebuilt);
    }

    #[test]
    fn transfer_copy_preserves_the_tail_and_rejects_oversize_chunks() {
        let t = ee_net::msgid::NEMessageID::kNetMessageXferMessage as u8;
        let m = new_filled(t, &[], &[]);
        let size = field(t, 2).size as usize;
        nemsg::copy_xfer_block(m, &vec![0x55; size]);
        nemsg::copy_xfer_block(m, &[1, 2, 3, 4]);
        assert!(std::panic::catch_unwind(|| value(m, 2)).is_err());
        let snapshot = nemsg::transfer_data(m);
        assert_eq!(u32::from_le_bytes(snapshot[..4].try_into().unwrap()), 0x04030201);
        assert_eq!(u32::from_le_bytes(snapshot[4..8].try_into().unwrap()), 0x55555555);
        assert!(std::panic::catch_unwind(|| nemsg::copy_xfer_block(m, &vec![1; size + 1])).is_err());
        assert_eq!(nemsg::transfer_data(m), snapshot);
        nemsg::copy_xfer_block(m, &[9]);
        nemsg::release(m);
        assert_eq!(&snapshot[..4], &[1, 2, 3, 4]);
        assert!(snapshot[4..].iter().all(|&b| b == 0x55));
    }

    #[test]
    fn inputs_are_capped_at_255_and_released_with_the_owner() {
        let parent = new_filled(0x26, &[], &[]);
        let input = new_filled(0x22, &[], &[]);
        for _ in 0..255 {
            nemsg::reference(input);
            assert_eq!(add_player_input(parent, input), OK);
        }
        assert_eq!(add_player_input(parent, input), BAD_PATH);
        let mut out = 0;
        assert_eq!(player_input(parent, 254, &mut out), OK);
        assert_eq!(out, input);
        assert_eq!(player_input(parent, 255, &mut out), BEYOND_END);
        nemsg::release(parent);
        assert_eq!(RECORDS.with(input, |r| r.header.reference_count), 1);
        nemsg::release(input);
    }

    #[test]
    fn filling_truncates_integers_and_normalises_bools() {
        // the client connection request (0x22): its fixed members and strings per ne_records.rs
        let t = 0x22u8;
        let ty = ee_netmsg_ne_type(t);
        assert_ne!(ty.class_id, u32::MAX);
        let mut r = EeNeRecordObj::new(t);
        let ints: Vec<i64> = (0..ty.fields)
            .filter(|&i| matches!(field(t, i).kind, EE_NETMSG_NE_FIELD_INTEGER | EE_NETMSG_NE_FIELD_BOOL))
            .map(|i| 0x1_0000_0000 + i as i64 + 2)
            .collect();
        let names = [b"a".as_slice(), b"b".as_slice()];
        let strings: Vec<&[u8]> = (0..ty.fields)
            .filter(|&i| field(t, i).kind == EE_NETMSG_NE_FIELD_STRING)
            .enumerate()
            .map(|(k, _)| names[k])
            .collect();
        fill(&mut r, &ints, &strings);
        let record = &r.record;
        let mut k = 0;
        for i in 0..ty.fields {
            let f = field(t, i);
            match f.kind {
                EE_NETMSG_NE_FIELD_BOOL => {
                    assert_eq!(record[f.offset as usize], 1);
                    k += 1;
                }
                EE_NETMSG_NE_FIELD_INTEGER => {
                    let mut v = [0u8; 8];
                    v[..f.size as usize].copy_from_slice(&record[f.offset as usize..(f.offset + f.size) as usize]);
                    let mask = if f.size >= 8 { u64::MAX } else { (1u64 << (8 * f.size)) - 1 };
                    assert_eq!(u64::from_le_bytes(v), (ints[k] as u64) & mask);
                    k += 1;
                }
                _ => {}
            }
        }
        for (text, expected) in r.strings.iter().zip(strings) {
            assert_eq!(text, expected)
        }
    }
}
