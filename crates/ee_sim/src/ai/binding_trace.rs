//! TEST ONLY: the trace of the AI bindings' calls (`ai.*`, docs/AI_LUA_UNITS.md), the golden of the per-unit
//! interface's port (docs/progress/ai-lua-host.md).
//!
//! `EE_AI_BINDING_TRACE` set in the environment (`full`: the values' text too; anything else: their FNV-1a 64 only)
//! makes each binding call write two lines through the registered output (the C++'s `ESDebugOut`, so EE-SIM's
//! trace file holds them beside the EE-AI lines, which `sim_oracle.py compare` keeps apart: `EE-AIB` is not
//! `EE-AI `):
//!
//! ```text
//! EE-AIB > units a=<hash> [<text of the arguments>]
//! EE-AIB < units n=1 r=<hash> [<text of the results>]
//! ```
//!
//! and each strategy step one line of its view and its orders (`step v=<hash> o=<hash>`). A binding that raises
//! writes only its first line. The text of a value is read without a metamethod, a conversion or an allocation in
//! the Lua state (raw `lua_next`, numbers by `lua_tointegerx`/`lua_tonumberx`, strings by `lua_tolstring` on strings
//! only), so the trace cannot change what the script sees; a `lua_checkstack` grows the stack only when fewer than
//! 12 slots are free, which no binding leaves. Tables are written to a depth of 4, keys in `lua_next`'s order: the
//! order the binding built them in, which the port must keep.
#![allow(clippy::missing_safety_doc)] // each function's contract is its doc's "Safety:"

use std::ffi::{CStr, CString};
use std::fmt::Write as _;
use std::sync::atomic::{AtomicI32, Ordering};
use std::sync::Mutex;

use crate::ai::lua_api::*;

/// The output callback (`ESDebugOut("%s", text)`).
pub type EeAiBindingTraceOut = fn(&CStr);

static MODE: AtomicI32 = AtomicI32::new(-1);
static OUT: Mutex<Option<EeAiBindingTraceOut>> = Mutex::new(None);

/// 0 off, 1 hashes, 2 hashes and text (`EE_AI_BINDING_TRACE`, read once).
pub fn mode() -> i32 {
    let m = MODE.load(Ordering::Relaxed);
    if m >= 0 {
        return m;
    }
    let m = match std::env::var("EE_AI_BINDING_TRACE") {
        Ok(v) if v == "full" => 2,
        Ok(v) if !v.is_empty() && v != "0" => 1,
        _ => 0,
    };
    MODE.store(m, Ordering::Relaxed);
    m
}

/// Whether the binding trace is on.
pub fn ee_ai_binding_trace_on() -> bool {
    mode() > 0
}

/// Registers the trace's output.
pub fn ee_ai_binding_trace_set_out(out: EeAiBindingTraceOut) {
    *OUT.lock().unwrap_or_else(|e| e.into_inner()) = Some(out);
}

/// FNV-1a 64.
pub fn fnv64(bytes: &[u8]) -> u64 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for &b in bytes {
        h ^= b as u64;
        h = h.wrapping_mul(0x0000_0100_0000_01b3);
    }
    h
}

fn emit(line: &str) {
    let out = *OUT.lock().unwrap_or_else(|e| e.into_inner());
    let Some(f) = out else {
        eprintln!("{line}");
        return;
    };
    let mut text = Vec::with_capacity(line.len() + 1);
    text.extend_from_slice(line.as_bytes());
    text.push(b'\n');
    if let Ok(c) = CString::new(text) {
        f(&c);
    }
}

fn escape(out: &mut String, bytes: &[u8]) {
    out.push('"');
    for &b in bytes {
        match b {
            b'"' => out.push_str("\\\""),
            b'\\' => out.push_str("\\\\"),
            0x20..=0x7e => out.push(b as char),
            _ => {
                let _ = write!(out, "\\x{b:02x}");
            }
        }
    }
    out.push('"');
}

