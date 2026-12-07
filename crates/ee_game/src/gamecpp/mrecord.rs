//! The game messages' C++ class over the Rust codec (game core lane, round 10, lane C; was EEMRecord.cpp's bodies):
//! EEMessage's export, export size and import over its codec slots, and EEMRecord's constructors (a sender's values
//! into the record's members: ee_netmsg records.rs's layout), member access, rules, codec slots and import. Each C++
//! call or member is a one-statement case of EEMessageCapture.cpp's `EECore10OpC3` (p the message as an
//! NEMessage*).
//!
//! The wire is ee_sim netmsg's; this is the C++ object's side of it (its record bytes, its string, its list).

use std::ffi::{c_void, CStr};

use ee_sim::message_ids::EEMessageID;

use crate::app::game_options::{EeAppOptionsFields, EeAppOptionsPlayerFields};

use ee_sim::netmsg::ffi::{
    ee_netmsg_export, ee_netmsg_export_size, ee_netmsg_fixed_size, ee_netmsg_import, EeNetMsgSlot,
};
use ee_sim::netmsg::records::{
    ee_netmsg_record_class, ee_netmsg_record_field, ee_netmsg_record_member, ee_netmsg_record_rules,
    EeNetMsgRecordField, EE_NETMSG_RECORD_FIELD_BLOB, EE_NETMSG_RECORD_FIELD_BOOL, EE_NETMSG_RECORD_FIELD_FLOAT,
    EE_NETMSG_RECORD_FIELD_INTEGER, EE_NETMSG_RECORD_FIELD_LIST, EE_NETMSG_RECORD_FIELD_NONE,
    EE_NETMSG_RECORD_FIELD_RAW, EE_NETMSG_RECORD_FIELD_STRING,
};

use crate::screens::game_actions::{EeScreensGaValue, EE_SCREENS_GA_VALUE_FLOAT, EE_SCREENS_GA_VALUE_POINT};

use super::P;

/// The codec's slots a message hands over (kNetMsgMaxSlots).
const MR_MAX_SLOTS: usize = 32;
/// EEMRecord::mRecord's size (EE_NETMSG_RECORD_BYTES).
pub(crate) const MR_RECORD_BYTES: usize = 64;

/// A sender's value for one member (EEMRecordValue, ee/EEMessage.h: its layout).
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct EeGamecppMrValue {
    pub integer: i64,
    pub floats: [f32; 3],
    pub is_float: bool,
    pub string: *const c_void,
    pub list: *const u8,
    pub list_count: usize,
    pub list_element: usize,
}

fn empty_slots() -> [EeNetMsgSlot; MR_MAX_SLOTS] {
    [EeNetMsgSlot { data: std::ptr::null_mut(), size: 0, count: 0, offset: 0 }; MR_MAX_SLOTS]
}

fn verify(ok: bool, line: i64) {
    if !ok {
        crate::gamecpp::gameops_direct::verify(0, &[0, line], &[]);
    }
}

fn message_type(m: P) -> u8 {
    crate::lle::nemsg::message_type(m)
}

// EEMRecord's members in place (ee/EEMessage.h; EEMessage.cpp asserts the places): EEMessage's selection id and
// send-when-out flag right after NEMessage's four header bytes, the record at the next pointer boundary (its
// `alignas(8)`), then the string (a `UWideString`, its Rust state's pointer) and the list.
/// `EEMessage::mFastSelectionID`'s offset (then `mCanSendWhenOut`).
pub(crate) const FAST_ID_AT: usize = crate::lle::nemsg::TYPE_AT + 4;
/// `EEMRecord::mRecord`'s offset.
pub(crate) const RECORD_AT: usize = (FAST_ID_AT + 2 + 7) & !7;
/// `EEMRecord::mString`'s offset.
pub(crate) const STRING_AT: usize = RECORD_AT + MR_RECORD_BYTES;

pub(crate) fn record(m: P) -> *mut u8 {
    (m + RECORD_AT) as *mut u8
}

/// `&m->mFastSelectionID`.
pub(crate) fn fast_id(m: P) -> *mut u8 {
    (m + FAST_ID_AT) as *mut u8
}

