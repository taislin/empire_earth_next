//! `NEMRecord`'s bodies (LLE round 8, from `src/Low-Level Engine/Network Engine/NEMessage.cpp`): the engine
//! messages' one data class. The record's layout, flags and rules were Rust already (ee_sim netmsg ne_records.rs),
//! the wire form too (the codec, netmsg ffi.rs); what moved here is the class's own work over them: the record's
//! allocation and filling, the members' reads, the send-to-all-and-wait id, the response rule, the players' inputs,
//! and the export and import through the codec's slots.
//!
//! The class stays C++ (`lle/NEMessage.h`: the game's servers and clients make and read it); since LLE/UI round 7
//! its members (the record's bytes, the two `UWideString`s, the inputs, now a Rust list) are read in place
//! ([`Native`], NEMessage.cpp gone) and the inputs' calls go by their kind (nemsg.rs). Only the LAN game sends
//! engine messages (single-player games hand objects straight to the physics).

use core::ffi::{c_char, c_void};

use ee_sim::netmsg::ffi::EeNetMsgSlot;
use ee_sim::netmsg::ne_records::{
    ee_netmsg_ne_field, ee_netmsg_ne_type, EeNetMsgNeField, EE_NETMSG_NE_FIELD_BOOL, EE_NETMSG_NE_FIELD_INPUTS,
    EE_NETMSG_NE_FIELD_INTEGER, EE_NETMSG_NE_FIELD_NONE, EE_NETMSG_NE_FIELD_STRING, EE_NETMSG_NE_NONE,
};

/// The record's members and the messages it holds, as the class's statements reach them: [`Native`] in place (the
/// C++ object's members, nemsg.rs' message calls), the unit tests' fake by log.
macro_rules! record_calls {
    ($( fn $name:ident ( $($arg:ident : $ty:ty),* ) $(-> $ret:ty)? ; )*) => {
        /// The class's members and the calls on the messages it holds.
        #[allow(clippy::too_many_arguments, dead_code)]
        pub trait RecordCpp {
            $( fn $name(&mut self, $($arg: $ty),*) $(-> $ret)?; )*
        }

        #[cfg(test)]
        #[allow(clippy::too_many_arguments, clippy::unused_unit)]
        impl RecordCpp for ee_base::shim::ShimFake {
            $( fn $name(&mut self, $($arg: $ty),*) $(-> $ret)? {
                let args: Vec<String> = vec![$(format!("{:?}", $arg)),*];
                $( ee_base::shim::ShimArg::fake($arg, stringify!($name), self); )*
                self.log.push(format!("{}({})", stringify!($name), args.join(", ")));
                let v = self.next(stringify!($name));
                ee_base::shim::ShimFromFake::from_fake(v)
            } )*
        }
    };
}

record_calls! {
    fn message_type(record: usize) -> u8;
    fn set_type(record: usize, message_type: u8);
    fn record_slot(record: usize) -> *mut *mut u8;
    fn bytes_new(size: usize) -> *mut u8;
    fn bytes_delete(bytes: *mut u8);
    fn header_slots(record: usize, slots: *mut EeNetMsgSlot);
    fn string_set(record: usize, ordinal: u32, text: *const c_char);
    fn string_chars(record: usize, ordinal: u32) -> *const c_char;
    fn string_at(record: usize, ordinal: u32) -> usize;
    fn string_import(record: usize, ordinal: u32, data: *const u8);
    fn inputs_size(record: usize) -> usize;
    fn inputs_at(record: usize, index: usize) -> usize;
    fn inputs_back(record: usize) -> usize;
    fn inputs_pop(record: usize);
    fn inputs_push(record: usize, input: usize);
    fn inputs_free(record: usize);
    fn message_type_of(message: usize) -> u8;
    fn message_dereference(message: usize);
    fn message_export(message: usize, data: *mut *mut u8, size: *mut u32);
    fn message_export_size(message: usize) -> u32;
    fn message_from_memory(data: *const u8) -> usize;
    fn record_new(data: *mut u8) -> usize;
}

/// `NEMRecord`'s members after `NEMessage` (lle/NEMessage.h; at nemsg.rs' `RECORD_FIELDS_AT`): the fixed members'
/// block, the two strings (`UWideString` handles), the players' inputs (a Rust list, NULL while empty).
#[repr(C)]
struct Fields {
    record: *mut u8,
    strings: [*mut ee_base::ustring::EeUWideString; 2],
    inputs: *mut Vec<usize>,
}

