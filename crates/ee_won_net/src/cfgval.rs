//! WON's typed config values (`ConfigValueBase` and its Rust-owned targets: `bool`, `u16`, `Vec<u8>`,
//! `Vec<WChar>`, `Vec<Vec<u8>>`). A value is bound to a member of a config group (`cfgobject.rs`).

use std::cell::Cell;
use std::ffi::c_void;

use crate::cfgobject::EeWonCfgStringParser;
use crate::ffi::EeWonByteSink;
use crate::ffi_parse::{
    ee_won_parser_check_next_char, ee_won_parser_read_bool, ee_won_parser_read_int, read_string, read_wstring,
};
use crate::parser;

#[cfg(windows)]
type WChar = u16;
#[cfg(not(windows))]
type WChar = u32;

#[cfg(windows)]
fn to_wchar(u: u32) -> WChar {
    u as u16
}
#[cfg(not(windows))]
fn to_wchar(u: u32) -> WChar {
    u
}

/// Receives a wide string's `wchar_t` units; valid only during the call.
pub type EeWonCfgValUnits = unsafe extern "C" fn(context: *mut c_void, units: *const c_void, count: usize);

/// The calls a value takes from its group's host (`ValAddRef` .. `ValSetDefault`).
#[repr(u32)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EeWonCfgValCall {
    /// `v->AddRef()`.
    AddRef = 1,
    /// `v->Release()` (freed at no reference).
    Release,
    /// `InitializeDefaultHook()`.
    Init,
    /// `ReadValue(*(StringParser*)a)` (0 or 1).
    Read,
    /// `WriteValue(s)` into an empty text, given to the sink `a` with the context `b`.
    Write,
    /// `CopyValue((ConfigValueBase*)a)`: the value of the same type copied, then its default flag.
    Copy,
    /// `mIsDefault` (0 or 1).
    IsDefault,
    /// `mIsDefault = a != 0`.
    SetDefault,
}

/// A value's kind: its target (borrowed: the group's member), its default and its flags.
#[derive(Clone, Copy)]
enum Kind {
    /// `SimpleConfigValue<bool>`.
    Bool(*mut bool, bool),
    /// `SimpleConfigValue<unsigned short>`.
    U16(*mut u16, u16),
    /// A Rust-owned `std::string` (a record's member, e.g. lobbyconf.rs's): the default text (NUL-terminated, NULL
    /// for none).
    RStr(*mut Vec<u8>, *const u8),
    /// A Rust-owned `std::wstring`: the default text (NUL-terminated `wchar_t`, NULL for none).
    RWStr(*mut Vec<WChar>, *const WChar),
    /// A Rust-owned `std::list<std::string>`: the default text (narrow, NULL for none), whether a read adds to it.
    RStrList(*mut Vec<Vec<u8>>, *const u8, bool),
}

/// A NUL-terminated text's units (the default texts).
///
/// # Safety
/// `p` is NULL or NUL-terminated.
unsafe fn c_units<T: Copy + Default + PartialEq>(p: *const T) -> Vec<T> {
    let mut out = Vec::new();
    if p.is_null() {
        return out;
    }
    let mut i = 0;
    // SAFETY: the contract
    while unsafe { *p.add(i) } != T::default() {
        out.push(unsafe { *p.add(i) });
        i += 1;
    }
    out
}

/// One value (the `ConfigValueBase*` the groups hold).
pub struct EeWonCfgVal {
    refs: Cell<i32>,
    is_default: Cell<bool>,
    kind: Kind,
}

fn unit(sp: &EeWonCfgStringParser) -> u32 {
    if sp.wide {
        std::mem::size_of::<WChar>() as u32
    } else {
        1
    }
}

/// `ReadString(s, false)`: the token's bytes (always read).
fn read_text(sp: &mut EeWonCfgStringParser) -> Vec<u8> {
    let u = unit(sp);
    // SAFETY: the parser's text holds its units to a NUL
    unsafe { read_string(sp.text, u, &mut sp.pos, false) }
}

fn next_char(sp: &mut EeWonCfgStringParser, ch: u8) -> bool {
    let u = unit(sp);
    // SAFETY: as `read_text`
    unsafe { ee_won_parser_check_next_char(sp.text, u, &mut sp.pos, ch as i32) }
}

fn read_int(sp: &mut EeWonCfgStringParser) -> Option<i32> {
    let mut v = 0i32;
    let u = unit(sp);
    // SAFETY: as `read_text`
    unsafe { ee_won_parser_read_int(sp.text, u, &mut sp.pos, &mut v) }.then_some(v)
}