/// `&m->mString` (a `UWideString`).
pub(crate) fn string(m: P) -> P {
    m + STRING_AT
}

/// `EEMRecord::mList`'s offset: the list's bytes, a Rust `Vec<u8>` (NULL until first used).
pub(crate) const LIST_AT: usize = STRING_AT + std::mem::size_of::<*const c_void>();

fn list_slot(m: P) -> *mut *mut Vec<u8> {
    (m + LIST_AT) as *mut *mut Vec<u8>
}

#[allow(clippy::mut_from_ref)]
fn list_mut<'a>(m: P) -> &'a mut Vec<u8> {
    // SAFETY: a live record's list: made on first use, freed by its destructor (ee_gamecpp_mrecord_list_free)
    unsafe {
        let slot = list_slot(m);
        if (*slot).is_null() {
            *slot = Box::into_raw(Box::default());
        }
        &mut **slot
    }
}

/// The list's bytes and their count (NULL and 0 when empty: `mList.empty() ? NULL : &mList[0]`).
pub fn list_bytes(m: P) -> (*mut u8, usize) {
    // SAFETY: a live record's list
    let list = unsafe { *list_slot(m) };
    // SAFETY: a list this module made
    match unsafe { list.as_mut() } {
        Some(l) if !l.is_empty() => (l.as_mut_ptr(), l.len()),
        _ => (std::ptr::null_mut(), 0),
    }
}

/// `mList.assign(bytes)`.
pub fn list_assign_slice(m: P, bytes: &[u8]) {
    let list = list_mut(m);
    list.clear();
    list.extend_from_slice(bytes);
}

/// A game message, `EEMRecord` (ee/EEMessage.h, whose class is a view of this record: no constructor, no
/// destructor): a Rust allocation since game core round 26. NEMessage's reference count and four header bytes,
/// EEMessage's selection id and send-when-out flag, the record's members (at a pointer boundary), the type's string
/// (a `UWideString`: its Rust state's handle) and its list (a Rust byte list, NULL until used). The last
/// `Dereference` frees it (nemsg.rs `release`, by the kind).
#[repr(C)]
pub struct EeGamecppMRecord {
    pub reference_count: u32,
    pub message_type: u8,
    pub for_specific_slot: u8,
    pub originating_slot: u8,
    pub reserved: u8,
    pub fast_selection_id: u8,
    pub can_send_when_out: bool,
    /// EE_NETMSG_RECORD_BYTES (as `u64`s: the pointer boundary on every ABI)
    pub record: [u64; 8],
    pub string: ee_base::ustring::EeUWideStringObj,
    pub list: *mut c_void,
}

const _: () = assert!(
    std::mem::offset_of!(EeGamecppMRecord, fast_selection_id) == FAST_ID_AT
        && std::mem::offset_of!(EeGamecppMRecord, record) == RECORD_AT
        && std::mem::offset_of!(EeGamecppMRecord, string) == STRING_AT
        && std::mem::offset_of!(EeGamecppMRecord, list) == LIST_AT
);

/// The bare record of a type (`EEMessage(type, flag)`: one reference, no slots, the rest zero).
fn alloc_record(kind: u8, can_send_when_out: bool) -> P {
    Box::into_raw(Box::new(EeGamecppMRecord {
        reference_count: 1,
        message_type: kind,
        for_specific_slot: 0xff,
        originating_slot: 0xff,
        reserved: 0,
        fast_selection_id: 0,
        can_send_when_out,
        record: [0; MR_RECORD_BYTES / 8],
        string: ee_base::ustring::EeUWideStringObj::new(),
        list: std::ptr::null_mut(),
    })) as P
}