/// An engine message, `NEMRecord` (lle/NEMessage.h, whose class is a view of this record: no constructor, no
/// destructor): a Rust allocation since game core round 26. NEMessage's reference count and four header bytes, then
/// [`Fields`]: the fixed members' block, the two strings (`UWideString`s: their Rust states' handles), the players'
/// inputs. The last `Dereference` frees it (nemsg.rs `release`, by the kind).
#[repr(C)]
pub struct EeNeRecordObj {
    pub reference_count: u32,
    pub message_type: u8,
    pub for_specific_slot: u8,
    pub originating_slot: u8,
    pub reserved: u8,
    pub record: *mut u8,
    pub strings: [ee_base::ustring::EeUWideStringObj; 2],
    pub player_inputs: *mut c_void,
}

const _: () = assert!(
    core::mem::offset_of!(EeNeRecordObj, message_type) == super::nemsg::TYPE_AT
        && core::mem::offset_of!(EeNeRecordObj, record) == super::nemsg::RECORD_FIELDS_AT
        && core::mem::offset_of!(EeNeRecordObj, player_inputs)
            == super::nemsg::RECORD_FIELDS_AT + core::mem::offset_of!(Fields, inputs)
);

/// The bare record (`NEMessage(type)`: one reference, no slots; no block yet, two empty strings, no inputs).
fn alloc(message_type: u8) -> usize {
    let s = ee_base::ustring::EeUWideStringObj::new;
    Box::into_raw(Box::new(EeNeRecordObj {
        reference_count: 1,
        message_type,
        for_specific_slot: 0xff,
        originating_slot: 0xff,
        reserved: 0,
        record: core::ptr::null_mut(),
        strings: [s(), s()],
        player_inputs: core::ptr::null_mut(),
    })) as usize
}

/// `new NEMRecord(data)` (the factory's): the type at `data[1]`, then the import.
///
/// # Safety
/// `data` holds a received message of an engine type.
pub unsafe fn new_from(data: *mut u8) -> usize {
    let m = alloc(0xff);
    // SAFETY: the new record, the caller's bytes
    unsafe { construct_from(&mut Native, m, data) };
    m
}

/// `new NEMRecord(type, {values}, {strings})`.
///
/// # Safety
/// `strings` are C texts.
pub unsafe fn new_filled(message_type: u8, values: &[i64], strings: &[*const c_char]) -> usize {
    let m = alloc(message_type);
    // SAFETY: the new record (its type set)
    unsafe { fill(&mut Native, m, values, strings) };
    m
}

/// `delete` of an engine record (its last reference): `~NEMRecord`, the strings and the record freed.
///
/// # Safety
/// `m` is a record [`alloc`] made, not used again.
pub unsafe fn free(m: usize) {
    destruct(&mut Native, m);
    // SAFETY: the caller's contract
    unsafe {
        let mut r = Box::from_raw(m as *mut EeNeRecordObj);
        for s in r.strings.iter_mut() {
            s.free();
        }
    }
}

/// The class's members in place and the messages' calls by their kind (nemsg.rs).
pub struct Native;

fn fields_mut<'a>(record: usize) -> &'a mut Fields {
    // SAFETY: a live record's fields block
    unsafe { &mut *((record + super::nemsg::RECORD_FIELDS_AT) as *mut Fields) }
}

#[allow(clippy::mut_from_ref)]
fn inputs<'a>(record: usize) -> &'a mut Vec<usize> {
    let f = fields_mut(record);
    if f.inputs.is_null() {
        f.inputs = Box::into_raw(Box::default());
    }
    // SAFETY: a live record's list: made on first use, freed by the destructor
    unsafe { &mut *f.inputs }
}

/// `mRecord`, the fixed members' block.
pub fn record_block(record: usize) -> *mut u8 {
    fields_mut(record).record
}

fn string_of(record: usize, ordinal: u32) -> *mut ee_base::ustring::EeUWideString {
    fields_mut(record).strings[ordinal as usize]
}

/// `GetNumberOfPlayerInputs()`.
pub fn input_count(record: usize) -> usize {
    Native.inputs_size(record)
}