fn read_strings_to(sp: &mut EeWonCfgStringParser, push: &mut dyn FnMut(Vec<u8>)) -> bool {
    loop {
        push(read_text(sp));
        if !next_char(sp, b',') {
            return true;
        }
    }
}

/// The parser over a value's default text (`StringParser(mDefStr)`, `SetIsWString(mIsWString)`).
fn default_parser(text: *const c_void, wide: bool) -> EeWonCfgStringParser {
    EeWonCfgStringParser { text, pos: 0, wide }
}

impl EeWonCfgVal {
    fn new(kind: Kind) -> *mut EeWonCfgVal {
        Box::into_raw(Box::new(EeWonCfgVal { refs: Cell::new(0), is_default: Cell::new(false), kind }))
    }

    /// `InitializeDefaultHook`.
    ///
    /// # Safety
    /// The target is live (its group's member).
    unsafe fn init(&self) {
        match self.kind {
            // SAFETY: the contract (a scalar/Rust target in place)
            Kind::Bool(p, d) => unsafe { *p = d },
            Kind::U16(p, d) => unsafe { *p = d },
            Kind::RStr(t, d) => unsafe { *t = c_units(d) },
            Kind::RWStr(t, d) => unsafe { *t = c_units(d) },
            Kind::RStrList(t, d, _) => {
                let l = unsafe { &mut *t };
                l.clear();
                if !d.is_null() {
                    read_strings_to(&mut default_parser(d as *const c_void, false), &mut |i| l.push(i));
                }
            }
        }
    }

    /// `ReadValue(parser)`.
    ///
    /// # Safety
    /// As `init`; the parser's text holds its units to a NUL.
    unsafe fn read(&self, sp: &mut EeWonCfgStringParser) -> bool {
        match self.kind {
            Kind::Bool(p, _) => {
                let u = unit(sp);
                // SAFETY: the contract (true/yes/.. stored on success only)
                unsafe { ee_won_parser_read_bool(sp.text, u, &mut sp.pos, p) }
            }
            Kind::U16(p, _) => match read_int(sp) {
                Some(v) => {
                    // SAFETY: the contract
                    unsafe { *p = v as u16 };
                    true
                }
                None => false,
            },
            Kind::RStr(t, _) => {
                // SAFETY: the contract
                unsafe { *t = read_text(sp) };
                true
            }
            Kind::RWStr(t, _) => {
                let u = unit(sp);
                // SAFETY: as `read_text`
                let text: Vec<WChar> =
                    unsafe { read_wstring(sp.text, u, &mut sp.pos, false) }.into_iter().map(to_wchar).collect();
                unsafe { *t = text };
                true
            }
            Kind::RStrList(t, _, additive) => {
                // SAFETY: the contract
                let l = unsafe { &mut *t };
                if !additive {
                    l.clear();
                }
                read_strings_to(sp, &mut |i| l.push(i))
            }
        }
    }

    /// `WriteValue(out)` (StringParser::ValueToString): the value's text appended.
    ///
    /// # Safety
    /// As `init`.
    unsafe fn write(&self, out: &mut Vec<u8>) {
        match self.kind {
            // SAFETY (all targets): the contract
            Kind::Bool(p, _) => out.extend_from_slice(parser::format_bool(unsafe { *p })),
            Kind::U16(p, _) => out.extend_from_slice(unsafe { *p }.to_string().as_bytes()),
            Kind::RStr(t, _) => out.extend_from_slice(unsafe { &*t }),
            Kind::RWStr(t, _) => out.extend_from_slice(&crate::titleobj::narrow(unsafe { &*t })),
            Kind::RStrList(t, ..) => out.extend_from_slice(&unsafe { &*t }.join(&b", "[..])),
        }
    }

    /// `CopyValueHook(source)`: the value copied from one of the same type (`dynamic_cast<ConfigValue<T>*>`).
    ///
    /// # Safety
    /// Both targets are live.
    unsafe fn copy_hook(&self, from: &EeWonCfgVal) -> bool {
        match (self.kind, from.kind) {
            // SAFETY (all targets): the contract (a copy of the source first: the two may be one)
            (Kind::Bool(a, _), Kind::Bool(b, _)) => unsafe { *a = *b },
            (Kind::U16(a, _), Kind::U16(b, _)) => unsafe { *a = *b },
            (Kind::RStr(a, _), Kind::RStr(b, _)) => unsafe { *a = (*b).clone() },
            (Kind::RWStr(a, _), Kind::RWStr(b, _)) => unsafe { *a = (*b).clone() },
            (Kind::RStrList(a, ..), Kind::RStrList(b, ..)) => unsafe { *a = (*b).clone() },
            _ => return false,
        }
        true
    }
}