/// `new EEMRecord(data)`, the factory's: the type at `data[1]`, no send flag, then the import.
///
/// # Safety
/// `data` holds a received game message.
pub unsafe fn new_record_from(data: *mut u8) -> P {
    // SAFETY: the received bytes' type
    let m = alloc_record(unsafe { *data.add(1) }, false);
    // SAFETY: the record's bytes
    unsafe { std::ptr::write_bytes(record(m), 0, MR_RECORD_BYTES) };
    verify(!data.is_null(), 205);
    list_mut(m).clear();
    let mut slots = empty_slots();
    let (class, n) = fill_slots(m, &mut slots);
    // SAFETY: the received bytes and the slots
    unsafe { ee_netmsg_import(class, data, slots.as_mut_ptr(), n) };
    for (i, slot) in slots.iter().enumerate().take(n).skip(5) {
        let f = ee_netmsg_record_field(class, i as u32 - 4);
        // SAFETY: the member's place in the received bytes
        unsafe {
            let from = data.add(slot.offset as usize);
            match f.kind {
                EE_NETMSG_RECORD_FIELD_STRING => {
                    ee_base::ustring::ee_uwstring_import(wide_state(string(m)), from);
                }
                EE_NETMSG_RECORD_FIELD_LIST => {
                    let count = (slot.count * f.size) as usize;
                    list_assign_slice(m, if count == 0 { &[] } else { std::slice::from_raw_parts(from, count) });
                }
                EE_NETMSG_RECORD_FIELD_BLOB => {
                    let count = slot.count as usize;
                    list_assign_slice(m, if count == 0 { &[] } else { std::slice::from_raw_parts(from, count) });
                }
                _ => {}
            }
        }
    }
    m
}

/// `delete` of a game record (its last reference): the list, the string and the record freed.
///
/// # Safety
/// `m` is a record [`alloc_record`] made, not used again.
pub unsafe fn free_record(m: P) {
    let slot = list_slot(m);
    // SAFETY: the caller's contract
    unsafe {
        if !(*slot).is_null() {
            drop(Box::from_raw(*slot));
            *slot = std::ptr::null_mut();
        }
        let mut r = Box::from_raw(m as *mut EeGamecppMRecord);
        r.string.free();
    }
}

/// A `UWideString`'s Rust state (its one member).
pub(crate) fn wide_state(s: P) -> *mut ee_base::ustring::EeUWideString {
    // SAFETY: a live UWideString's member
    unsafe { *(s as *const *mut ee_base::ustring::EeUWideString) }
}

/// The C text's pointer and length.
fn c_text(text: P) -> (*mut u8, u32) {
    // SAFETY: a C string the C++ answered
    let n = unsafe { CStr::from_ptr(text as *const std::ffi::c_char) }.to_bytes().len();
    (text as *mut u8, n as u32)
}

// ---- EEMessage's codec (p the message: its slots, EEMRecord's)

/// EEMRecord::GetCodecSlots: the header's four slots, the fast selection id, then each wire member (the string's
/// text, the list's records, the blob's bytes, the record's members).
pub(crate) fn fill_slots(m: P, slots: &mut [EeNetMsgSlot; MR_MAX_SLOTS]) -> (u32, usize) {
    let class = ee_netmsg_record_class(message_type(m));
    // SAFETY: the message's header bytes; room for the four slots
    let header = unsafe { &mut *((m + crate::lle::nemsg::TYPE_AT) as *mut [u8; 4]) };
    let head_slots: &mut [EeNetMsgSlot; 4] = (&mut slots[..4]).try_into().unwrap();
    ee_sim::netmsg::ne_records::ee_netmsg_header_slots(header, head_slots);
    slots[4] = EeNetMsgSlot { data: fast_id(m), size: 1, count: 0, offset: 0 };
    let rec = record(m);
    let mut n = 5;
    loop {
        let f = ee_netmsg_record_field(class, n as u32 - 4);
        if f.kind == EE_NETMSG_RECORD_FIELD_NONE {
            break;
        }
        // SAFETY: an offset inside the record
        let mut slot = EeNetMsgSlot { data: unsafe { rec.add(f.offset as usize) }, size: f.size, count: 0, offset: 0 };
        if f.kind == EE_NETMSG_RECORD_FIELD_STRING {
            let (data, size) = c_text(super::wstr::obj(string(m)).string() as P);
            slot = EeNetMsgSlot { data, size, count: 0, offset: 0 };
        } else if f.kind == EE_NETMSG_RECORD_FIELD_LIST || f.kind == EE_NETMSG_RECORD_FIELD_BLOB {
            let (data, bytes) = list_bytes(m);
            let bytes = bytes as u32;
            slot.data = data;
            slot.size = if f.kind == EE_NETMSG_RECORD_FIELD_LIST { f.size } else { bytes };
            slot.count = if f.kind == EE_NETMSG_RECORD_FIELD_LIST { bytes / f.size } else { 0 };
        }
        slots[n] = slot;
        n += 1;
    }
    (class, n)
}