/// `mPlayerInputs[index]`.
pub fn input_at(record: usize, index: usize) -> usize {
    Native.inputs_at(record, index)
}

impl RecordCpp for Native {
    fn message_type(&mut self, record: usize) -> u8 {
        super::nemsg::message_type(record)
    }
    fn set_type(&mut self, record: usize, message_type: u8) {
        super::nemsg::set_message_type(record, message_type)
    }
    fn record_slot(&mut self, record: usize) -> *mut *mut u8 {
        core::ptr::from_mut(&mut fields_mut(record).record)
    }
    fn bytes_new(&mut self, size: usize) -> *mut u8 {
        super::nemsg::bytes_new(size)
    }
    fn bytes_delete(&mut self, bytes: *mut u8) {
        super::nemsg::bytes_delete(bytes)
    }
    fn header_slots(&mut self, record: usize, slots: *mut EeNetMsgSlot) {
        // SAFETY: the header's four bytes; room for four slots
        let (header, out) = unsafe {
            (&mut *((record + super::nemsg::TYPE_AT) as *mut [u8; 4]), &mut *(slots as *mut [EeNetMsgSlot; 4]))
        };
        ee_sim::netmsg::ne_records::ee_netmsg_header_slots(header, out);
    }
    fn string_set(&mut self, record: usize, ordinal: u32, text: *const c_char) {
        // SAFETY: a live string, a C text
        unsafe {
            if let Some(r) = string_of(record, ordinal).as_mut() {
                let bytes = if text.is_null() { &[][..] } else { core::ffi::CStr::from_ptr(text).to_bytes() };
                r.assign_bytes(bytes);
            }
        }
    }
    fn string_chars(&mut self, record: usize, ordinal: u32) -> *const c_char {
        // SAFETY: a live string
        unsafe { string_of(record, ordinal).as_ref().map_or(core::ptr::null(), |r| r.string) }
    }
    fn string_at(&mut self, record: usize, ordinal: u32) -> usize {
        core::ptr::from_ref(&fields_mut(record).strings[ordinal as usize]) as usize
    }
    fn string_import(&mut self, record: usize, ordinal: u32, data: *const u8) {
        // SAFETY: a live string, received bytes
        unsafe { ee_base::ustring::ee_uwstring_import(string_of(record, ordinal), data) };
    }
    fn inputs_size(&mut self, record: usize) -> usize {
        let p = fields_mut(record).inputs;
        if p.is_null() {
            0
        } else {
            // SAFETY: the list when there is one
            unsafe { (*p).len() }
        }
    }
    fn inputs_at(&mut self, record: usize, index: usize) -> usize {
        inputs(record)[index]
    }
    fn inputs_back(&mut self, record: usize) -> usize {
        *inputs(record).last().expect("an input")
    }
    fn inputs_pop(&mut self, record: usize) {
        inputs(record).pop();
    }
    fn inputs_push(&mut self, record: usize, input: usize) {
        inputs(record).push(input)
    }
    fn inputs_free(&mut self, record: usize) {
        let f = fields_mut(record);
        if !f.inputs.is_null() {
            // SAFETY: a live record's member: the list freed once
            drop(unsafe { Box::from_raw(f.inputs) });
            f.inputs = core::ptr::null_mut();
        }
    }
    fn message_type_of(&mut self, message: usize) -> u8 {
        super::nemsg::message_type(message)
    }
    fn message_dereference(&mut self, message: usize) {
        super::nemsg::release(message)
    }
    fn message_export(&mut self, message: usize, data: *mut *mut u8, size: *mut u32) {
        // SAFETY: the caller's outs
        unsafe { super::nemsg::export(message, &mut *data, &mut *size) }
    }
    fn message_export_size(&mut self, message: usize) -> u32 {
        super::nemsg::export_size(message)
    }
    fn message_from_memory(&mut self, data: *const u8) -> usize {
        // SAFETY: received bytes
        unsafe { super::nemsg::convert_memory(data as *mut u8) as usize }
    }
    fn record_new(&mut self, data: *mut u8) -> usize {
        // SAFETY: received bytes of an engine type
        unsafe { new_from(data) }
    }
}

