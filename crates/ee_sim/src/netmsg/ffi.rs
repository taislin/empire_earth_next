//! The game's and the engine's messages' `ExportSize`/`ExportMessage`/`ImportMessage` (`EEMessage.cpp`,
//! `NEMessage.cpp`) over typed members (the sim-records lane; were raw slots).
//!
//! A message to export is its header in wire order (reserved, type, target slot, originating slot) and one
//! [`Member`] per member of its class (`classes::CLASSES`) in wire order: a fixed member's bytes (checked against
//! the class: a wrong binding stops the game with the member's name), a string's bytes, records with one record's
//! size, a blob's bytes, the players' inputs (each one's size and, to export, its bytes). An import answers the
//! header and an [`Incoming`] per member the class's import reads: a fixed member's wire bytes, and where a string,
//! records, a blob or the inputs are in the received bytes; the game builds the inputs with [`inputs_import`]. Class
//! ids: the game classes (`classes`), then the engine classes (`engine`).

use crate::netmsg::classes::{CLASSES, CLASS_COUNT, TYPES};
use crate::netmsg::codec::{self, Span, Value};
pub use crate::netmsg::codec::{Input, Source};
use crate::netmsg::engine::{EE_NETMSG_ENGINE_BASE, ENGINE_CLASSES, ENGINE_TYPES};
use crate::netmsg::schema::{Kind, MsgClass, HEADER_SIZE};
use crate::netmsg::units;

/// One member of a message on export, in wire order after the header (see the module comment).
#[derive(Clone, Debug)]
pub enum Member<'a> {
    /// a fixed member's bytes (its wire kind's size)
    Fixed(&'a [u8]),
    /// a string's bytes, without a terminator
    Str(&'a [u8]),
    /// records: one record's size, then all of them
    Records { size: u32, bytes: &'a [u8] },
    /// a blob's bytes
    Blob(&'a [u8]),
    /// the players' inputs: each one's size and (for an export) its bytes
    Inputs(Vec<Input<'a>>),
}

/// A message to export: its header in wire order (reserved, type, target slot, originating slot) and its members.
#[derive(Clone, Debug, Default)]
pub struct Outgoing<'a> {
    pub header: [u8; HEADER_SIZE],
    pub members: Vec<Member<'a>>,
}

/// A member as the import found it: a fixed member's wire bytes (the caller copies them into its member), or where
/// a variable member is in the received bytes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Incoming<'a> {
    Fixed(&'a [u8]),
    /// the string's u32 at `offset`, `len` its value (the bytes + 2)
    Str {
        offset: usize,
        len: usize,
    },
    Records {
        offset: usize,
        count: usize,
    },
    /// the blob's bytes (from `offset`)
    Blob {
        offset: usize,
        bytes: &'a [u8],
    },
    /// the inputs' count byte at `offset`, and the count
    Inputs {
        offset: usize,
        count: usize,
    },
}

/// A received message: its header in wire order and the members the class's import reads.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Imported<'a> {
    pub header: [u8; HEADER_SIZE],
    pub members: Vec<Incoming<'a>>,
}

fn class(id: u32) -> &'static MsgClass {
    let found = if id < EE_NETMSG_ENGINE_BASE {
        CLASSES.get(id as usize)
    } else {
        ENGINE_CLASSES.get((id - EE_NETMSG_ENGINE_BASE) as usize)
    };
    match found {
        Some(c) => c,
        None => panic!("ee_netmsg: no message class {id} (of {})", CLASS_COUNT + ENGINE_CLASSES.len()),
    }
}

/// The members as the codec's values, each checked against the class's member.
fn values<'a>(c: &MsgClass, members: &'a [Member<'a>]) -> Vec<Value<'a>> {
    if members.len() != c.fields.len() {
        panic!("ee_netmsg: {} takes {} members, the game passed {}", c.name, c.fields.len(), members.len());
    }
    c.fields
        .iter()
        .zip(members)
        .map(|(f, m)| match (f.kind, m) {
            (Kind::WStr, Member::Str(b)) => Value::Str(b),
            (Kind::Records8(n) | Kind::Records32(n), Member::Records { size, bytes }) => {
                if *size != n {
                    panic!("ee_netmsg: {}::{} has {}-byte records, the game {}", c.name, f.name, n, size);
                }
                Value::Records { count: bytes.len() / n as usize, bytes }
            }
            (Kind::Blob, Member::Blob(b)) => Value::Blob(b),
            (Kind::Inputs, Member::Inputs(inputs)) => Value::Inputs(inputs),
            (k, Member::Fixed(b)) if k.fixed_size().is_some() => {
                let n = k.fixed_size().unwrap();
                if b.len() != n {
                    panic!("ee_netmsg: {}::{} is {} bytes on the wire, the game member {}", c.name, f.name, n, b.len());
                }
                Value::Fixed(b)
            }
            (k, m) => panic!("ee_netmsg: {}::{} is a {:?} member, the game passed {:?}", c.name, f.name, k, m),
        })
        .collect()
}

/// `ExportSize` of a class whose members are all fixed (its constant); 0 for a class with variable members.
pub fn ee_netmsg_fixed_size(class_id: u32) -> u32 {
    class(class_id).fixed_size().map_or(0, |n| n as u32)
}

/// `ExportSize`: the wire size of the message.
pub fn export_size(class_id: u32, m: &Outgoing<'_>) -> u32 {
    let c = class(class_id);
    match codec::encoded_size(c, &values(c, &m.members)) {
        Ok(n) => n as u32,
        Err(e) => panic!("ee_netmsg: {}: {:?}", c.name, e),
    }
}

/// `ExportMessage`: writes the message into `out` (from [`export_size`]); returns the bytes written.
pub fn export(class_id: u32, m: &Outgoing<'_>, out: &mut [u8]) -> u32 {
    let c = class(class_id);
    match codec::encode(c, m.header, &values(c, &m.members), out) {
        Ok(n) => n as u32,
        Err(e) => panic!("ee_netmsg: {}: {:?}", c.name, e),
    }
}

/// Decode trusted fixtures with a diagnostic naming the failing layout.
pub fn import<'a, S: Source + ?Sized>(class_id: u32, data: &'a S) -> Imported<'a> {
    try_import(class_id, data).unwrap_or_else(|e| panic!("ee_netmsg: {}: {:?}", class(class_id).name, e))
}