/// `EEMRecord::Execute` (`framing` 0), `EEMessage::ExecuteSelectionMessage` (1), `ExecuteMessage` (2): the
/// type's body (ee_netmsg bodies.rs) over the record and its list (was EEMessage.cpp's EENetMsgExecute).
pub fn execute(m: P, framing: u8) {
    let fast = fast_id(m);
    let (list, len) = list_bytes(m);
    // SAFETY: a live game record: its selection id, record and list
    unsafe {
        let host: ee_sim::netmsg::bodies::EeNetMsgHostFn = |op, call| {
            super::msg_host::ee_gamecpp_netmsg_host(op, (call as *mut ee_sim::netmsg::bodies::EeNetMsgCall).cast())
        };
        let rec = &mut *record(m).cast::<[u8; ee_sim::netmsg::records::EE_NETMSG_RECORD_BYTES]>();
        let list_slice = if len == 0 { &[] } else { core::slice::from_raw_parts(list, len) };
        ee_sim::netmsg::bodies::ee_netmsg_execute(
            host,
            m as u64,
            message_type(m),
            crate::lle::nemsg::originating_slot(m),
            *fast,
            rec,
            list_slice,
            framing,
        )
    }
}

/// EEMessage::ExportMessage: the codec's bytes in a new[] block (the caller deletes it), and their size.
pub fn export(m: P, out: &mut *mut u8, out_size: &mut u32) {
    let mut slots = empty_slots();
    let (class, n) = fill_slots(m, &mut slots);
    // SAFETY: the message's slots; the block of `size` bytes
    unsafe {
        let size = ee_netmsg_export_size(class, slots.as_ptr(), n);
        let data = crate::lle::nemsg::bytes_new(size as usize);
        *out = data;
        *out_size = ee_netmsg_export(class, slots.as_ptr(), n, data, size as usize);
    }
}

/// EEMessage::ExportSize: the class's fixed size, else the codec's size of the members.
pub fn export_size(m: P) -> u32 {
    let mut slots = empty_slots();
    let (class, n) = fill_slots(m, &mut slots);
    let fixed = ee_netmsg_fixed_size(class);
    // SAFETY: the message's slots
    if fixed != 0 {
        fixed
    } else {
        unsafe { ee_netmsg_export_size(class, slots.as_ptr(), n) }
    }
}

// ---- EEMRecord (p the record as an NEMessage*)

/// Member `index`'s address in the record, its kind and size verified (EEMRecord::Field).
fn field_at(m: P, index: u32, size: usize) -> *mut u8 {
    let f = ee_netmsg_record_member(message_type(m), index);
    verify(f.kind != EE_NETMSG_RECORD_FIELD_NONE && f.size as usize == size, 143);
    // SAFETY: an offset inside the record's bytes
    unsafe { record(m).add(f.offset as usize) }
}

/// EEMRecord::Field.
pub fn ee_gamecpp_mrecord_field(message: *const c_void, index: u32, size: usize) -> *mut u8 {
    field_at(message as P, index, size)
}

fn get_u32(m: P, index: u32) -> u32 {
    // SAFETY: a 4-byte member of the record
    unsafe { std::ptr::read_unaligned(field_at(m, index, 4) as *const u32) }
}

/// A sender's value as the member's integer, float and bool (an integer truncated, a float's integer part).
pub fn value_forms(v: &EeGamecppMrValue) -> (i64, f32, bool) {
    let float = if v.is_float { v.floats[0] } else { v.integer as f32 };
    let integer = if v.is_float { v.floats[0] as i64 } else { v.integer };
    let boolean = integer != 0 || (v.is_float && v.floats[0] != 0.0);
    (integer, float, boolean)
}