/// `kErrorOK`, `kErrorBadPath`, `kErrorBeyondEnd`.
const OK: i32 = 0;
/// (round 8 had 0x10 and 6, kErrorNotReadable and kErrorBusy: tests/net's ne_message_test golden has the original's)
const BAD_PATH: i32 = ee_base::lle_enums::ESError::kErrorBadPath as i32;
const BEYOND_END: i32 = ee_base::lle_enums::ESError::kErrorBeyondEnd as i32;
/// The codec's slots: the header's 4 and the members'.
pub const SLOTS: usize = 12;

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

/// `NEMRecord(inData)`'s body: the type at `data[1]` sizes the zeroed record, then the import.
///
/// # Safety
/// `data` holds a received message of an engine type.
pub unsafe fn construct_from<C: RecordCpp>(c: &mut C, record: usize, data: *mut u8) {
    let t = unsafe { *data.add(1) };
    c.set_type(record, t);
    let size = ee_netmsg_ne_type(t).record_size as usize + 1;
    let bytes = c.bytes_new(size);
    unsafe {
        core::ptr::write_bytes(bytes, 0, size);
        *c.record_slot(record) = bytes;
        import(c, record, data);
    }
}

/// `Fill`: the zeroed record, then the fixed members in record order (an integer truncated to its member's size, a
/// bool as != 0) and the strings in theirs; every value and string must be used.
///
/// # Safety
/// `record` is the C++ object under construction (its type set).
pub unsafe fn fill<C: RecordCpp>(c: &mut C, record: usize, values: &[i64], strings: &[*const c_char]) {
    let t = c.message_type(record);
    let ty = ee_netmsg_ne_type(t);
    verify(ty.class_id != u32::MAX, c"theType.class_id != 0xffffffffu");
    let size = ty.record_size as usize + 1;
    let bytes = c.bytes_new(size);
    unsafe {
        core::ptr::write_bytes(bytes, 0, size);
        *c.record_slot(record) = bytes;
    }
    let (mut v, mut s) = (values.iter(), strings.iter());
    let (mut v_left, mut s_left) = (values.len(), strings.len());
    for i in 0..ty.fields {
        let f = field(t, i);
        if f.kind == EE_NETMSG_NE_FIELD_STRING && s_left > 0 {
            s_left -= 1;
            c.string_set(record, f.offset, *s.next().expect("a string"));
        } else if (f.kind == EE_NETMSG_NE_FIELD_INTEGER || f.kind == EE_NETMSG_NE_FIELD_BOOL) && v_left > 0 {
            v_left -= 1;
            let mut value = *v.next().expect("a value");
            if f.kind == EE_NETMSG_NE_FIELD_BOOL {
                value = (value != 0) as i64;
            }
            let le = value.to_le_bytes();
            // SAFETY: the member lies inside the record (ne_records.rs' layout)
            unsafe { core::ptr::copy_nonoverlapping(le.as_ptr(), bytes.add(f.offset as usize), f.size as usize) };
        }
    }
    verify(v_left == 0 && s_left == 0, c"inValue == inValuesEnd && inString == inStringsEnd");
}

/// `Field`: member `index`'s bytes (its kind and size verified).
pub fn field_at<C: RecordCpp>(c: &mut C, record: usize, index: u32, size: usize) -> *mut u8 {
    let f = field(c.message_type(record), index);
    verify(
        f.kind != EE_NETMSG_NE_FIELD_NONE && f.size as usize == size && size != 0,
        c"theField.kind != EE_NETMSG_NE_FIELD_NONE && theField.size == inSize && inSize != 0",
    );
    // SAFETY: the record's member
    unsafe { (*c.record_slot(record)).add(f.offset as usize) }
}

fn get_u32<C: RecordCpp>(c: &mut C, record: usize, index: u32) -> u32 {
    let p = field_at(c, record, index, 4);
    // SAFETY: a 4-byte member
    unsafe { core::ptr::read_unaligned(p as *const u32) }
}

/// `Value`: member `index` zero-extended; the inputs' count; a block's address.
pub fn value<C: RecordCpp>(c: &mut C, record: usize, index: u32) -> usize {
    let f = field(c.message_type(record), index);
    if f.kind == EE_NETMSG_NE_FIELD_INPUTS {
        return c.inputs_size(record);
    }
    if f.size as usize > 8 {
        return field_at(c, record, index, f.size as usize) as usize;
    }
    let p = field_at(c, record, index, f.size as usize);
    let mut v = [0u8; 8];
    // SAFETY: the member's bytes
    unsafe { core::ptr::copy_nonoverlapping(p, v.as_mut_ptr(), f.size as usize) };
    u64::from_le_bytes(v) as usize
}