/// Decode a received message. Check counted strings here as the span decoder
/// reads only their length prefix. Callers can then allocate the record once
/// the complete fixed portion and all variable members are available.
pub fn try_import<'a, S: Source + ?Sized>(class_id: u32, data: &'a S) -> Result<Imported<'a>, codec::Error> {
    let c = class(class_id);
    let mut spans: Vec<Span> = Vec::with_capacity(c.fields.len());
    let header = codec::decode(c, data, &mut spans)?;
    let wire = |span: &Span, name| data.bytes(span.offset, span.len, name);
    let members = c
        .fields
        .iter()
        .zip(&spans)
        .map(|(f, span)| {
            Ok(match f.kind {
                Kind::WStr => {
                    data.bytes(span.offset, span.len.checked_add(4).ok_or(codec::Error::Short(f.name))?, f.name)?;
                    Incoming::Str { offset: span.offset, len: span.len }
                }
                Kind::Records8(_) | Kind::Records32(_) => Incoming::Records { offset: span.offset, count: span.count },
                Kind::Inputs => Incoming::Inputs { offset: span.offset, count: span.count },
                Kind::Blob => Incoming::Blob { offset: span.offset, bytes: wire(span, f.name)? },
                _ => Incoming::Fixed(wire(span, f.name)?),
            })
        })
        .collect::<Result<_, codec::Error>>()?;
    Ok(Imported { header, members })
}

/// `NEMPlayerInput::ImportMessage`'s walk: `count` inputs from the count byte on, `build` making each in turn at its
/// offset from the count byte and answering its size (0: none made; `codec::walk_inputs`); returns the offset after
/// the last input built.
pub fn inputs_import(count: u8, mut build: impl FnMut(usize) -> u32) -> u32 {
    codec::walk_inputs(count, |at| match build(at) {
        0 => None,
        n => Some(n as usize),
    }) as u32
}

/// `ee_netmsg_field_kind`: no such member.
pub const EE_NETMSG_FIELD_NONE: u8 = 0;
/// `ee_netmsg_field_kind`: a fixed member (its slot is the member's address and size).
pub const EE_NETMSG_FIELD_FIXED: u8 = 1;
/// `ee_netmsg_field_kind`: a string (the slot's bytes and their count).
pub const EE_NETMSG_FIELD_STRING: u8 = 2;
/// `ee_netmsg_field_kind`: records (the slot's first record, a record's size, the count).
pub const EE_NETMSG_FIELD_RECORDS: u8 = 3;
/// `ee_netmsg_field_kind`: a blob (the slot's bytes, as many as the member before it says).
pub const EE_NETMSG_FIELD_BLOB: u8 = 4;
/// `ee_netmsg_field_kind`: the players' inputs.
pub const EE_NETMSG_FIELD_INPUTS: u8 = 5;