/// The bytes a fixed member of `kind` and `size` takes from a value (None: the member is not in the record).
pub fn member_bytes(kind: u8, size: usize, v: &EeGamecppMrValue) -> Option<Vec<u8>> {
    let (integer, float, boolean) = value_forms(v);
    match kind {
        EE_NETMSG_RECORD_FIELD_STRING | EE_NETMSG_RECORD_FIELD_LIST | EE_NETMSG_RECORD_FIELD_BLOB => None,
        EE_NETMSG_RECORD_FIELD_RAW => None,
        EE_NETMSG_RECORD_FIELD_INTEGER => Some(integer.to_le_bytes()[..size].to_vec()),
        EE_NETMSG_RECORD_FIELD_BOOL => Some(vec![boolean as u8]),
        EE_NETMSG_RECORD_FIELD_FLOAT => Some(float.to_le_bytes().to_vec()),
        _ => Some(v.floats.iter().flat_map(|x| x.to_le_bytes()).take(size).collect()), // a point or a vector
    }
}

/// `new EEMRecord(kind, {values})` from Rust: the bare record (`EEMRecord(kind)`), then its members in wire order.
pub fn new_record(kind: u8, values: &[EeGamecppMrValue]) -> P {
    let when_out =
        ee_sim::netmsg::records::ee_netmsg_record_flags(kind) & ee_sim::netmsg::records::EE_NETMSG_RECORD_WHEN_OUT != 0;
    let m = alloc_record(kind, when_out);
    verify(ee_netmsg_record_class(kind) != u32::MAX, 98);
    for (i, v) in values.iter().enumerate() {
        let index = i as u32 + 1;
        let f: EeNetMsgRecordField = ee_netmsg_record_member(kind, index);
        let beside =
            matches!(f.kind, EE_NETMSG_RECORD_FIELD_STRING | EE_NETMSG_RECORD_FIELD_LIST | EE_NETMSG_RECORD_FIELD_BLOB);
        let to = if beside { std::ptr::null_mut() } else { field_at(m, index, f.size as usize) };
        match f.kind {
            EE_NETMSG_RECORD_FIELD_STRING => {
                verify(!v.string.is_null(), 111);
                // mString = *v.string
                super::wstr::assign_from(string(m), v.string as P);
            }
            EE_NETMSG_RECORD_FIELD_LIST => {
                verify(!v.list.is_null() && v.list_element >= f.size as usize, 115);
                let sz = f.size as usize;
                if sz != 0 {
                    let list = list_mut(m);
                    for k in 0..v.list_count {
                        // SAFETY: the sender's list element of `sz` bytes
                        list.extend_from_slice(unsafe {
                            std::slice::from_raw_parts(v.list.add(k * v.list_element), sz)
                        });
                    }
                }
            }
            _ => {
                if let Some(b) = member_bytes(f.kind, f.size as usize, v) {
                    // SAFETY: the member's bytes in the record
                    unsafe { std::ptr::copy_nonoverlapping(b.as_ptr(), to, b.len()) };
                }
            }
        }
    }
    m
}

impl EeGamecppMrValue {
    /// An integer value (`EEMRecordValue(T)` of an integral or enum `T`).
    pub fn integer(integer: i64) -> Self {
        EeGamecppMrValue {
            integer,
            floats: [0.0; 3],
            is_float: false,
            string: std::ptr::null(),
            list: std::ptr::null(),
            list_count: 0,
            list_element: 0,
        }
    }

    /// A string member's value (`EEMRecordValue(const UWideString&)`: `string` a UWideString alive for the call).
    pub fn string(string: P) -> Self {
        EeGamecppMrValue { string: string as *const c_void, ..Self::integer(0) }
    }
}

impl EeGamecppMrValue {
    /// A float value (`EEMRecordValue(double)`).
    pub fn float(x: f32) -> Self {
        EeGamecppMrValue { floats: [x, 0.0, 0.0], is_float: true, ..Self::integer(0) }
    }
}