/// `new SimpleConfigValue<bool>(*target, initial)`: a value with no reference.
///
/// # Safety
/// `target` outlives the value (its group's member).
pub unsafe fn ee_won_cfgval_bool(target: *mut bool, initial: bool) -> *mut EeWonCfgVal {
    EeWonCfgVal::new(Kind::Bool(target, initial))
}

/// `new SimpleConfigValue<unsigned short>(*target, initial)`.
///
/// # Safety
/// As `ee_won_cfgval_bool`.
pub unsafe fn ee_won_cfgval_u16(target: *mut u16, initial: u16) -> *mut EeWonCfgVal {
    EeWonCfgVal::new(Kind::U16(target, initial))
}

/// `ConfigStringValue<char>` over a Rust-owned text (a record's member; `initial` NUL-terminated, NULL for none).
///
/// # Safety
/// `target` and `initial` outlive the value.
pub unsafe fn rust_string(target: *mut Vec<u8>, initial: *const u8) -> *mut EeWonCfgVal {
    EeWonCfgVal::new(Kind::RStr(target, initial))
}

/// `ConfigStringValue<wchar_t>` over a Rust-owned wide text.
///
/// # Safety
/// As `rust_string`.
pub unsafe fn rust_wstring(target: *mut Vec<WChar>, initial: *const WChar) -> *mut EeWonCfgVal {
    EeWonCfgVal::new(Kind::RWStr(target, initial))
}

/// `ConfigListValue<std::list<std::string> >` over a Rust-owned list (narrow default text, NULL for none).
///
/// # Safety
/// As `rust_string`.
pub unsafe fn rust_string_list(target: *mut Vec<Vec<u8>>, initial: *const u8, additive: bool) -> *mut EeWonCfgVal {
    EeWonCfgVal::new(Kind::RStrList(target, initial, additive))
}

/// `StringParser(text).ReadValue(list)` into a Rust list (ReadStrings: an item, then another after each ','), the
/// lobby's hash file list (lobbyprv.rs). `text` is a NUL-terminated narrow text.
pub fn read_string_list(text: *const u8) -> Vec<Vec<u8>> {
    let mut sp = default_parser(text as *const c_void, false);
    let mut list = Vec::new();
    loop {
        list.push(read_text(&mut sp));
        if !next_char(&mut sp, b',') {
            return list;
        }
    }
}

/// A call on a value (`v`: one made above).
///
/// # Safety
/// `v` is a live value; `Read`'s `a` a `StringParser*` (an `EeWonCfgStringParser`); `Write`'s `a` an
/// `EeWonByteSink` and `b` its context; `Copy`'s `a` another live value.
pub unsafe fn ee_won_cfgval_call(v: *mut EeWonCfgVal, call: EeWonCfgValCall, a: isize, b: isize) -> isize {
    if v.is_null() {
        return 0;
    }
    // SAFETY: the contract (no reference into it lives across a free below)
    let me = unsafe { &*v };
    match call {
        EeWonCfgValCall::AddRef => me.refs.set(me.refs.get() + 1),
        EeWonCfgValCall::Release => {
            me.refs.set(me.refs.get() - 1);
            if me.refs.get() <= 0 {
                // SAFETY: made by `EeWonCfgVal::new`; the last reference
                drop(unsafe { Box::from_raw(v) });
            }
        }
        EeWonCfgValCall::Init => unsafe { me.init() },
        EeWonCfgValCall::Read => {
            // SAFETY: the contract
            return unsafe { me.read(&mut *(a as *mut EeWonCfgStringParser)) } as isize;
        }
        EeWonCfgValCall::Write => {
            let mut out = Vec::new();
            unsafe { me.write(&mut out) };
            // SAFETY: the contract (the sink and its context)
            let sink: EeWonByteSink = unsafe { std::mem::transmute(a) };
            unsafe { sink(b as *mut c_void, out.as_ptr(), out.len()) };
        }
        EeWonCfgValCall::Copy => {
            let from = a as *const EeWonCfgVal;
            if from.is_null() {
                return 0;
            }
            // CopyValue: the default flag only after a copy
            // SAFETY: the contract
            if unsafe { me.copy_hook(&*from) } {
                me.is_default.set(unsafe { (*from).is_default.get() });
            }
        }
        EeWonCfgValCall::IsDefault => return me.is_default.get() as isize,
        EeWonCfgValCall::SetDefault => me.is_default.set(a != 0),
    }
    0
}

#[cfg(test)]
#[path = "cfgval_tests.rs"]
mod tests;