/// The text of the value at `index` (absolute), as the module doc says.
#[cfg_attr(test, allow(dead_code))]
pub(crate) fn value_text(l: LuaCtx<'_>, index: i32, depth: u32, out: &mut String) {
    let t = l.type_of(index);
    match t {
        LUA_TNIL => out.push_str("nil"),
        LUA_TBOOLEAN => out.push_str(if l.to_boolean(index) { "true" } else { "false" }),
        LUA_TNUMBER => {
            if l.is_integer(index) {
                let _ = write!(out, "{}", l.to_integer(index));
            } else {
                let _ = write!(out, "{:?}", l.to_number(index));
            }
        }
        LUA_TSTRING => {
            escape(out, l.to_bytes(index).unwrap_or(&[]));
        }
        LUA_TTABLE => {
            if depth >= 4 {
                out.push_str("{...}");
                return;
            }
            if !l.check_stack(12) {
                out.push_str("{?}");
                return;
            }
            out.push('{');
            let mut first = true;
            l.push_nil();
            while l.next(index) {
                if !first {
                    out.push(',');
                }
                first = false;
                let top = l.get_top();
                value_text(l, top - 1, depth + 1, out);
                out.push('=');
                value_text(l, top, depth + 1, out);
                l.pop(1);
            }
            out.push('}');
        }
        _ => {
            out.push_str(&l.type_name(t).to_string_lossy());
        }
    }
}

/// The text of the stack slots `first..=last` (absolute), comma separated.
#[cfg_attr(test, allow(dead_code))]
fn slots_text(l: LuaCtx<'_>, first: i32, last: i32) -> String {
    let mut s = String::new();
    for i in first..=last {
        if i > first {
            s.push(',');
        }
        value_text(l, i, 0, &mut s);
    }
    s
}

#[cfg_attr(test, allow(dead_code))]
fn line(head: &str, text: &str) -> String {
    let mut s = format!("{head}{:016x}", fnv64(text.as_bytes()));
    if mode() >= 2 {
        s.push(' ');
        s.push_str(text);
    }
    s
}

/// A binding's call begins: its arguments are the stack.
#[cfg_attr(test, allow(dead_code))]
pub(crate) fn trace_enter(l: LuaCtx<'_>, name: &CStr) {
    if mode() == 0 {
        return;
    }
    let text = slots_text(l, 1, l.get_top());
    let name = name.to_string_lossy();
    emit(&line(&format!("EE-AIB > {name} a="), &text));
}

/// A binding returned `results` values (the stack's top ones).
#[cfg_attr(test, allow(dead_code))]
pub(crate) fn trace_leave(l: LuaCtx<'_>, name: &CStr, results: i32) {
    if mode() == 0 {
        return;
    }
    let top = l.get_top();
    let text = slots_text(l, top - results + 1, top);
    let name = name.to_string_lossy();
    emit(&line(&format!("EE-AIB < {name} n={results} r="), &text));
}

/// A strategy step's view and orders (their `EECPLuaValue` texts).
pub fn trace_step(player: i64, what: &str, view: &[u8], orders: &[u8]) {
    if mode() == 0 {
        return;
    }
    let mut s = format!("EE-AIB {what} p{player} v={:016x} o={:016x}", fnv64(view), fnv64(orders));
    if mode() >= 2 {
        s.push(' ');
        s.push_str(&String::from_utf8_lossy(view));
        s.push_str(" -> ");
        s.push_str(&String::from_utf8_lossy(orders));
    }
    emit(&s);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fnv_is_the_standard_one() {
        assert_eq!(fnv64(b""), 0xcbf2_9ce4_8422_2325);
        assert_eq!(fnv64(b"a"), 0xaf63_dc4c_8601_ec8c);
    }

    #[test]
    fn escapes_quotes_and_bytes() {
        let mut s = String::new();
        escape(&mut s, b"a\"b\\c\n\xff");
        assert_eq!(s, "\"a\\\"b\\\\c\\x0a\\xff\"");
    }
}