/// EENewFullGameOptions (was EEMRecord.cpp's, WON lobby/net 43): the lobby's game options, whole (the server sends
/// gGameOptions), the members in wire order; `map_type` is the options' mMapType.
///
/// # Safety
/// `options` is a live EEGameOptions' plain members and `map_type` its UWideString.
pub unsafe fn ee_gamecpp_new_full_options(options: *const EeAppOptionsFields, map_type: *const c_void) -> *mut c_void {
    // SAFETY: the caller's options
    let o = unsafe { &*options };
    let i = |x: i64| EeGamecppMrValue::integer(x);
    let values = [
        i(o.mAllowCustomCivs as i64),
        i(o.mB407 as i64),
        i(o.mCheatCodes as i64),
        i(o.mDifficulty as i32 as i64),
        i(o.mEpochEnd as i64),
        i(o.mGameSpeed as i32 as i64),
        i(o.mLoadType as i32 as i64),
        i(o.mVariant as i32 as i64),
        i(o.mLockSpeed as i64),
        i(o.mLockTeams as i64),
        i(o.mMapSize as i32 as i64),
        i(o.mRecordGames as i64),
        i(o.mResources as i32 as i64),
        i(o.mRevealMap as i64),
        i(o.mEpochStart as i64),
        i(o.mUnitLimit as i32 as i64),
        i(o.mVictory as i64),
        i(o.mWondersForVictory as i32 as i64),
        EeGamecppMrValue::string(map_type as P),
    ];
    new_record(EEMessageID::kMessageFullGameOptions as u8, &values) as *mut c_void
}

/// EENewFullPlayerInformation (was EEMRecord.cpp's, WON lobby/net 43): one lobby slot, whole (the server sends it
/// to the players), the members in wire order; `name` is the slot's mName.
///
/// # Safety
/// `player` is a live EEGameOptionsPlayer's plain members and `name` its UWideString.
pub unsafe fn ee_gamecpp_new_full_player(player: *const EeAppOptionsPlayerFields, name: *const c_void) -> *mut c_void {
    // SAFETY: the caller's slot
    let p = unsafe { &*player };
    let i = |x: i64| EeGamecppMrValue::integer(x);
    let values = [
        i(p.mSlot as i64),
        i(p.mType as i64),
        i(p.mLoadedType as i64),
        EeGamecppMrValue::string(name as P),
        EeGamecppMrValue::float(p.mPing),
        i(p.mColor as i64),
        i(p.mTeam as i64),
        i(p.mStartingCitizens as i64),
        i(p.mIsReady as i64),
        i(p.mIsLocal as i64),
        i(p.mB36 as i64),
        i(p.mEngine as i32 as i64),
    ];
    new_record(EEMessageID::kMessageFullPlayerInformation as u8, &values) as *mut c_void
}

/// A game action's record value (`EeScreensGaValue`) as the sender's (were EEARust.cpp's EEMRecordValue
/// conversions): a point (`EEMRecordValue(GE2DPoint)`) and a float (`EEMRecordValue(double)`) are float values, an
/// integer an integer.
pub fn ga_value(v: &EeScreensGaValue) -> EeGamecppMrValue {
    match v.kind {
        EE_SCREENS_GA_VALUE_POINT => {
            EeGamecppMrValue { floats: [v.f[0], v.f[1], 0.0], is_float: true, ..EeGamecppMrValue::integer(0) }
        }
        EE_SCREENS_GA_VALUE_FLOAT => {
            EeGamecppMrValue { floats: [v.f[0], 0.0, 0.0], is_float: true, ..EeGamecppMrValue::integer(0) }
        }
        _ => EeGamecppMrValue::integer(v.i),
    }
}

/// A game action's record message (`new EEMRecord(kind, {values})`, seven values at most; was EEARust.cpp's).
///
/// # Safety
/// `values` points at `count` values.
pub unsafe fn ee_screenscpp_ga_record(kind: u32, values: *const EeScreensGaValue, count: u32) -> *mut c_void {
    let values =
        if count == 0 { &[][..] } else { unsafe { std::slice::from_raw_parts(values, count.min(7) as usize) } };
    let values: Vec<EeGamecppMrValue> = values.iter().map(ga_value).collect();
    new_record(kind as u8, &values) as *mut c_void
}

/// GetSendToAllAndWaitMessageID: the type's wait member (false when it has none).
pub fn wait_id(m: P, out: &mut u32) -> bool {
    let rules = ee_netmsg_record_rules(message_type(m));
    if rules.wait_field != 0 {
        *out = get_u32(m, rules.wait_field as u32);
    }
    rules.wait_field != 0
}