/// `GetString`: member `index`'s string (its kind verified), as the C++ object's address.
pub fn string<C: RecordCpp>(c: &mut C, record: usize, index: u32) -> usize {
    let f = field(c.message_type(record), index);
    verify(f.kind == EE_NETMSG_NE_FIELD_STRING, c"theField.kind == EE_NETMSG_NE_FIELD_STRING");
    c.string_at(record, f.offset)
}

/// `~NEMRecord`: every player input released (from the last), the record freed.
pub fn destruct<C: RecordCpp>(c: &mut C, record: usize) {
    while c.inputs_size(record) > 0 {
        let input = c.inputs_back(record);
        c.message_dereference(input);
        c.inputs_pop(record);
    }
    c.inputs_free(record);
    // SAFETY: the record's member
    let bytes = unsafe { *c.record_slot(record) };
    c.bytes_delete(bytes);
}

/// `GetSendToAllAndWaitMessageID`: the type's id member, if it has one.
pub fn s2aw_id<C: RecordCpp>(c: &mut C, record: usize, out: &mut u32) -> bool {
    let ty = ee_netmsg_ne_type(c.message_type(record));
    if ty.s2aw_field == EE_NETMSG_NE_NONE {
        return false;
    }
    *out = get_u32(c, record, ty.s2aw_field as u32) as u32;
    true
}

/// `SetSendToAllAndWaitMessageID`.
pub fn set_s2aw_id<C: RecordCpp>(c: &mut C, record: usize, id: u32) {
    let ty = ee_netmsg_ne_type(c.message_type(record));
    if ty.s2aw_field != EE_NETMSG_NE_NONE {
        let p = field_at(c, record, ty.s2aw_field as u32, 4);
        // SAFETY: a 4-byte member
        unsafe { core::ptr::write_unaligned(p as *mut u32, id as u32) };
    }
}

/// `IsResponse`: the type's rule (a tick and the response for its tick, a pause or an unpause and the response with
/// its unique id).
pub fn is_response<C: RecordCpp>(c: &mut C, record: usize, other: usize) -> bool {
    let ty = ee_netmsg_ne_type(c.message_type(record));
    ty.response_type != 0
        && c.message_type_of(other) == ty.response_type
        && get_u32(c, record, ty.response_mine as u32) == get_u32(c, other, ty.response_theirs as u32)
}

/// `AddPlayerInput`: at most 255.
pub fn add_player_input<C: RecordCpp>(c: &mut C, record: usize, input: usize) -> i32 {
    if c.inputs_size(record) < 255 {
        c.inputs_push(record, input);
        return OK;
    }
    BAD_PATH
}

/// `GetPlayerInput`.
pub fn player_input<C: RecordCpp>(c: &mut C, record: usize, index: u32, out: &mut usize) -> i32 {
    if (index as usize) < c.inputs_size(record) {
        *out = c.inputs_at(record, index as usize);
        return OK;
    }
    BEYOND_END
}

/// The codec's slots (`CodecSlots`): the header, then the wire members (a fixed one in the record, a string's
/// bytes, the inputs: each exported, `buffers` keeping their exports, or only sized); the slot count.
fn codec_slots<C: RecordCpp>(
    c: &mut C,
    record: usize,
    slots: &mut [EeNetMsgSlot; SLOTS],
    class: &mut u32,
    parts: &mut Vec<EeNetMsgSlot>,
    mut buffers: Option<&mut Vec<*mut u8>>,
) -> usize {
    let t = c.message_type(record);
    let ty = ee_netmsg_ne_type(t);
    *class = ty.class_id;
    c.header_slots(record, slots.as_mut_ptr());
    let bytes = unsafe { *c.record_slot(record) };
    for i in 0..ty.wire_fields {
        let f = field(t, i);
        let mut slot = EeNetMsgSlot { data: bytes.wrapping_add(f.offset as usize), size: f.size, count: 0, offset: 0 };
        if f.kind == EE_NETMSG_NE_FIELD_STRING {
            let text = c.string_chars(record, f.offset);
            // SAFETY: the string's characters
            let len = unsafe { core::ffi::CStr::from_ptr(text) }.to_bytes().len();
            slot = EeNetMsgSlot { data: text as *mut u8, size: len as u32, count: 0, offset: 0 };
        } else if f.kind == EE_NETMSG_NE_FIELD_INPUTS {
            parts.clear();
            for k in 0..c.inputs_size(record) {
                let input = c.inputs_at(record, k);
                let mut part = EeNetMsgSlot { data: core::ptr::null_mut(), size: 0, count: 0, offset: 0 };
                if let Some(b) = buffers.as_deref_mut() {
                    let (mut data, mut size) = (core::ptr::null_mut::<u8>(), 0 as u32);
                    c.message_export(input, &mut data, &mut size);
                    b.push(data);
                    part.data = data;
                    part.size = size as u32;
                } else {
                    part.size = c.message_export_size(input) as u32;
                }
                parts.push(part);
            }
            let data = if parts.is_empty() { core::ptr::null_mut() } else { parts.as_mut_ptr().cast::<u8>() };
            slot = EeNetMsgSlot { data, size: 0, count: parts.len() as u32, offset: 0 };
        }
        slots[4 + i as usize] = slot;
    }
    4 + ty.wire_fields as usize
}