/// How a class's member `index` (after the header) travels: `EE_NETMSG_FIELD_*` (NONE past the last member), so a
/// reader of the slots (the capture's member records) knows what each slot holds.
pub fn ee_netmsg_field_kind(class_id: u32, index: u32) -> u8 {
    match class(class_id).fields.get(index as usize).map(|f| f.kind) {
        None => EE_NETMSG_FIELD_NONE,
        Some(Kind::WStr) => EE_NETMSG_FIELD_STRING,
        Some(Kind::Records8(_) | Kind::Records32(_)) => EE_NETMSG_FIELD_RECORDS,
        Some(Kind::Blob) => EE_NETMSG_FIELD_BLOB,
        Some(Kind::Inputs) => EE_NETMSG_FIELD_INPUTS,
        Some(_) => EE_NETMSG_FIELD_FIXED,
    }
}

/// How many members (after the header) a class's import reads: all of them but for `EEMChangeFormation`.
pub fn ee_netmsg_import_fields(class_id: u32) -> u32 {
    class(class_id).import_fields as u32
}

/// The class the game's or the engine's factory builds for message type `message_type`, or `u32::MAX`.
pub fn ee_netmsg_class_of_type(message_type: u8) -> u32 {
    TYPES.iter().chain(&ENGINE_TYPES).find(|t| t.0 == message_type).map_or(u32::MAX, |t| t.1)
}

/// No message has this type.
pub const EE_NETMSG_KIND_NONE: u8 = 0;
/// An engine message (`NEMessage::BuildNEMessage` builds it).
pub const EE_NETMSG_KIND_ENGINE: u8 = 1;
/// A game message: the types the game registers its factory for (`EEMessage::RegisterKnownMessages`, 0x41..0xfd),
/// the types every `EEMessage` class takes (`EEMEndCinematic`'s 0x9d too, which the factory does not build).
pub const EE_NETMSG_KIND_GAME: u8 = 2;

/// The message kind of a type: engine, game, or none. A message object is an `EEMessage` exactly when its type is a
/// game type: every class's constructor passes its type, and the import constructors take the type the factory
/// dispatched on.
pub fn ee_netmsg_message_kind(message_type: u8) -> u8 {
    if ENGINE_TYPES.iter().any(|t| t.0 == message_type) {
        EE_NETMSG_KIND_ENGINE
    } else if (0x41..=0xfd).contains(&message_type) {
        EE_NETMSG_KIND_GAME
    } else {
        EE_NETMSG_KIND_NONE
    }
}

/// `CompressUnits`: packs `ids` for `owner` into `out` (256 bytes); returns the byte count.
pub fn ee_netmsg_compress_units(ids: &[u32], owner: u32, out: &mut [u8; 256]) -> u8 {
    units::compress(ids, owner, out)
}