/// SetSendToAllAndWaitMessageID: the type's wait member, if it has one.
pub fn set_wait_id(m: P, id: u32) {
    let rules = ee_netmsg_record_rules(message_type(m));
    if rules.wait_field != 0 {
        let to = field_at(m, rules.wait_field as u32, 4);
        // SAFETY: a 4-byte member of the record
        unsafe { std::ptr::write_unaligned(to as *mut u32, id) };
    }
}

/// IsResponse: the type's rule (the response's type, this message's and the response's members equal as int32).
pub fn is_response(m: P, other: P) -> bool {
    let rules = ee_netmsg_record_rules(message_type(m));
    rules.response_type != 0
        && message_type(other) == rules.response_type
        && get_u32(m, rules.response_mine as u32) == get_u32(other, rules.response_theirs as u32)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn value(integer: i64, floats: [f32; 3], is_float: bool) -> EeGamecppMrValue {
        EeGamecppMrValue {
            integer,
            floats,
            is_float,
            string: std::ptr::null(),
            list: std::ptr::null(),
            list_count: 0,
            list_element: 0,
        }
    }

    #[test]
    fn a_game_action_value_is_a_senders_value() {
        let point = ga_value(&EeScreensGaValue { kind: EE_SCREENS_GA_VALUE_POINT, i: 9, f: [1.5, 2.5] });
        assert_eq!((point.integer, point.is_float, point.floats), (0, true, [1.5, 2.5, 0.0]));
        let float = ga_value(&EeScreensGaValue { kind: EE_SCREENS_GA_VALUE_FLOAT, i: 9, f: [3.0, 4.0] });
        assert_eq!(value_forms(&float), (3, 3.0, true));
        let int = ga_value(&EeScreensGaValue { kind: 0, i: -4, f: [3.0, 4.0] });
        assert_eq!((value_forms(&int), int.is_float), ((-4, -4.0, true), false));
    }

    #[test]
    fn the_value_constructors() {
        let v = EeGamecppMrValue::integer(7);
        assert_eq!(value_forms(&v), (7, 7.0, true));
        assert!(v.string.is_null() && v.list.is_null());
        let w = EeGamecppMrValue::string(0x1000);
        assert_eq!((w.string as usize, w.integer, w.is_float), (0x1000, 0, false));
    }

    #[test]
    fn a_value_converts_as_the_old_constructors_did() {
        assert_eq!(value_forms(&value(-3, [0.0; 3], false)), (-3, -3.0, true));
        assert_eq!(value_forms(&value(0, [2.75, 0.0, 0.0], true)), (2, 2.75, true));
        assert_eq!(value_forms(&value(0, [0.5, 0.0, 0.0], true)), (0, 0.5, true));
        assert_eq!(value_forms(&value(0, [0.0; 3], false)), (0, 0.0, false));
    }

    #[test]
    fn the_members_take_their_low_bytes() {
        let v = value(0x1234_5678, [0.0; 3], false);
        assert_eq!(member_bytes(EE_NETMSG_RECORD_FIELD_INTEGER, 2, &v), Some(vec![0x78, 0x56]));
        assert_eq!(member_bytes(EE_NETMSG_RECORD_FIELD_BOOL, 1, &v), Some(vec![1]));
        assert_eq!(member_bytes(EE_NETMSG_RECORD_FIELD_STRING, 0, &v), None);
        let p = value(0, [1.0, 2.0, 3.0], true);
        assert_eq!(member_bytes(5, 12, &p).map(|b| b.len()), Some(12));
        assert_eq!(member_bytes(EE_NETMSG_RECORD_FIELD_FLOAT, 4, &p), Some(1.0f32.to_le_bytes().to_vec()));
    }

    #[test]
    fn the_value_layout_is_the_cpp_struct() {
        assert_eq!(std::mem::offset_of!(EeGamecppMrValue, floats), 8);
        assert_eq!(std::mem::offset_of!(EeGamecppMrValue, is_float), 20);
        assert_eq!(std::mem::offset_of!(EeGamecppMrValue, string), 24);
        assert_eq!(std::mem::size_of::<EeGamecppMrValue>(), 24 + 4 * std::mem::size_of::<usize>());
    }
}