fn empty_slots() -> [EeNetMsgSlot; SLOTS] {
    core::array::from_fn(|_| EeNetMsgSlot { data: core::ptr::null_mut(), size: 0, count: 0, offset: 0 })
}

/// `ExportSize`.
pub fn export_size<C: RecordCpp>(c: &mut C, record: usize) -> u32 {
    let mut slots = empty_slots();
    let (mut parts, mut class) = (Vec::new(), 0u32);
    let n = codec_slots(c, record, &mut slots, &mut class, &mut parts, None);
    // SAFETY: the slots point at the live members
    unsafe { ee_sim::netmsg::ffi::ee_netmsg_export_size(class, slots.as_ptr(), n) as u32 }
}

/// `ExportMessage`: a new buffer of the message's size, the message exported into it (the inputs' exports freed).
pub fn export<C: RecordCpp>(c: &mut C, record: usize, out_data: &mut *mut u8, out_size: &mut u32) {
    let mut slots = empty_slots();
    let (mut parts, mut buffers, mut class) = (Vec::new(), Vec::new(), 0u32);
    let n = codec_slots(c, record, &mut slots, &mut class, &mut parts, Some(&mut buffers));
    // SAFETY: the slots point at the live members; `data` has `size` bytes
    unsafe {
        let size = ee_sim::netmsg::ffi::ee_netmsg_export_size(class, slots.as_ptr(), n);
        let data = c.bytes_new(size as usize);
        *out_data = data;
        *out_size = ee_sim::netmsg::ffi::ee_netmsg_export(class, slots.as_ptr(), n, data, size as usize);
    }
    for b in buffers {
        c.bytes_delete(b);
    }
}

/// `ImportMessage`: the fixed members into the record, the strings imported, the inputs built (each by the
/// factory) and added.
///
/// # Safety
/// `data` holds a received message of the record's type.
pub unsafe fn import<C: RecordCpp>(c: &mut C, record: usize, data: *mut u8) {
    verify(!data.is_null(), c"inPayloadPointer != NULL");
    let mut slots = empty_slots();
    let (mut parts, mut class) = (Vec::new(), 0u32);
    let n = codec_slots(c, record, &mut slots, &mut class, &mut parts, None);
    unsafe { ee_sim::netmsg::ffi::ee_netmsg_import(class, data, slots.as_mut_ptr(), n) };
    let t = c.message_type(record);
    for (i, slot) in slots.iter().enumerate().take(n).skip(4) {
        let f = field(t, i as u32 - 4);
        let at = data.wrapping_add(slot.offset as usize);
        if f.kind == EE_NETMSG_NE_FIELD_STRING {
            c.string_import(record, f.offset, at);
        } else if f.kind == EE_NETMSG_NE_FIELD_INPUTS {
            // the codec walks the inputs; each is built by the factory and added (`NetMsgBuildInput`)
            let mut each = |input_data: *const u8| -> u32 {
                let m = c.message_from_memory(input_data);
                if m == 0 {
                    return 0;
                }
                c.inputs_push(record, m);
                c.message_export_size(m) as u32
            };
            // SAFETY: the received list; the closure handles each input pointer
            unsafe { ee_sim::netmsg::ffi::ee_netmsg_inputs_import(at, &mut each) };
        }
    }
}