/// `DecompressUnits`: the ids of a buffer (256 bytes, `size` of them used) into `out` (at most `out.len()`); returns
/// the total decoded count.
pub fn ee_netmsg_decompress_units(buffer: &[u8; 256], size: u8, out: &mut [i32]) -> usize {
    let mut ids = Vec::new();
    units::decompress(buffer, size, &mut ids);
    let n = ids.len().min(out.len());
    out[..n].copy_from_slice(&ids[..n]);
    ids.len()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::netmsg::classes;

    fn round_trip(c: u32, m: &Outgoing<'_>) -> Vec<u8> {
        let n = export_size(c, m) as usize;
        let mut out = vec![0u8; n];
        assert_eq!(export(c, m, &mut out) as usize, n);
        out
    }

    #[test]
    fn attack_unit_round_trips() {
        // EEMAttackUnit: selection id, target, queued, convert: 11 bytes
        let c = classes::EE_NETMSG_ATTACK_UNIT;
        assert_eq!(ee_netmsg_fixed_size(c), 11);
        let target = (-7i32).to_le_bytes();
        let m = Outgoing {
            header: [0, 0x4c, 0xff, 1],
            members: vec![Member::Fixed(&[9]), Member::Fixed(&target), Member::Fixed(&[1]), Member::Fixed(&[0])],
        };
        let out = round_trip(c, &m);
        assert_eq!(out, [0, 0x4c, 0xff, 1, 9, 0xf9, 0xff, 0xff, 0xff, 1, 0]);
        let back = import(c, out.as_slice());
        assert_eq!(back.header, [0, 0x4c, 0xff, 1]);
        assert_eq!(
            back.members,
            [Incoming::Fixed(&[9]), Incoming::Fixed(&target), Incoming::Fixed(&[1]), Incoming::Fixed(&[0])]
        );
    }

    #[test]
    fn a_string_import_reports_where_the_string_is() {
        let c = classes::EE_NETMSG_CHAT;
        assert_eq!(ee_netmsg_fixed_size(c), 0);
        let m = Outgoing {
            header: [0, 0x93, 0, 0],
            members: vec![Member::Fixed(&[1]), Member::Fixed(&[2]), Member::Str(b"hi")],
        };
        let out = round_trip(c, &m);
        assert_eq!(out.len(), 6 + 2 + 6);
        let back = import(c, out.as_slice());
        assert_eq!(back.members, [Incoming::Fixed(&[1]), Incoming::Fixed(&[2]), Incoming::Str { offset: 6, len: 4 }]);
        assert_eq!(&out[10..12], b"hi");
    }

    #[test]
    fn every_type_has_a_class() {
        assert_eq!(TYPES.len(), 107);
        for &(t, c) in &TYPES {
            assert_eq!(ee_netmsg_class_of_type(t), c);
            assert!((c as usize) < CLASS_COUNT);
        }
        assert_eq!(ee_netmsg_class_of_type(0x20), crate::netmsg::engine::EE_NETMSG_NE_ADD_PLAYER);
        assert_eq!(ee_netmsg_class_of_type(0x2c), u32::MAX);
        assert_eq!(ee_netmsg_class_of_type(0x4c), classes::EE_NETMSG_ATTACK_UNIT);
    }

    #[test]
    fn a_tick_with_inputs_round_trips() {
        use crate::netmsg::engine::EE_NETMSG_NE_COMMUNICATIONS_TICK as TICK;
        let ct = 0x1234u32.to_le_bytes();
        let a = [0u8, 0x3a, 1, 2];
        let b = [0u8, 0x41, 1, 2, 5];
        let inputs = vec![Input { size: 4, bytes: Some(&a) }, Input { size: 5, bytes: Some(&b) }];
        let m = Outgoing {
            header: [0, 0x26, 0xff, 3],
            members: vec![
                Member::Fixed(&ct),
                Member::Fixed(&[2]),
                Member::Fixed(&[8]),
                Member::Fixed(&[1]),
                Member::Fixed(&[0]),
                Member::Inputs(inputs),
            ],
        };
        // sized alone, the inputs need no bytes
        let sized = Outgoing {
            members: vec![
                Member::Fixed(&ct),
                Member::Fixed(&[2]),
                Member::Fixed(&[8]),
                Member::Fixed(&[1]),
                Member::Fixed(&[0]),
                Member::Inputs(vec![Input { size: 4, bytes: None }, Input { size: 5, bytes: None }]),
            ],
            ..m.clone()
        };
        assert_eq!(export_size(TICK, &sized), 12 + 1 + 9);
        let out = round_trip(TICK, &m);
        assert_eq!(&out[..13], &[0, 0x26, 0xff, 3, 0x34, 0x12, 0, 0, 2, 8, 1, 0, 2]);
        assert_eq!(&out[13..], &[0, 0x3a, 1, 2, 0, 0x41, 1, 2, 5]);
        let back = import(TICK, out.as_slice());
        assert_eq!(back.header, [0, 0x26, 0xff, 3]);
        assert_eq!(back.members[0], Incoming::Fixed(&ct));
        assert_eq!(back.members[5], Incoming::Inputs { offset: 12, count: 2 });
        let mut seen: Vec<u8> = Vec::new();
        let end = inputs_import(out[12], |at| {
            let kind = out[12 + at + 1];
            seen.push(kind);
            match kind {
                0x3a => 4,
                0x41 => 5,
                _ => 0,
            }
        });
        assert_eq!((end, seen.as_slice()), (10, &[0x3a, 0x41][..]));
    }

    #[test]
    fn field_kinds_and_import_counts() {
        let civ = classes::EE_NETMSG_CIV_UPGRADES;
        let kinds: Vec<u8> = (0..6).map(|i| ee_netmsg_field_kind(civ, i)).collect();
        assert_eq!(
            kinds,
            [
                EE_NETMSG_FIELD_FIXED,
                EE_NETMSG_FIELD_FIXED,
                EE_NETMSG_FIELD_FIXED,
                EE_NETMSG_FIELD_RECORDS,
                EE_NETMSG_FIELD_STRING,
                EE_NETMSG_FIELD_NONE
            ]
        );
        assert_eq!(ee_netmsg_field_kind(classes::EE_NETMSG_SELECT_UNITS, 2), EE_NETMSG_FIELD_BLOB);
        let tick = crate::netmsg::engine::EE_NETMSG_NE_COMMUNICATIONS_TICK;
        let last =
            crate::netmsg::engine::ENGINE_CLASSES[(tick - EE_NETMSG_ENGINE_BASE) as usize].fields.len() as u32 - 1;
        assert_eq!(ee_netmsg_field_kind(tick, last), EE_NETMSG_FIELD_INPUTS);
        assert_eq!(ee_netmsg_import_fields(classes::EE_NETMSG_CHANGE_FORMATION), 2);
        assert_eq!(CLASSES[classes::EE_NETMSG_CHANGE_FORMATION as usize].fields.len(), 3);
        assert_eq!(ee_netmsg_import_fields(classes::EE_NETMSG_PAY_TRIBUTE), 7);
    }

    #[test]
    fn message_kinds() {
        assert_eq!(ee_netmsg_message_kind(0x20), EE_NETMSG_KIND_ENGINE);
        assert_eq!(ee_netmsg_message_kind(0x3c), EE_NETMSG_KIND_ENGINE);
        assert_eq!(ee_netmsg_message_kind(0x2c), EE_NETMSG_KIND_NONE);
        assert_eq!(ee_netmsg_message_kind(0x41), EE_NETMSG_KIND_GAME);
        assert_eq!(ee_netmsg_message_kind(0xae), EE_NETMSG_KIND_GAME);
        // EEMEndCinematic: a game message the factory does not build
        assert_eq!(ee_netmsg_message_kind(0x9d), EE_NETMSG_KIND_GAME);
        assert_eq!(ee_netmsg_class_of_type(0x9d), u32::MAX);
        assert_eq!(ee_netmsg_message_kind(0xfd), EE_NETMSG_KIND_GAME);
        for t in [0x00u8, 0x1f, 0x3d, 0x40, 0xfe, 0xff] {
            assert_eq!(ee_netmsg_message_kind(t), EE_NETMSG_KIND_NONE, "{t:#x}");
        }
        assert_eq!(ee_netmsg_class_of_type(0x26), crate::netmsg::engine::EE_NETMSG_NE_COMMUNICATIONS_TICK);
        assert_eq!(ee_netmsg_fixed_size(crate::netmsg::engine::EE_NETMSG_NE_XFER_MESSAGE), 1033);
        assert_eq!(ee_netmsg_fixed_size(crate::netmsg::engine::EE_NETMSG_NE_COMMUNICATIONS_TICK), 0);
    }

    #[test]
    fn units_through_the_abi() {
        let ids = [1u32, 0x205];
        let mut buf = [0u8; 256];
        let mut out = [0i32; units::MAX_BUFFER];
        let n = ee_netmsg_compress_units(&ids, 4, &mut buf);
        assert_eq!(&buf[..n as usize], &[4, 1, 1, 0x41, 2, 5]);
        let k = ee_netmsg_decompress_units(&buf, n, &mut out);
        assert_eq!(&out[..k], &[0x0400_0001, 0x0400_0205]);
        assert_eq!(ee_netmsg_compress_units(&[], 0, &mut buf), 2);
    }

    #[test]
    #[should_panic(expected = "is 4 bytes on the wire")]
    fn a_wrong_member_size_stops() {
        let m = Outgoing {
            header: [0, 0x4c, 0, 0],
            members: vec![Member::Fixed(&[0]), Member::Fixed(&[0, 0]), Member::Fixed(&[0]), Member::Fixed(&[0])],
        };
        export_size(classes::EE_NETMSG_ATTACK_UNIT, &m);
    }
}