/// `BuildNEMessage`: a record for an engine type, else the verify (NULL).
///
/// # Safety
/// `data` holds a received message.
pub unsafe fn build<C: RecordCpp>(c: &mut C, data: *mut u8) -> usize {
    if ee_netmsg_ne_type(unsafe { *data.add(1) }).class_id != u32::MAX {
        return c.record_new(data);
    }
    verify_at(false, 227, c"\"Undefined message type\" == NULL");
    0
}

#[cfg(not(test))]
mod ffi {
    use super::Native as Ffi;
    use super::*;

    /// `BuildNEMessage`.
    ///
    /// # Safety
    /// `data` holds a received message.
    pub unsafe extern "C" fn ee_ne_record_build(data: *mut u8) -> *mut c_void {
        unsafe { build(&mut Ffi, data) as *mut c_void }
    }
}

#[cfg(not(test))]
pub(crate) use ffi::ee_ne_record_build;

#[cfg(test)]
mod tests {
    use super::*;
    use ee_base::shim::ShimFake;

    #[test]
    fn inputs_are_capped_at_255_and_read_by_index() {
        let mut c = ShimFake::default();
        c.answer("inputs_size", &[3, 255, 3]);
        assert_eq!(add_player_input(&mut c, 1, 9), OK);
        assert_eq!(add_player_input(&mut c, 1, 9), BAD_PATH);
        c.answer("inputs_at", &[0x44]);
        let mut out = 0;
        assert_eq!(player_input(&mut c, 1, 2, &mut out), OK);
        assert_eq!(out, 0x44);
        c.answer("inputs_size", &[3]);
        assert_eq!(player_input(&mut c, 1, 3, &mut out), BEYOND_END);
        assert_eq!(c.count("inputs_push"), 1);
    }

    #[test]
    fn the_destructor_releases_the_inputs_from_the_last() {
        let mut c = ShimFake::default();
        c.answer("inputs_size", &[2, 1, 0]);
        c.answer("inputs_back", &[7, 6]);
        let mut slot: *mut u8 = 0x99 as *mut u8;
        c.answer("record_slot", &[&mut slot as *mut _ as i64]);
        destruct(&mut c, 1);
        let calls: Vec<&str> = c.log.iter().map(|l| l.as_str()).filter(|l| !l.starts_with("inputs_size")).collect();
        assert_eq!(
            calls,
            [
                "inputs_back(1)",
                "message_dereference(7)",
                "inputs_pop(1)",
                "inputs_back(1)",
                "message_dereference(6)",
                "inputs_pop(1)",
                "inputs_free(1)",
                "record_slot(1)",
                "bytes_delete(0x99)"
            ]
        );
    }

    #[test]
    fn filling_truncates_integers_and_normalises_bools() {
        // the client connection request (0x22): its fixed members and strings per ne_records.rs
        let t = 0x22u8;
        let ty = ee_netmsg_ne_type(t);
        assert_ne!(ty.class_id, u32::MAX);
        let mut record = vec![0xaau8; ty.record_size as usize + 1];
        let mut slot: *mut u8 = core::ptr::null_mut();
        let mut c = ShimFake::default();
        c.answer("message_type", &[t as i64]);
        c.answer("bytes_new", &[record.as_mut_ptr() as i64]);
        c.answer("record_slot", &[&mut slot as *mut _ as i64]);
        let ints: Vec<i64> = (0..ty.fields)
            .filter(|&i| matches!(field(t, i).kind, EE_NETMSG_NE_FIELD_INTEGER | EE_NETMSG_NE_FIELD_BOOL))
            .map(|i| 0x1_0000_0000 + i as i64 + 2)
            .collect();
        let names = [c"a".as_ptr(), c"b".as_ptr()];
        let strings: Vec<*const c_char> = (0..ty.fields)
            .filter(|&i| field(t, i).kind == EE_NETMSG_NE_FIELD_STRING)
            .enumerate()
            .map(|(k, _)| names[k])
            .collect();
        unsafe { fill(&mut c, 1, &ints, &strings) };
        assert_eq!(slot, record.as_mut_ptr());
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
        assert_eq!(c.count("string_set"), strings.len());
    }
}
