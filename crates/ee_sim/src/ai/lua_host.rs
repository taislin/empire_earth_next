//! The computer player's Lua runtime (`ee/EECPLua.h`, `EECPLuaState`'s body): one sandboxed, deterministic Lua 5.5
//! state per computer player, through `lua_api` (`mlua-sys`'s types and constants, `lua55` + `vendored`: Lua 5.5
//! compiled unmodified from the `lua-src` crate into the Rust library; the functions declared `extern "C"`, see
//! there).
//!
//! Determinism (lockstep: every peer and every run computes the same; docs/progress/lua.md). The Lua is unmodified,
//! so what its build leaves to chance is fixed here:
//!   - the string hash seed is [`HASH_SEED`] (`lua_newstate`'s argument since 5.5; `luaL_newstate` would take the
//!     time and an address, and `pairs` over string keys would differ between runs);
//!   - `table.sort` is `lua_sort`'s (the library's picks a pivot from the time after an unbalanced partition);
//!   - math.random and the functions libm computes differently per platform are removed, the float texts go
//!     through this module's print, tostring and string.format.
//!
//! Every Lua API call is the one `EECPLua.cpp` made, in its order, so the state allocates the same blocks (the byte
//! count and the collector's pace are the same) and a script sees the same tables:
//!   - the libraries: base, table, string, math, utf8 opened by `luaL_requiref` in that order; the removed names;
//!     print, tostring, setmetatable, require and string.format replaced; each and ai.random/ai.keys added;
//!   - the count hook every [`HOOK_STEP`] instructions, re-armed to 1 once over the budget so that a pcall cannot
//!     swallow the abort; [`charge`] for the bindings' costs;
//!   - the CRT's realloc and free under a byte cap (the refusal sets `alloc_failed`; Lua collects and retries);
//!   - the error texts and statuses (`next.error` lines quote them).
//!
//! Lua raises errors with longjmp: the functions Lua calls, and every function between a protected call and a
//! raise, hold no value with a destructor (only raw pointers, integers and stack arrays). Values that own memory
//! (the error text, the converter's path) live outside the protected calls. The host is reached from Lua through
//! the allocator's user data, as a raw pointer: no Rust reference to it lives across a Lua call.
#![allow(clippy::missing_safety_doc)] // each function's contract is its doc's "Safety:"

use std::cell::{Ref, RefCell, RefMut};
use std::ffi::{c_char, c_void, CStr, CString};
use std::mem::MaybeUninit;
use std::ptr::{self, NonNull};
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

use crate::ai::lua_api::*;

use crate::ai::lua_value::{self, Key, Kind, OwnedKey, Tree, Value, MAX_DEPTH};

/// The string hash seed of every state (`lua_newstate`): fixed, so that a table's iteration order is the same in
/// every run and on every peer.
const HASH_SEED: u32 = 0x5eed_5eed;

/// Instructions between two calls of the count hook (`kEECPLuaHookStep`).
pub(crate) const HOOK_STEP: i64 = 1000;

/// `EECPLuaStatus`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u32)]
pub enum Status {
    Ok = 0,
    NoState,
    NotLoaded,
    NoFile,
    Syntax,
    Runtime,
    Budget,
    Memory,
    BadValue,
}

/// `EECPLuaStatusName`.
pub fn status_name(s: u32) -> &'static CStr {
    match s {
        0 => c"ok",
        1 => c"no Lua state",
        2 => c"no personality loaded",
        3 => c"no such module",
        4 => c"syntax error",
        5 => c"runtime error",
        6 => c"budget exceeded",
        7 => c"out of memory",
        8 => c"bad value",
        _ => c"?",
    }
}

/// A line of script output (print).
pub type WriteFn = Rc<dyn Fn(&CStr)>;
/// The extension's setup (`EECPLuaConfig::mOpen`): called with the `ai` table on top; may raise a Lua error.
pub(crate) type OpenFn = fn(l: LuaCtx<'_>, context: *mut c_void);
/// Script file reader: given a game-relative path, returns the file bytes if present.
pub type ReadFn = Box<dyn FnMut(&str) -> Option<Vec<u8>>>;

/// What the state is made with (`EECPLuaConfig`).
pub struct Config {
    /// The services associated with this script, shared with its simulation world.
    pub session: std::sync::Arc<crate::ai::Session>,
    pub seed: u64,
    pub memory_limit: usize,
    pub budget: i64,
    pub read: Option<ReadFn>,
    pub write: Option<WriteFn>,
    pub check_memory: bool,
    /// Only gameplay scripts install world bindings. Save checks and
    /// standalone replay interpreters never inherit another state's world.
    pub(crate) world: Option<(crate::world::view::WorldPublication, &'static dyn crate::world::game_hooks::GameWorld)>,
    pub(crate) open: Option<OpenFn>,
    pub open_context: *mut c_void,
}

/// Stable userdata held by LuaHost from before lua_newstate until lua_close returns.
/// Allocation can occur while the host is borrowed. Its counters are disjoint from that borrow.
struct AllocState {
    // Keep the read outside the mutable host. A binding may call back into
    // the host or raise via longjmp, so its stack cannot own this token.
    world: Option<(crate::world::WorldRead, &'static dyn crate::world::game_hooks::GameWorld)>,
    host: RefCell<Host>,
    bytes: AtomicUsize,
    peak: AtomicUsize,
    limit: usize,
    failed: AtomicBool,
}

/// The mutable part of a single Lua state, shared only with that state's callbacks.
struct Host {
    #[cfg(test)]
    replay_output: String,
    config: Config,
    rng: u64,
    used: i64,
    over_budget: bool,
    personality: i32,
    memory: i32,
    /// the personality's module name, NUL-terminated (empty: none)
    module: Vec<u8>,
    status: Status,
    no_file: bool,
    syntax: bool,
    active_job: Option<JobOwned>,
    job_found: bool,
    sort_scratch: Vec<i64>,
}

/// Owning handle to a sandboxed Lua 5.5 state (`EECPLuaState`).
pub struct LuaHost {
    state: Option<NonNull<lua_State>>,
    alloc: Rc<AllocState>,
    error: Vec<u8>,
}

impl Drop for LuaHost {
    fn drop(&mut self) {
        self.close();
    }
}

// ---- the jobs a protected call runs

#[derive(Clone, Copy, PartialEq, Eq)]
enum JobKind {
    Setup,
    Require,
    Entry,
    Run,
    Restore,
}

/// A protected call's work; it lives on the caller's stack (no destructor).
#[derive(Clone, Copy)]
struct Job<'a> {
    kind: JobKind,
    text: &'a CStr,
    source: &'a [u8],
    chunk: &'a CStr,
    value: Option<&'a Value>,
    reset: bool,
    optional: bool,
    found: bool,
}

impl<'a> Job<'a> {
    fn new(kind: JobKind) -> Job<'a> {
        Job { kind, text: c"", source: &[], chunk: c"", value: None, reset: false, optional: false, found: false }
    }
}

struct JobOwned {
    kind: JobKind,
    text: CString,
    source: Vec<u8>,
    chunk: CString,
    value: Option<Value>,
    reset: bool,
    optional: bool,
}

impl JobOwned {
    fn from_job(j: &Job<'_>) -> Self {
        Self {
            kind: j.kind,
            text: j.text.to_owned(),
            source: j.source.to_vec(),
            chunk: j.chunk.to_owned(),
            value: j.value.cloned(),
            reset: j.reset,
            optional: j.optional,
        }
    }
}

const LOADED_KEY: &CStr = c"ee.ai.loaded"; // registry: module name -> its value (false while loading)

/// Release the host borrow before invoking any service (which can call back
/// into the host). Callers must drop the clone before any Lua operation that can raise.
pub(crate) fn session(l: LuaCtx<'_>) -> std::sync::Arc<crate::ai::Session> {
    with_host(l, |h| h.config.session.clone())
}

/// The token is immutable and does not hold a lock. Restrict the reference to
/// this callback, even if the binding invokes another callback on the same host.
pub(super) fn with_binding_read<R>(l: LuaCtx<'_>, f: impl FnOnce(Option<&crate::world::WorldRead>) -> R) -> R {
    with_alloc(l, |alloc| f(alloc.world.as_ref().map(|(token, _)| token)))
}

/// The cell belongs to the VM's original game. It outlives the VM and the
/// copy held by a binding carries no lease or guard across Lua errors.
pub(super) fn binding_owner(l: LuaCtx<'_>) -> &'static dyn crate::world::game_hooks::GameWorld {
    with_alloc(l, |alloc| alloc.world.as_ref().expect("unit binding requires gameplay").1)
}

/// Borrow only for the duration of a callback operation. Never carry the guard across a raise.
fn with_host<R>(l: LuaCtx<'_>, f: impl FnOnce(&mut Host) -> R) -> R {
    with_alloc(l, |alloc| f(&mut alloc.host.borrow_mut()))
}

fn with_alloc<R>(l: LuaCtx<'_>, f: impl FnOnce(&AllocState) -> R) -> R {
    let state = NonNull::new(l.raw()).expect("live Lua state");
    let mut data = ptr::null_mut();
    // SAFETY: the callback receives a live state. lua_getallocf only reads the allocator
    // and writes its userdata. Only LuaHost::allocate installs our private allocator, always
    // with the address of its Rc<AllocState>. It is never swapped. The Rc stays alive
    // through lua_close, including setup failure. Reject foreign states before the cast.
    let alloc = unsafe {
        let allocator = lua_getallocf(state.as_ptr(), &mut data);
        assert!(ptr::fn_addr_eq(allocator, lua_allocate as lua_Alloc) && !data.is_null(), "foreign Lua state");
        &*data.cast::<AllocState>()
    };
    f(alloc)
}

// ---- the tree -> Lua (inside a protected call: may raise a memory error)

fn push_key(l: LuaCtx<'_>, k: Key<'_>) {
    match k {
        Key::Int(v) => l.push_integer(v),
        Key::Str(s) => l.push_bytes(s),
    }
}

fn push_value(l: LuaCtx<'_>, v: &Value, depth: usize) {
    if depth > MAX_DEPTH {
        l.error_msg(c"the value is nested too deep");
    }
    l.check_stack_msg(4, c"the value");
    match v.kind() {
        Kind::Nil => l.push_nil(),
        Kind::Bool => l.push_boolean(v.boolean()),
        Kind::Int => l.push_integer(v.int()),
        Kind::Str => l.push_bytes(v.text()),
        Kind::Array => {
            let n = v.count();
            l.create_table(n as i32, 0);
            for i in 0..n {
                push_value(l, v.item(i), depth + 1);
                l.raw_seti(-2, i as i64 + 1);
            }
        }
        Kind::Map => {
            let n = v.count();
            l.create_table(0, n as i32);
            for i in 0..n {
                push_key(l, v.key(i));
                push_value(l, v.item(i), depth + 1);
                l.raw_set(-3);
            }
        }
    }
}

// ---- Lua tables -> the tree (outside a protected call: nothing here raises)

struct Converter<'a> {
    l: LuaCtx<'a>,
    /// the tables on the current path (a cycle), compared, never ordered
    open: Vec<*const c_void>,
    path: Vec<u8>,
    error: Vec<u8>,
}

impl<'a> Converter<'a> {
    fn new(l: LuaCtx<'a>, path: &[u8]) -> Converter<'a> {
        Converter { l, open: Vec::new(), path: path.to_vec(), error: Vec::new() }
    }

    fn fail(&mut self, what: &[u8]) -> Option<Value> {
        self.error = if self.path.is_empty() { b"the value".to_vec() } else { self.path.clone() };
        self.error.extend_from_slice(b": ");
        self.error.extend_from_slice(what);
        None
    }

    fn convert(&mut self, index: i32) -> Option<Value> {
        let l = self.l;
        match l.type_of(index) {
            LUA_TNIL => Some(Value::Nil),
            LUA_TBOOLEAN => Some(Value::Bool(l.to_boolean(index))),
            LUA_TNUMBER => {
                if !l.is_integer(index) {
                    return self.fail(b"a float (only integers, strings, booleans and tables)");
                }
                Some(Value::Int(l.to_integer(index)))
            }
            LUA_TSTRING => Some(Value::Str(l.to_bytes(index).unwrap_or(&[]).to_vec())),
            LUA_TTABLE => self.table(l.abs_index(index)),
            t => {
                let mut what = b"a ".to_vec();
                what.extend_from_slice(l.type_name(t).to_bytes());
                what.extend_from_slice(b" (only integers, strings, booleans and tables)");
                self.fail(&what)
            }
        }
    }

    fn table(&mut self, index: i32) -> Option<Value> {
        let l = self.l;
        let table = l.to_pointer(index);
        if self.open.contains(&table) {
            return self.fail(b"a cycle");
        }
        if self.open.len() >= MAX_DEPTH {
            return self.fail(b"nested too deep");
        }
        if l.get_metatable(index) {
            l.pop(1);
            return self.fail(b"a table with a metatable");
        }
        if !l.check_stack(4) {
            return self.fail(b"no Lua stack left");
        }
        self.open.push(table);
        let mut fields: Vec<(OwnedKey, Value)> = Vec::new();
        let top = l.get_top();
        let path_length = self.path.len();
        let mut ok = true;
        l.push_nil();
        while ok && l.next(index) {
            let key_type = l.type_of(-2);
            let key = if key_type == LUA_TNUMBER && l.is_integer(-2) {
                let k = l.to_integer(-2);
                self.path.extend_from_slice(format!("[{k}]").as_bytes());
                OwnedKey::Int(k)
            } else if key_type == LUA_TSTRING {
                let s = l.to_bytes(-2).unwrap_or(&[]);
                self.path.push(b'.');
                self.path.extend_from_slice(s);
                OwnedKey::Str(s.to_vec())
            } else {
                self.fail(if key_type == LUA_TNUMBER {
                    b"a float key"
                } else {
                    b"a key that is not an integer or a string"
                });
                ok = false;
                break;
            };
            match self.convert(l.get_top()) {
                Some(v) => fields.push((key, v)),
                None => ok = false,
            }
            self.path.truncate(path_length);
            l.pop(1);
        }
        l.set_top(top);
        self.open.pop();
        if !ok {
            return None;
        }
        fields.sort_by(|a, b| a.0.as_key().cmp(&b.0.as_key()));
        let array =
            !fields.is_empty() && fields.iter().enumerate().all(|(i, (k, _))| *k == OwnedKey::Int(i as i64 + 1));
        Some(if array { Value::Array(fields.into_iter().map(|(_, v)| v).collect()) } else { Value::Map(fields) })
    }

    /// `convert`'s walk without the value (no copies, no path, no sort): false exactly where `convert` fails, in the
    /// same Lua calls. Run after every step under `check_memory`; a failure converts again for the message.
    fn check(&mut self, index: i32) -> bool {
        let l = self.l;
        match l.type_of(index) {
            LUA_TNIL | LUA_TBOOLEAN | LUA_TSTRING => true,
            LUA_TNUMBER => l.is_integer(index),
            LUA_TTABLE => self.check_table(l.abs_index(index)),
            _ => false,
        }
    }

    fn check_table(&mut self, index: i32) -> bool {
        let l = self.l;
        let table = l.to_pointer(index);
        if self.open.contains(&table) || self.open.len() >= MAX_DEPTH {
            return false;
        }
        if l.get_metatable(index) {
            l.pop(1);
            return false;
        }
        if !l.check_stack(4) {
            return false;
        }
        self.open.push(table);
        let top = l.get_top();
        let mut ok = true;
        l.push_nil();
        while ok && l.next(index) {
            let key_type = l.type_of(-2);
            if !(key_type == LUA_TNUMBER && l.is_integer(-2)) && key_type != LUA_TSTRING {
                ok = false;
                break;
            }
            ok = self.check(l.get_top());
            l.pop(1);
        }
        l.set_top(top);
        self.open.pop();
        ok
    }
}

// ---- the runtime's Lua functions (no value with a destructor in any of them)

const CB_TOSTRING: usize = 0;
const CB_PRINT: usize = 1;
const CB_FORMAT: usize = 2;
const CB_SETMETATABLE: usize = 3;
const CB_EACH_NEXT: usize = 4;
const CB_EACH: usize = 5;
const CB_KEYS: usize = 6;
const CB_RANDOM: usize = 7;
const CB_REQUIRE: usize = 8;
const CB_PANIC: usize = 9;
const CB_MESSAGE: usize = 10;
const CB_RUN_JOB: usize = 11;
const CB_TABLE_SORT: usize = 12;

const HOST_CBS: &[fn(LuaCtx<'_>) -> i32] = &[
    lua_tostring_fn,
    lua_print,
    lua_format,
    lua_setmetatable_fn,
    lua_each_next,
    lua_each,
    lua_keys,
    lua_random,
    lua_require,
    lua_panic,
    lua_message,
    run_job,
    super::lua_sort::table_sort,
];

unsafe extern "C-unwind" fn host_cb<const K: usize>(l: *mut lua_State) -> i32 {
    HOST_CBS[K](LuaCtx::from_raw(l))
}

/// tostring without addresses: a table, function or userdata without __tostring is its type's name.
fn deterministic_tostring<'a>(l: LuaCtx<'a>, index: i32) -> Option<&'a CStr> {
    let index = l.abs_index(index);
    match l.type_of(index) {
        LUA_TTABLE | LUA_TFUNCTION | LUA_TUSERDATA | LUA_TLIGHTUSERDATA | LUA_TTHREAD => {
            if l.get_metafield(index, c"__tostring") == LUA_TNIL {
                l.push_cstr(l.type_name(l.type_of(index)));
                return l.to_cstr(-1);
            }
            l.pop(1);
        }
        LUA_TNUMBER if !l.is_integer(index) => {
            if let Some(text) = non_finite_text(l.to_number(index)) {
                l.push_cstr(text);
                return l.to_cstr(-1);
            }
        }
        _ => {}
    }
    l.tolstring_aux(index)
}

/// One spelling of NaN and the infinities (the C libraries differ: UCRT prints "-nan(ind)"); None for a finite float,
/// whose text is Lua's (%.15g, or %.17g when that does not read back: correctly rounded by every C library we build
/// with).
fn non_finite_text(v: lua_Number) -> Option<&'static CStr> {
    if v.is_nan() {
        Some(c"nan")
    } else if v == f64::INFINITY {
        Some(c"inf")
    } else if v == f64::NEG_INFINITY {
        Some(c"-inf")
    } else {
        None
    }
}

fn lua_tostring_fn(ctx: LuaCtx<'_>) -> i32 {
    ctx.check_any(1);
    deterministic_tostring(ctx, 1);
    1
}

fn lua_print(ctx: LuaCtx<'_>) -> i32 {
    let n = ctx.get_top();
    let mut b = MaybeUninit::<luaL_Buffer>::uninit();
    let b = b.as_mut_ptr();
    // SAFETY: `ctx` is a live Lua state; `luaL_Buffer` is initialized and pushed on the same stack frame.
    unsafe {
        luaL_buffinit(ctx.raw(), b);
        for i in 1..=n {
            if i > 1 {
                if (*b).n >= (*b).size {
                    luaL_prepbuffsize(b, 1);
                }
                *(*b).b.add((*b).n) = b'\t' as c_char;
                (*b).n += 1;
            }
            deterministic_tostring(ctx, i);
            luaL_addvalue(b);
        }
        luaL_pushresult(b);
    }
    // Finish the potentially raising Lua calls before cloning the writer.
    // Release the host borrow before calling it, so a writer can run another script.
    let Some(text) = ctx.to_cstr(-1) else { return 0 };
    if let Some(write) = with_host(ctx, |h| h.config.write.clone()) {
        write(text);
    }
    0
}

/// string.format, refusing what prints differently per platform: %p (an address), %a (hex floats), %q of a float
/// (hex floats too) and a non-finite float in a float conversion. %s of a table and the like prints its type's name.
/// (The original's `strchr` tests also match the terminating NUL: a NUL counts as a flag and as a float conversion.)
fn lua_format(ctx: LuaCtx<'_>) -> i32 {
    const FLAGS: &[u8] = b"-+ #0123456789.\0";
    const FLOATS: &[u8] = b"eEfFgG\0";
    let f = ctx.check_bytes(1);
    let n = f.len();
    let mut argument: i32 = 1;
    let mut i = 0usize;
    while i < n {
        if f[i] != b'%' {
            i += 1;
            continue;
        }
        i += 1;
        if i < n && f[i] == b'%' {
            i += 1;
            continue;
        }
        while i < n && FLAGS.contains(&f[i]) {
            i += 1;
        }
        if i >= n {
            break;
        }
        let c = f[i];
        argument += 1;
        if c == b'p' {
            return ctx.error_msg(c"string.format: %p prints an address");
        }
        if c == b'a' || c == b'A' {
            return ctx.error_char(c"string.format: %%%c differs between platforms", c);
        }
        if argument > ctx.get_top() {
            i += 1;
            continue; // the original reports the missing argument
        }
        let is_float = ctx.type_of(argument) == LUA_TNUMBER && !ctx.is_integer(argument);
        if c == b's' && is_float {
            if let Some(text) = non_finite_text(ctx.to_number(argument)) {
                ctx.push_cstr(text);
                ctx.replace(argument);
            }
        }
        if c == b'q' && is_float {
            return ctx.error_msg(c"string.format: %q of a float differs between platforms");
        }
        if FLOATS.contains(&c) && ctx.type_of(argument) == LUA_TNUMBER {
            let v = ctx.to_number(argument);
            #[allow(clippy::eq_op)]
            if v.is_nan() || v - v != 0.0 {
                return ctx.error_char(c"string.format: %%%c of nan or inf differs between platforms", c);
            }
        }
        if c == b's' && ctx.type_of(argument) != LUA_TSTRING && ctx.type_of(argument) != LUA_TNUMBER {
            deterministic_tostring(ctx, argument);
            ctx.replace(argument);
        }
        i += 1;
    }
    ctx.push_value(lua_upvalueindex(1));
    ctx.insert(1);
    ctx.call(ctx.get_top() - 1, 1);
    1
}

/// setmetatable, refusing __gc and __mode: finalisers and weak tables run when the collector decides.
fn lua_setmetatable_fn(ctx: LuaCtx<'_>) -> i32 {
    if ctx.is_table(2) {
        for name in [c"__gc", c"__mode"] {
            ctx.push_cstr(name);
            if ctx.raw_get(2) != LUA_TNIL {
                return ctx.error_cstr(
                    c"setmetatable: %s is not allowed (the collector's timing is not deterministic)",
                    name,
                );
            }
            ctx.pop(1);
        }
    }
    ctx.push_value(lua_upvalueindex(1));
    ctx.insert(1);
    ctx.call(ctx.get_top() - 1, 1);
    1
}

#[derive(PartialEq, Eq, PartialOrd, Ord)]
enum SortKey {
    Int(i64),
    Str(Vec<u8>),
}

/// Pushes an array of t's keys in the total order: integers ascending, then strings by bytes.
fn push_sorted_keys(l: LuaCtx<'_>, table: i32) {
    let table = l.abs_index(table);
    l.check_type(table, LUA_TTABLE);
    l.new_table(); // the keys as found
    let keys = l.get_top();
    let mut n: i64 = 0;
    l.push_nil();
    while l.next(table) {
        l.pop(1);
        let t = l.type_of(-1);
        if t == LUA_TNUMBER && !l.is_integer(-1) {
            l.error_msg(c"each: a float key (keys are integers or strings)");
        }
        if t != LUA_TNUMBER && t != LUA_TSTRING {
            l.error_cstr(c"each: a %s key (keys are integers or strings)", l.type_name(t));
        }
        l.push_value(-1);
        n += 1;
        l.raw_seti(keys, n);
    }
    let count = n as usize;
    // Reserve the same userdata size the C++ SortEntry array (40 bytes/entry) allocated so Lua's
    // allocator byte count and GC pacing stay identical to the C++ oracle.
    // SAFETY: `l.raw()` is a live Lua state; the returned userdata stays on the Lua stack until `set_top(keys)`.
    let _ = unsafe { lua_newuserdatauv(l.raw(), count * 40, 0) };
    // Collect and sort in a scope that finishes before any raising Lua API call (`create_table`/`raw_seti`),
    // storing only the sorted indices in `Host::sort_scratch` so `longjmp` cannot leak a Rust Vec.
    {
        let mut entries: Vec<(SortKey, i64)> = Vec::with_capacity(count);
        for i in 0..count {
            let idx = i as i64 + 1;
            l.raw_geti(keys, idx);
            let key = if l.type_of(-1) == LUA_TSTRING {
                SortKey::Str(l.to_bytes(-1).unwrap_or(&[]).to_vec())
            } else {
                SortKey::Int(l.to_integer(-1))
            };
            l.pop(1);
            entries.push((key, idx));
        }
        entries.sort_by(|a, b| a.0.cmp(&b.0));
        with_host(l, |h| {
            h.sort_scratch.clear();
            h.sort_scratch.extend(entries.iter().map(|&(_, idx)| idx));
        });
    }
    l.create_table(n as i32, 0);
    for i in 0..count {
        let idx = with_host(l, |h| h.sort_scratch[i]);
        l.raw_geti(keys, idx);
        l.raw_seti(-2, i as i64 + 1);
    }
    l.replace(keys); // the sorted array in the keys' place
    l.set_top(keys);
}

fn lua_each_next(ctx: LuaCtx<'_>) -> i32 {
    let mut i = ctx.to_integer(lua_upvalueindex(3));
    loop {
        i += 1;
        if ctx.raw_geti(lua_upvalueindex(2), i) == LUA_TNIL {
            return 0;
        }
        ctx.push_value(-1);
        if ctx.raw_get(lua_upvalueindex(1)) != LUA_TNIL {
            // a key removed meanwhile is skipped
            ctx.push_integer(i);
            ctx.replace(lua_upvalueindex(3));
            return 2;
        }
        ctx.pop(2);
    }
}

/// for k, v in each(t): t's keys in the total order (the keys are taken when the loop starts).
fn lua_each(ctx: LuaCtx<'_>) -> i32 {
    ctx.check_type(1, LUA_TTABLE);
    ctx.set_top(1);
    push_sorted_keys(ctx, 1);
    ctx.push_integer(0);
    ctx.push_cclosure(host_cb::<CB_EACH_NEXT>, 3);
    1
}

fn lua_keys(ctx: LuaCtx<'_>) -> i32 {
    ctx.check_type(1, LUA_TTABLE);
    ctx.set_top(1);
    push_sorted_keys(ctx, 1);
    1
}

/// ai.random(n): 1..n; ai.random(lo, hi): lo..hi (uniform: rejection sampling).
fn lua_random(ctx: LuaCtx<'_>) -> i32 {
    let (lo, hi) = if ctx.get_top() >= 2 {
        let lo = ctx.check_integer(1);
        (lo, ctx.check_integer(2))
    } else {
        (1, ctx.check_integer(1))
    };
    if lo > hi {
        ctx.arg_error(if ctx.get_top() >= 2 { 2 } else { 1 }, c"interval is empty");
    }
    let range = (hi as u64).wrapping_sub(lo as u64).wrapping_add(1); // 0: the whole 64-bit range
    let x = with_host(ctx, |h| {
        let mut x = lua_value::splitmix(&mut h.rng);
        if range != 0 {
            let threshold = 0u64.wrapping_sub(range) % range; // 2^64 mod range: the draws below it are biased
            while x < threshold {
                x = lua_value::splitmix(&mut h.rng);
            }
            x %= range;
        }
        x
    });
    ctx.push_integer((lo as u64).wrapping_add(x) as i64);
    1
}

/// A module name: letters, digits and _ in parts joined by single dots, at most 96 bytes.
pub fn module_name(name: &[u8]) -> bool {
    if name.is_empty() || name.len() > 96 {
        return false;
    }
    let mut start = true;
    for &c in name {
        if c == b'.' {
            if start {
                return false;
            }
            start = true;
        } else if c.is_ascii_alphanumeric() || c == b'_' {
            start = false;
        } else {
            return false;
        }
    }
    !start
}

/// `ai\<name with dots as folders>.lua` and the chunk name `@ai/<name with dots as folders>.lua`, NUL-terminated
/// (a checked name: at most 96 bytes).
pub fn module_paths(name: &[u8]) -> ([u8; 128], [u8; 128]) {
    let mut path = [0u8; 128];
    let mut chunk = [0u8; 128];
    let mut p = 0;
    let mut c = 0;
    for &b in b"ai\\" {
        path[p] = b;
        p += 1;
    }
    for &b in b"@ai/" {
        chunk[c] = b;
        c += 1;
    }
    for &b in name {
        path[p] = if b == b'.' { b'\\' } else { b };
        chunk[c] = if b == b'.' { b'/' } else { b };
        p += 1;
        c += 1;
    }
    for &b in b".lua" {
        path[p] = b;
        chunk[c] = b;
        p += 1;
        c += 1;
    }
    (path, chunk)
}

/// Reads a module through the config's reader and compiles it (text only) -> the lua_load status, -1 when there is
/// no such file. Compiling does not raise (a protected parse), so the text is released before anything can.
fn load_module(l: LuaCtx<'_>, path: &CStr, chunk: &CStr) -> i32 {
    let bytes = with_host(l, |h| {
        let reader = h.config.read.as_mut()?;
        let path_str = path.to_str().ok()?;
        reader(path_str)
    });
    let Some(text) = bytes else {
        return -1;
    };
    l.load_buffer_text(&text, chunk)
}

/// require(name): Data/ai/<name with dots as folders>.lua, loaded once per state.
fn lua_require(ctx: LuaCtx<'_>) -> i32 {
    let name = ctx.check_cstr(1);
    ctx.set_top(1);
    if !module_name(name.to_bytes()) {
        with_host(ctx, |h| h.no_file = true);
        return ctx.error_cstr(
            c"require: '%s' is not a module name (letters, digits, _ and dots: Data/ai/a/b.lua is 'a.b')",
            name,
        );
    }
    ctx.get_field(LUA_REGISTRYINDEX, LOADED_KEY); // 2
    ctx.get_field(2, name);
    if ctx.to_boolean(-1) {
        return 1;
    }
    if ctx.type_of(-1) == LUA_TBOOLEAN {
        return ctx.error_cstr(c"require: '%s' requires itself", name);
    }
    ctx.pop(1);
    let (path, chunk) = module_paths(name.to_bytes());
    let path_cstr = CStr::from_bytes_until_nul(&path).unwrap_or(c"");
    let chunk_cstr = CStr::from_bytes_until_nul(&chunk).unwrap_or(c"");
    let status = load_module(ctx, path_cstr, chunk_cstr);
    if status == -1 {
        with_host(ctx, |h| h.no_file = true);
        let display = CStr::from_bytes_until_nul(&chunk[1..]).unwrap_or(c"");
        return ctx.error_cstr2(c"require: no module '%s' (Data/%s)", name, display);
    }
    if status != LUA_OK {
        with_host(ctx, |h| h.syntax = status == LUA_ERRSYNTAX);
        ctx.error();
    }
    ctx.push_boolean(false); // loading
    ctx.set_field(2, name);
    ctx.push_value(1);
    if ctx.pcall(1, 1, 0) != LUA_OK {
        ctx.push_nil();
        ctx.set_field(2, name);
        ctx.error();
    }
    if ctx.is_nil(-1) {
        ctx.pop(1);
        ctx.push_boolean(true);
    }
    ctx.push_value(-1);
    ctx.set_field(2, name);
    1
}

unsafe extern "C-unwind" fn lua_hook(l: *mut lua_State, _ar: *mut lua_Debug) {
    let ctx = LuaCtx::from_raw(l);
    with_host(ctx, |h| h.used += HOOK_STEP);
    over_budget(ctx);
}

/// Over the budget: raises, and keeps raising at every instruction, so that a script's pcall cannot swallow it.
fn over_budget(l: LuaCtx<'_>) {
    let action = with_host(l, |h| {
        if h.over_budget || h.used > h.config.budget {
            let arm = !h.over_budget;
            h.over_budget = true;
            Some((arm, h.config.budget))
        } else {
            None
        }
    });
    if let Some((arm, budget)) = action {
        if arm {
            l.set_hook(Some(lua_hook), LUA_MASKCOUNT, 1);
        }
        l.error_int(c"instruction budget exceeded (%I instructions)", budget);
    }
}

/// `ai.used()`: pushes the call's count so far and its budget -> 2.
pub(crate) fn used_binding(l: LuaCtx<'_>) -> i32 {
    let (used, budget) = with_host(l, |h| (h.used, h.config.budget));
    l.push_integer(used);
    l.push_integer(budget);
    2
}

/// A C function's cost in instruction equivalents (`EECPLuaState::Charge`): added to the call's count, which the
/// budget bounds; over the budget it raises as the hook does.
pub(crate) fn charge(l: LuaCtx<'_>, amount: i64) {
    if amount > 0 {
        with_host(l, |h| h.used += amount);
    }
    over_budget(l);
}

unsafe extern "C" fn lua_allocate(ud: *mut c_void, block: *mut c_void, old: usize, new: usize) -> *mut c_void {
    let a = &*ud.cast::<AllocState>();
    let old = if block.is_null() { 0 } else { old }; // then it is the object's type
    let cur = a.bytes.load(Ordering::Relaxed);
    if new == 0 {
        libc::free(block);
        a.bytes.store(cur.wrapping_sub(old), Ordering::Relaxed);
        return ptr::null_mut();
    }
    let next = cur.wrapping_sub(old).wrapping_add(new);
    if new > old && next > a.limit {
        a.failed.store(true, Ordering::Relaxed);
        return ptr::null_mut(); // Lua collects and tries once more, then raises "not enough memory"
    }
    let b = libc::realloc(block, new);
    if b.is_null() {
        a.failed.store(true, Ordering::Relaxed);
        return ptr::null_mut();
    }
    a.bytes.store(next, Ordering::Relaxed);
    if next > a.peak.load(Ordering::Relaxed) {
        a.peak.store(next, Ordering::Relaxed);
    }
    b
}

fn lua_panic(ctx: LuaCtx<'_>) -> i32 {
    let text = ctx.to_cstr(-1).map_or("?".into(), CStr::to_string_lossy);
    eprintln!("EECPLua: unprotected Lua error: {text}");
    std::process::abort();
}

/// The message handler: the error as text (no addresses) with a traceback.
fn lua_message(ctx: LuaCtx<'_>) -> i32 {
    let m = if ctx.type_of(1) == LUA_TSTRING { ctx.to_cstr(1) } else { deterministic_tostring(ctx, 1) };
    ctx.traceback_self(m, 1);
    1
}

// ---- the protected calls

const BASE_REMOVED: [&CStr; 5] = [c"dofile", c"loadfile", c"load", c"collectgarbage", c"warn"];
const STRING_REMOVED: [&CStr; 4] = [c"dump", c"pack", c"packsize", c"unpack"];
const MATH_REMOVED: [&CStr; 10] =
    [c"random", c"randomseed", c"sin", c"cos", c"tan", c"asin", c"acos", c"atan", c"exp", c"log"];

fn setup(l: LuaCtx<'_>) {
    l.requiref(c"_G", luaopen_base, true);
    l.requiref(c"table", luaopen_table, true);
    l.requiref(c"string", luaopen_string, true);
    l.requiref(c"math", luaopen_math, true);
    l.requiref(c"utf8", luaopen_utf8, true);
    l.set_top(0);
    l.push_global_table(); // 1
    for n in BASE_REMOVED {
        l.push_nil();
        l.set_field(1, n);
    }
    l.push_cfunction(host_cb::<CB_PRINT>);
    l.set_field(1, c"print");
    l.push_cfunction(host_cb::<CB_TOSTRING>);
    l.set_field(1, c"tostring");
    l.get_field(1, c"setmetatable");
    l.push_cclosure(host_cb::<CB_SETMETATABLE>, 1);
    l.set_field(1, c"setmetatable");
    l.push_cfunction(host_cb::<CB_REQUIRE>);
    l.set_field(1, c"require");
    l.push_cfunction(host_cb::<CB_EACH>);
    l.set_field(1, c"each");
    l.new_table();
    l.push_cfunction(host_cb::<CB_RANDOM>);
    l.set_field(-2, c"random");
    l.push_cfunction(host_cb::<CB_KEYS>);
    l.set_field(-2, c"keys");
    let (open_fn, open_ctx) = with_host(l, |h| (h.config.open, h.config.open_context));
    if let Some(open) = open_fn {
        open(l, open_ctx);
    }
    l.set_field(1, c"ai");
    l.get_field(1, c"string"); // 2 (also the strings' __index)
    for n in STRING_REMOVED {
        l.push_nil();
        l.set_field(2, n);
    }
    l.get_field(2, c"format");
    l.push_cclosure(host_cb::<CB_FORMAT>, 1);
    l.set_field(2, c"format");
    l.get_field(1, c"math"); // 3
    for n in MATH_REMOVED {
        l.push_nil();
        l.set_field(3, n);
    }
    l.get_field(1, c"table"); // 4
    l.push_cfunction(host_cb::<CB_TABLE_SORT>);
    l.set_field(4, c"sort");
    l.set_top(0);
    l.new_table();
    l.set_field(LUA_REGISTRYINDEX, LOADED_KEY);
    l.new_table();
    let mem_ref = l.ref_registry();
    with_host(l, |h| h.memory = mem_ref);
}

fn copy_job_text<'a>(ctx: LuaCtx<'_>, buf: &'a mut [u8; 256]) -> &'a CStr {
    let n = with_host(ctx, |h| {
        let bytes = h.active_job.as_ref().unwrap().text.as_bytes();
        let n = bytes.len().min(buf.len() - 1);
        buf[..n].copy_from_slice(&bytes[..n]);
        buf[n] = 0;
        n
    });
    CStr::from_bytes_with_nul(&buf[..=n]).unwrap_or(c"")
}

fn run_job(ctx: LuaCtx<'_>) -> i32 {
    let (kind, reset, optional) = with_host(ctx, |h| {
        let j = h.active_job.as_ref().expect("active LuaHost job");
        (j.kind, j.reset, j.optional)
    });
    ctx.set_top(0);
    match kind {
        JobKind::Setup => {
            setup(ctx);
            0
        }
        JobKind::Require => {
            if reset {
                ctx.new_table();
                ctx.set_field(LUA_REGISTRYINDEX, LOADED_KEY);
            }
            let mut name_buf = [0u8; 256];
            let name = copy_job_text(ctx, &mut name_buf);
            ctx.push_cfunction(host_cb::<CB_REQUIRE>);
            ctx.push_cstr(name);
            ctx.call(1, 1);
            if !ctx.is_table(1) {
                return ctx.error_cstr2(
                    c"personality '%s': the script returns a %s, not a table",
                    name,
                    ctx.type_name(ctx.type_of(1)),
                );
            }
            if ctx.get_field(1, c"step") != LUA_TFUNCTION {
                return ctx.error_cstr(c"personality '%s': no step function", name);
            }
            ctx.pop(1);
            let old = with_host(ctx, |h| h.personality);
            ctx.unref_registry(old);
            let new = ctx.ref_registry();
            with_host(ctx, |h| h.personality = new);
            0
        }
        JobKind::Entry => {
            let (personality, memory) = with_host(ctx, |h| (h.personality, h.memory));
            let mut name_buf = [0u8; 256];
            let name = copy_job_text(ctx, &mut name_buf);
            ctx.raw_geti(LUA_REGISTRYINDEX, personality as i64);
            if ctx.get_field(1, name) != LUA_TFUNCTION {
                if optional {
                    return 0;
                }
                return ctx.error_cstr(c"the personality has no %s function", name);
            }
            with_host(ctx, |h| h.job_found = true);
            let has_value = with_host(ctx, |h| h.active_job.as_ref().unwrap().value.is_some());
            if !has_value {
                ctx.push_nil();
            } else {
                let v = with_host(ctx, |h| h.active_job.as_mut().unwrap().value.take().unwrap());
                push_value(ctx, &v, 0);
                drop(v);
            }
            ctx.raw_geti(LUA_REGISTRYINDEX, memory as i64);
            ctx.call(2, 1);
            1
        }
        JobKind::Run => {
            let status = with_host(ctx, |h| {
                let j = h.active_job.as_ref().unwrap();
                ctx.load_buffer_text(&j.source, &j.chunk)
            });
            if status != LUA_OK {
                with_host(ctx, |h| h.syntax = status == LUA_ERRSYNTAX);
                ctx.error();
            }
            ctx.call(0, 1);
            1
        }
        JobKind::Restore => {
            let v = with_host(ctx, |h| h.active_job.as_mut().unwrap().value.take().expect("restore value"));
            push_value(ctx, &v, 0);
            drop(v);
            let old = with_host(ctx, |h| h.memory);
            ctx.unref_registry(old);
            let new = ctx.ref_registry();
            with_host(ctx, |h| h.memory = new);
            0
        }
    }
}

fn joined(a: &[u8], b: &[u8]) -> Vec<u8> {
    let mut v = a.to_vec();
    v.extend_from_slice(b": ");
    v.extend_from_slice(b);
    v
}

fn contains(hay: &[u8], needle: &[u8]) -> bool {
    hay.windows(needle.len()).any(|w| w == needle)
}

fn module_bytes(m: &[u8]) -> &[u8] {
    if m.is_empty() {
        m
    } else {
        &m[..m.len() - 1]
    }
}

const MEMORY_MAGIC: &[u8; 4] = b"EELM";
const MEMORY_VERSION: u8 = 1;

// ---- the state's entry points (`EECPLuaState`'s methods)

impl LuaHost {
    pub(crate) fn session(&self) -> std::sync::Arc<crate::ai::Session> {
        self.host().config.session.clone()
    }

    /// Makes a state (`EECPLuaState::EECPLuaState`): check [`is_open`].
    pub fn new(config: Config) -> LuaHost {
        let mut host = Self::allocate(config);
        let Some(state) = host.state else { return host };
        // SAFETY: allocate returned a live state owned by host.
        unsafe {
            lua_atpanic(state.as_ptr(), host_cb::<CB_PANIC>);
        }
        let mut j = Job::new(JobKind::Setup);
        if !host.call(&mut j, None, b"setup") {
            let e = std::mem::take(&mut host.error);
            host.close();
            host.fail(Status::NoState, e);
        }
        host
    }

    /// Create a state before installing any libraries. The unit bindings'
    /// golden driver installs a smaller set and measures every allocation.
    fn allocate(mut config: Config) -> LuaHost {
        let world = config.world.take().map(|(publication, owner)| (publication.read(), owner));
        let rng = config.seed;
        let limit = config.memory_limit;
        let host = RefCell::new(Host {
            #[cfg(test)]
            replay_output: String::new(),
            config,
            rng,
            used: 0,
            over_budget: false,
            personality: LUA_NOREF,
            memory: LUA_NOREF,
            module: Vec::new(),
            status: Status::Ok,
            no_file: false,
            syntax: false,
            active_job: None,
            job_found: false,
            sort_scratch: Vec::new(),
        });
        let alloc = Rc::new(AllocState {
            world,
            host,
            bytes: AtomicUsize::new(0),
            peak: AtomicUsize::new(0),
            limit,
            failed: AtomicBool::new(false),
        });
        let mut host = LuaHost { state: None, alloc, error: Vec::new() };
        let alloc_ptr = Rc::as_ptr(&host.alloc).cast_mut().cast();
        // SAFETY: `host.alloc` is heap-allocated and outlives the Lua state; Lua receives it as allocator ud.
        let l = unsafe { lua_newstate(lua_allocate, alloc_ptr, HASH_SEED) };
        let Some(nn) = NonNull::new(l) else {
            host.fail(Status::NoState, b"lua_newstate failed (memory limit too small?)".to_vec());
            return host;
        };
        host.state = Some(nn);
        host
    }

    fn close(&mut self) {
        if let Some(state) = self.state.take() {
            // SAFETY: only lua_newstate supplies this handle. Taking it closes it once,
            // with no outstanding host borrow and with allocator userdata still live.
            unsafe { lua_close(state.as_ptr()) }
        }
    }

    /// Shared access to the inner `Host` while no Lua call is active.
    #[inline(always)]
    fn host(&self) -> Ref<'_, Host> {
        self.alloc.host.borrow()
    }

    /// Exclusive access to the inner `Host` while no Lua call is active (never held across a Lua API call).
    #[inline(always)]
    fn host_mut(&mut self) -> RefMut<'_, Host> {
        self.alloc.host.borrow_mut()
    }

    fn fail(&mut self, status: Status, error: Vec<u8>) -> bool {
        self.alloc.host.borrow_mut().status = status;
        self.error = error;
        false
    }

    fn no_state(&mut self) -> bool {
        self.fail(Status::NoState, b"no Lua state".to_vec())
    }

    /// Runs a job in lua_pcall with the budget; with `result`, converts the job's result into it.
    fn call(&mut self, job: &mut Job<'_>, result: Option<&mut Value>, what: &[u8]) -> bool {
        self.error.clear();
        {
            let mut h = self.host_mut();
            h.status = Status::Ok;
            h.active_job = Some(JobOwned::from_job(job));
            h.job_found = false;
            h.used = 0;
            h.over_budget = false;
            h.no_file = false;
            h.syntax = false;
        }
        let ctx = self.ctx();
        self.alloc.failed.store(false, Ordering::Relaxed);
        let base = ctx.get_top();
        ctx.push_cfunction(host_cb::<CB_MESSAGE>);
        ctx.push_cfunction(host_cb::<CB_RUN_JOB>);
        ctx.set_hook(Some(lua_hook), LUA_MASKCOUNT, HOOK_STEP as i32);
        let status = ctx.pcall(0, 1, base + 1);
        ctx.set_hook(None, 0, 0);
        {
            let mut h = self.alloc.host.borrow_mut();
            job.found = h.job_found;
            h.active_job = None;
        }
        let mut failure = None;
        if status != LUA_OK {
            let msg = ctx.to_cstr(-1).map_or(&b"error"[..], CStr::to_bytes);
            let message = joined(what, msg);
            // a memory error re-raised by require arrives as a runtime error with Lua's memory message
            let alloc_failed = self.alloc.failed.load(Ordering::Relaxed);
            let s = {
                let h = self.host();
                let memory = status == LUA_ERRMEM || (alloc_failed && contains(&message, b"not enough memory"));
                if h.over_budget {
                    Status::Budget
                } else if memory {
                    Status::Memory
                } else if h.syntax {
                    Status::Syntax
                } else if h.no_file {
                    Status::NoFile
                } else {
                    Status::Runtime
                }
            };
            failure = Some((s, message));
        } else if let Some(out) = result {
            let mut c = Converter::new(ctx, b"result");
            match c.convert(-1) {
                Some(v) => *out = v,
                None => failure = Some((Status::BadValue, joined(what, &c.error))),
            }
        }
        ctx.set_top(base);
        match failure {
            Some((status, message)) => self.fail(status, message),
            None => true,
        }
    }

    /// TEST ONLY: the raw Lua state for a parse-only test.
    #[cfg(test)]
    pub(crate) fn raw_state(&self) -> *mut lua_State {
        self.state.map_or(std::ptr::null_mut(), |s| s.as_ptr())
    }

    pub fn is_open(&self) -> bool {
        self.state.is_some()
    }
    pub fn status(&self) -> Status {
        self.host().status
    }
    pub fn error(&self) -> &[u8] {
        &self.error
    }
    pub fn used(&self) -> i64 {
        self.host().used
    }
    pub fn memory_used(&self) -> usize {
        self.alloc.bytes.load(Ordering::Relaxed)
    }
    pub fn memory_peak(&self) -> usize {
        self.alloc.peak.load(Ordering::Relaxed)
    }
    pub fn rng_state(&self) -> u64 {
        self.host().rng
    }
    pub fn random(&mut self) -> u64 {
        lua_value::splitmix(&mut self.host_mut().rng)
    }

    /// `LoadPersonality` (`reload` false) / `Reload` (true): require(module), which must return a table with a step
    /// function.
    pub fn load(&mut self, module: Option<&CStr>, reload: bool) -> bool {
        if !self.is_open() {
            return self.no_state();
        }
        let text = {
            let mut h = self.host_mut();
            if reload {
                if h.module.is_empty() {
                    drop(h);
                    return self.fail(Status::NotLoaded, b"no personality loaded".to_vec());
                }
            } else {
                h.module = module.expect("module name required").to_bytes_with_nul().to_vec();
            }
            h.module.clone()
        };
        let mut j = Job::new(JobKind::Require);
        j.text = CStr::from_bytes_with_nul(&text).unwrap_or(c"");
        j.reset = reload;
        self.call(&mut j, None, &text[..text.len() - 1])
    }

    /// `Init`/`Step`/`CallOptional`: personality[name](view, memory) with `budget` (0: the config's) -> its result
    /// converted into `out` (nil when there is no such function: `found` false, an error unless `optional`).
    pub fn entry(
        &mut self,
        name: &CStr,
        optional: bool,
        view: &Value,
        budget: i64,
        out: &mut Value,
        found: &mut bool,
    ) -> bool {
        *out = Value::Nil;
        *found = false;
        if !self.is_open() {
            return self.no_state();
        }
        let (personality, mut what, saved, check_mem) = {
            let mut h = self.host_mut();
            let p = h.personality;
            let what = module_bytes(&h.module).to_vec();
            let saved = h.config.budget;
            if budget > 0 {
                h.config.budget = budget;
            }
            (p, what, saved, h.config.check_memory)
        };
        if personality == LUA_NOREF || personality == LUA_REFNIL {
            self.host_mut().config.budget = saved;
            return self.fail(Status::NotLoaded, b"no personality loaded".to_vec());
        }
        let mut j = Job::new(JobKind::Entry);
        j.text = name;
        j.optional = optional;
        j.value = Some(view);
        what.push(b'.');
        what.extend_from_slice(name.to_bytes());
        let ok = self.call(&mut j, Some(out), &what);
        self.host_mut().config.budget = saved;
        if !ok {
            return false;
        }
        *found = j.found;
        if !j.found {
            *out = Value::Nil;
        }
        !check_mem || self.check_memory()
    }

    /// `Run`: a chunk of source text (mode "t") with the budget -> its first result.
    pub fn run(&mut self, source: &[u8], name: &CStr, out: &mut Value) -> bool {
        *out = Value::Nil;
        if !self.is_open() {
            return self.no_state();
        }
        let mut chunk = b"=".to_vec();
        chunk.extend_from_slice(name.to_bytes_with_nul());
        let mut j = Job::new(JobKind::Run);
        j.source = source;
        j.chunk = CStr::from_bytes_with_nul(&chunk).unwrap_or(c"");
        self.call(&mut j, Some(out), name.to_bytes())
    }

    #[inline(always)]
    fn ctx(&self) -> LuaCtx<'_> {
        LuaCtx::from_raw(self.state.expect("open Lua state").as_ptr())
    }

    /// `GetMemory`: the memory table converted.
    pub fn get_memory(&mut self) -> Option<Value> {
        if !self.is_open() {
            self.no_state();
            return None;
        }
        self.error.clear();
        let memory = {
            let mut h = self.host_mut();
            h.status = Status::Ok;
            h.memory
        };
        let ctx = self.ctx();
        let base = ctx.get_top();
        ctx.raw_geti(LUA_REGISTRYINDEX, memory as i64);
        let mut c = Converter::new(ctx, b"memory");
        let v = c.convert(-1);
        ctx.set_top(base);
        if v.is_none() {
            self.fail(Status::BadValue, c.error);
        }
        v
    }

    /// After a step under `check_memory`: `get_memory`'s answer and status without building the value.
    fn check_memory(&mut self) -> bool {
        if self.is_open() {
            let memory = self.host().memory;
            let ctx = self.ctx();
            let base = ctx.get_top();
            ctx.raw_geti(LUA_REGISTRYINDEX, memory as i64);
            let mut c = Converter::new(ctx, b"");
            let ok = c.check(-1);
            ctx.set_top(base);
            if ok {
                self.error.clear();
                self.host_mut().status = Status::Ok;
                return true;
            }
        }
        self.get_memory().is_some()
    }

    /// `SaveMemory`: "EELM", version 1, the RNG state as u64 LE, the memory table's bytes.
    pub fn save_memory(&mut self, out: &mut Vec<u8>) -> bool {
        out.clear();
        let Some(memory) = self.get_memory() else { return false };
        out.extend_from_slice(MEMORY_MAGIC);
        out.push(MEMORY_VERSION);
        out.extend_from_slice(&self.rng_state().to_le_bytes());
        lua_value::encode(&memory, out);
        true
    }

    /// `RestoreMemory`: the memory and the RNG state back from [`save_memory`]'s bytes (a loaded game: after the
    /// personality's load, instead of its init).
    pub fn restore_memory(&mut self, b: &[u8]) -> bool {
        if !self.is_open() {
            return self.no_state();
        }
        let mut at = 5;
        let rng = if b.len() < 5 || &b[..4] != MEMORY_MAGIC || b[4] != MEMORY_VERSION {
            None
        } else {
            lua_value::get_u64(b, &mut at)
        };
        let Some(rng) = rng else {
            return self.fail(Status::BadValue, b"memory: not an EELM version 1 block".to_vec());
        };
        let memory = match lua_value::decode(b, &mut at) {
            Ok(v) => v,
            Err(e) => return self.fail(Status::BadValue, joined(b"memory", e.as_bytes())),
        };
        if at != b.len() {
            return self.fail(Status::BadValue, b"memory: bytes after the table".to_vec());
        }
        if !matches!(memory, Value::Map(_) | Value::Array(_)) {
            return self.fail(Status::BadValue, b"memory: not a table".to_vec());
        }
        let mut j = Job::new(JobKind::Restore);
        j.value = Some(&memory);
        if !self.call(&mut j, None, b"restore memory") {
            return false;
        }
        self.host_mut().rng = rng;
        true
    }
}

/// Run the unit helper golden with its own output and the same allocator,
/// seed and close semantics as a script. No libraries are loaded implicitly.
#[cfg(test)]
pub(super) fn replay(run: impl FnOnce(LuaCtx<'_>, &LuaHost)) -> String {
    let mut host = LuaHost::allocate(Config {
        session: Default::default(),
        world: None,
        seed: 0,
        memory_limit: usize::MAX,
        budget: 0,
        read: None,
        write: None,
        check_memory: false,
        open: None,
        open_context: ptr::null_mut(),
    });
    assert!(host.is_open());
    run(host.ctx(), &host);
    host.close();
    assert_eq!(host.memory_used(), 0);
    let mut state = host.host_mut();
    std::mem::take(&mut state.replay_output)
}

#[cfg(test)]
pub(super) fn replay_output(ctx: LuaCtx<'_>, text: &str) {
    with_host(ctx, |host| host.replay_output.push_str(text));
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ai::golden_lua::{gen_value, set, text, Gen, GOLDEN};
    use std::cell::RefCell;
    use std::path::PathBuf;

    #[derive(Default)]
    struct Printed(Rc<RefCell<Vec<Vec<u8>>>>);

    impl Printed {
        fn writer(&self) -> WriteFn {
            let lines = Rc::clone(&self.0);
            Rc::new(move |text| lines.borrow_mut().push(text.to_bytes().to_vec()))
        }

        fn take(&self) -> Vec<Vec<u8>> {
            self.0.take()
        }
    }

    fn lua_cost(ctx: LuaCtx<'_>) -> i32 {
        ctx.charge(ctx.check_integer(1));
        ctx.push_integer(7);
        1
    }

    // ai.used as the bindings register it (EECPNextUnits.cpp LuaUsed)
    const TEST_CBS: &[fn(LuaCtx<'_>) -> i32] = &[lua_cost, used_binding];

    unsafe extern "C-unwind" fn test_cb<const K: usize>(l: *mut lua_State) -> i32 {
        TEST_CBS[K](LuaCtx::from_raw(l))
    }

    fn open_test(l: LuaCtx<'_>, _: *mut c_void) {
        l.push_cfunction(test_cb::<0>);
        l.set_field(-2, c"cost");
        l.push_cfunction(test_cb::<1>);
        l.set_field(-2, c"used");
    }

    fn config(seed: u64) -> Config {
        Config {
            session: Default::default(),
            world: None,
            seed,
            budget: 100_000,
            memory_limit: 2_000_000,
            read: None,
            write: None,
            check_memory: false,
            open: Some(open_test),
            open_context: ptr::null_mut(),
        }
    }

    #[test]
    fn world_binding_is_local_to_its_interpreter_and_releases_the_config_borrow() {
        struct TestOwner;
        impl crate::world::game_hooks::GameWorld for TestOwner {
            fn read(&self, _: &'static std::panic::Location<'static>, f: &mut dyn FnMut(&crate::World)) {
                f(&crate::World::new());
            }
            fn write(&self, _: &'static std::panic::Location<'static>, _: &mut dyn FnMut(&mut crate::World)) {
                unreachable!()
            }
        }
        let mut gameplay = config(10);
        gameplay.world = Some((crate::world::WorldRead::unpublished().publication(), &TestOwner));
        let script = LuaHost::new(gameplay);
        let replay = LuaHost::new(config(11));
        with_binding_read(script.ctx(), |world| {
            let token = world.expect("configured world");
            with_binding_read(replay.ctx(), |other| assert!(other.is_none()));
            with_binding_read(script.ctx(), |nested| assert!(std::ptr::eq(token, nested.unwrap())));
            let mut visited = false;
            with_host(script.ctx(), |host| {
                assert_eq!(host.config.seed, 10);
                binding_owner(script.ctx()).read(std::panic::Location::caller(), &mut |_| visited = true);
            });
            assert!(visited);
            assert!(token.view().is_none());
        });
    }

    #[test]
    fn state_and_callbacks_share_only_the_configured_session() {
        let host = LuaHost::new(config(10));
        let other = LuaHost::new(config(11));
        let owner = host.session();
        assert!(std::sync::Arc::ptr_eq(&owner, &session(host.ctx())));
        assert!(!std::sync::Arc::ptr_eq(&owner, &session(other.ctx())));
        super::super::chat::push(&owner, 3, b"hello");
        assert_eq!(super::super::chat::poll(&other.session()), None);
        assert_eq!(super::super::chat::poll(&session(host.ctx())), Some((3, b"hello".to_vec())));
    }

    #[test]
    fn script_output_stays_with_its_writer_during_nested_execution() {
        let inner = Printed::default();
        let mut settings = config(15);
        settings.write = Some(inner.writer());
        let nested = RefCell::new(LuaHost::new(settings));

        let outer = Printed::default();
        let writer = outer.writer();
        let mut settings = config(11);
        settings.write = Some(Rc::new(move |text| {
            if nested.borrow_mut().run(b"print('inside')", c"inner", &mut Value::Nil) {
                writer(text);
            }
        }));
        let mut host = LuaHost::new(settings);
        assert!(host.run(b"print('first'); print('second')", c"outer", &mut Value::Nil));
        assert_eq!(outer.take(), [b"first".to_vec(), b"second".to_vec()]);
        assert_eq!(inner.take(), [b"inside".to_vec(), b"inside".to_vec()]);
        drop(host);
        assert_eq!(Rc::strong_count(&outer.0), 1);
        assert_eq!(Rc::strong_count(&inner.0), 1);
    }

    #[test]
    fn a_reader_can_run_and_close_a_different_state() {
        let mut nested = Some(LuaHost::new(config(15)));
        let closed = Rc::clone(&nested.as_ref().unwrap().alloc);
        let mut settings = config(11);
        settings.read = Some(Box::new(move |_| {
            let mut host = nested.take()?;
            let mut value = Value::Nil;
            if host.run(b"ai.cost(123); return ai.random(2, 2)", c"nested", &mut value)
                && value == Value::Int(2)
                && host.used() == 123
            {
                Some(b"ai.cost(61); return ai.random(3, 3)".to_vec())
            } else {
                None
            }
        }));
        let mut host = LuaHost::new(settings);
        let mut value = Value::Nil;
        assert!(host.run(b"return require('inner')", c"outer", &mut value));
        assert_eq!(value, Value::Int(3));
        assert_eq!(host.used(), 61);
        assert_eq!(closed.bytes.load(Ordering::Relaxed), 0);
        assert!(host.memory_used() > 0);
        let mut expected = 11;
        lua_value::splitmix(&mut expected);
        assert_eq!(host.rng_state(), expected);
    }

    #[test]
    fn failed_setup_releases_the_state_once() {
        let mut settings = config(5);
        settings.open = Some(|ctx, _| {
            ctx.error_msg(c"setup failed");
        });
        let host = LuaHost::new(settings);
        assert!(!host.is_open());
        assert_eq!(host.status(), Status::NoState);
        assert!(contains(host.error(), b"setup failed"));
        assert!(host.memory_peak() > 0);
        assert_eq!(host.memory_used(), 0);
        let alloc = Rc::downgrade(&host.alloc);
        drop(host);
        assert!(alloc.upgrade().is_none());
    }

    fn make_reader(folder: PathBuf) -> ReadFn {
        Box::new(move |path: &str| {
            let rel = path.replace('\\', "/");
            std::fs::read(folder.join(rel)).ok()
        })
    }

    fn s(t: &str) -> Value {
        Value::Str(t.as_bytes().to_vec())
    }

    fn view(mode: &str) -> Value {
        let mut v = Vec::new();
        set(&mut v, OwnedKey::Str(b"mode".to_vec()), s(mode));
        let key = |t: &str| OwnedKey::Str(t.as_bytes().to_vec());
        match mode {
            "echo" => {
                let mut p = Vec::new();
                set(&mut p, key("name"), Value::Str(b"a\0b".to_vec()));
                set(&mut p, key("big"), Value::Int(i64::MIN));
                set(&mut p, key("flag"), Value::Bool(false));
                let mut l: Vec<Value> = (0..5).map(|i| Value::Int(i * 10)).collect();
                l.push(Value::Nil);
                l.push(Value::Int(7));
                set(&mut p, key("list"), Value::Array(l));
                let mut u = Vec::new();
                set(&mut u, OwnedKey::Int(1007), s("clubman"));
                set(&mut u, OwnedKey::Int(-3), s("tower"));
                set(&mut u, key("nil"), Value::Nil);
                set(&mut p, key("units"), Value::Map(u));
                set(&mut p, key("empty"), Value::Map(Vec::new()));
                set(&mut p, key("emptya"), Value::Array(Vec::new()));
                set(&mut v, key("payload"), Value::Map(p));
            }
            "keys" => {
                let mut p = Vec::new();
                set(&mut p, key("zeta"), Value::Int(1));
                set(&mut p, OwnedKey::Int(40), Value::Int(1));
                set(&mut p, key("alpha"), Value::Int(1));
                set(&mut v, key("payload"), Value::Map(p));
            }
            "big" => {
                let mut g = Gen(77);
                set(&mut v, key("payload"), Value::Array((0..300).map(|_| gen_value(&mut g, 0)).collect()));
            }
            _ => {}
        }
        Value::Map(v)
    }

    fn c_text(b: &[u8]) -> String {
        // as the driver's printf("%s"): up to the first NUL
        let end = b.iter().position(|&c| c == 0).unwrap_or(b.len());
        String::from_utf8_lossy(&b[..end]).into_owned()
    }

    fn report(printed: &Printed, out: &mut Vec<String>, hr: &LuaHost, what: &str, ok: bool, result: Option<&Value>) {
        let mut line = format!(
            "{what} -> {} status={} instr={} mem={} peak={} rng={}",
            if ok { "ok" } else { "FAIL" },
            status_name(hr.status() as u32).to_str().unwrap(),
            hr.used(),
            hr.memory_used(),
            hr.memory_peak(),
            hr.rng_state()
        );
        if let Some(r) = result {
            line += &format!(" result={}", text(r));
        }
        out.extend(line.split('\n').map(str::to_string));
        if !hr.error().is_empty() {
            out.extend(format!("  error: {}", c_text(hr.error())).split('\n').map(str::to_string));
        }
        for t in printed.take() {
            out.extend(format!("  print: {}", c_text(&t)).split('\n').map(str::to_string));
        }
    }

    fn hex(b: &[u8]) -> String {
        b.iter().map(|c| format!("{c:02x}")).collect()
    }

    /// golden_lua.txt's part B: the driver's commands (chunks.txt) on the Rust state.
    fn part_b(chunks: &str, folder: &std::path::Path) -> Vec<String> {
        let mut out = vec!["== part B".to_string()];
        let printed = Printed::default();
        let lines: Vec<&str> = chunks.lines().collect();
        let mut h: Option<LuaHost> = None;
        let mut saved: Vec<u8> = Vec::new();
        let mut i = 0;
        while i < lines.len() {
            let l = lines[i];
            i += 1;
            if l.is_empty() || l.starts_with('#') {
                continue;
            }
            let words: Vec<&str> = l.split_whitespace().collect();
            let num = |k: usize| words.get(k).map(|w| w.parse::<i64>().unwrap()).unwrap_or(0);
            match words[0] {
                "new" => {
                    let flags = num(5);
                    let config = Config {
                        session: Default::default(),
                        world: None,
                        seed: num(1) as u64,
                        budget: num(2),
                        memory_limit: num(3) as usize,
                        check_memory: num(4) != 0,
                        read: if flags & 2 != 0 { None } else { Some(make_reader(folder.to_path_buf())) },
                        write: if flags & 4 != 0 { None } else { Some(printed.writer()) },
                        open: if flags & 1 != 0 { Some(open_test) } else { None },
                        open_context: ptr::null_mut(),
                    };
                    let host = LuaHost::new(config);
                    out.push(format!("new {} open={}", &l[4..], host.is_open() as i32));
                    report(&printed, &mut out, &host, "new", host.is_open(), None);
                    h = Some(host);
                }
                "run" => {
                    let host = h.as_mut().unwrap();
                    let name = std::ffi::CString::new(words[1]).unwrap();
                    let mut src = String::new();
                    while lines[i] != "end" {
                        src += lines[i];
                        src += "\n";
                        i += 1;
                    }
                    i += 1;
                    let mut r = Value::Nil;
                    // EECPLuaState::Run takes a C string (strlen)
                    let len = src.bytes().position(|c| c == 0).unwrap_or(src.len());
                    let ok = host.run(&src.as_bytes()[..len], &name, &mut r);
                    report(&printed, &mut out, host, &format!("run {}", words[1]), ok, Some(&r));
                }
                "load" => {
                    let host = h.as_mut().unwrap();
                    let m = std::ffi::CString::new(words[1]).unwrap();
                    let ok = host.load(Some(&m), false);
                    report(&printed, &mut out, host, l, ok, None);
                }
                "reload" => {
                    let host = h.as_mut().unwrap();
                    let ok = host.load(None, true);
                    report(&printed, &mut out, host, l, ok, None);
                }
                "init" | "step" => {
                    let host = h.as_mut().unwrap();
                    let v = view(words[1]);
                    let mut o = Value::Nil;
                    let mut found = false;
                    let name = if words[0] == "init" { c"init" } else { c"step" };
                    let ok = host.entry(name, words[0] == "init", &v, 0, &mut o, &mut found);
                    report(&printed, &mut out, host, l, ok, Some(&o));
                }
                "opt" => {
                    let host = h.as_mut().unwrap();
                    let v = view(words[2]);
                    let name = std::ffi::CString::new(words[1]).unwrap();
                    let mut o = Value::Nil;
                    let mut found = true;
                    let ok = host.entry(&name, true, &v, num(3), &mut o, &mut found);
                    report(
                        &printed,
                        &mut out,
                        host,
                        &format!("{l}{}", if found { " found" } else { " notfound" }),
                        ok,
                        Some(&o),
                    );
                }
                "save" => {
                    let host = h.as_mut().unwrap();
                    let mut b = Vec::new();
                    let ok = host.save_memory(&mut b);
                    if !ok {
                        b.clear();
                    }
                    report(&printed, &mut out, host, l, ok, None);
                    out.push(format!("  bytes {} {}", b.len(), hex(&b)));
                    if ok {
                        saved = b;
                    }
                }
                "restore" => {
                    let host = h.as_mut().unwrap();
                    let (k, n) = (num(1), num(2) as usize);
                    let mut b = saved.clone();
                    if k == 1 {
                        b.truncate(n);
                    } else if k == 2 {
                        b.push(b'x');
                    } else if k == 3 && n < b.len() {
                        b[n] ^= 0x41;
                    }
                    let ok = host.restore_memory(&b);
                    report(&printed, &mut out, host, l, ok, None);
                }
                "getmem" => {
                    let host = h.as_mut().unwrap();
                    let m = host.get_memory();
                    let ok = m.is_some();
                    report(&printed, &mut out, host, l, ok, Some(m.as_ref().unwrap_or(&Value::Nil)));
                }
                "rand" => out.push(format!("rand {}", h.as_mut().unwrap().random())),
                _ => out.push(format!("unknown command {l}")),
            }
        }
        out
    }

    #[test]
    fn part_b_as_the_cpp() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src/ai/test_lua");
        let got = part_b(include_str!("golden_lua_chunks.txt"), &root);
        let all: Vec<&str> = GOLDEN.lines().collect();
        let start = all.iter().position(|l| *l == "== part B").unwrap();
        let end = all.iter().position(|l| l.starts_with("status 0 ")).unwrap();
        let want = &all[start..end];
        if std::env::var_os("EE_LUA_GOLDEN_WRITE").is_some() {
            // a declared re-baseline (another Lua version): part B replaced by this run's lines
            let lines: Vec<&str> = all[..start]
                .iter()
                .copied()
                .chain(got.iter().map(String::as_str))
                .chain(all[end..].iter().copied())
                .collect();
            let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src/ai/golden_lua.txt");
            std::fs::write(
                path,
                lines.join(
                    "
",
                ) + "
",
            )
            .unwrap();
            return;
        }
        for (i, (g, w)) in got.iter().zip(want).enumerate() {
            assert_eq!(g, w, "part B line {}", i + 1);
        }
        assert_eq!(got.len(), want.len());
        for (i, l) in all[end..].iter().enumerate() {
            let name = status_name(i as u32).to_str().unwrap();
            assert_eq!(*l, format!("status {i} {name}"));
        }
    }

    #[test]
    fn the_age_of_ai_scripts_parse() {
        // every Lua module the port ships must at least compile: load each, run nothing (the requires and the
        // globals are the game's). The path is the checkout's data/ai beside crates/ee_sim.
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data/ai");
        let config = Config {
            session: Default::default(),
            world: None,
            seed: 1,
            budget: 4_000_000,
            memory_limit: 32 << 20,
            check_memory: false,
            read: None,
            write: None,
            open: None,
            open_context: ptr::null_mut(),
        };
        let host = LuaHost::new(config);
        let ctx = LuaCtx::from_raw(host.raw_state());
        let mut checked = 0;
        let mut stack: Vec<std::path::PathBuf> = vec![root.clone()];
        while let Some(dir) = stack.pop() {
            for entry in std::fs::read_dir(&dir).expect("data/ai") {
                let path = entry.expect("entry").path();
                if path.is_dir() {
                    stack.push(path);
                } else if path.extension().is_some_and(|e| e == "lua") {
                    let bytes = std::fs::read(&path).expect("read");
                    let name = std::ffi::CString::new(path.display().to_string()).expect("name");
                    ctx.set_top(0);
                    let status = ctx.load_buffer_text(&bytes, &name);
                    let error = if status == 0 {
                        String::new()
                    } else {
                        String::from_utf8_lossy(ctx.to_bytes(-1).unwrap_or(&[])).into_owned()
                    };
                    assert_eq!(status, 0, "{}: {error}", path.display());
                    checked += 1;
                }
            }
        }
        assert!(checked >= 40, "only {checked} Lua scripts found under {}", root.display());
    }

    #[test]
    fn the_fixed_line_rule_keeps_a_lines_numbers_and_name() {
        // Grille's llm.c rule in voice.lua: the model's rewrite of a fixed line must keep every number and the player
        // it names; else the fixed line is shown. The rule's helpers are exercised directly (no game state).
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data");
        let read_root = root.clone();
        let config = Config {
            session: Default::default(),
            world: None,
            seed: 1,
            budget: 4_000_000,
            memory_limit: 32 << 20,
            check_memory: false,
            // the game asks for `Data/ai/...` (its data root); the checkout has `data/ai/...`
            read: Some(Box::new(move |path: &str| {
                let rel = path.replace('\\', "/");
                let rel = rel.strip_prefix("Data/").or_else(|| rel.strip_prefix("data/")).unwrap_or(&rel).to_string();
                std::fs::read(read_root.join(rel)).ok()
            })),
            write: None,
            open: Some(open_test),
            open_context: ptr::null_mut(),
        };
        let mut host = LuaHost::new(config);
        let src = r#"
            local V = require("ageofai.voice")
            local nums = V._numbers_in("Cosimo pays 1,200 gold and 99 to {them}")
            local need = {nums = nums, name = "Ann"}
            local keeps = V._kept("He pays 1,200 and 99 to Ann", need)
            local loses_number = V._kept("He pays 1,200 to Ann", need)
            local loses_name = V._kept("He pays 1,200 and 99 to Bob", need)
            local none = V._kept("anything", nil)
            return (keeps and not loses_number and not loses_name and none) and "kept" or "BROKEN"
        "#;
        let mut r = Value::Nil;
        assert!(
            host.run(src.as_bytes(), c"fixed_line", &mut r),
            "the chunk failed to run: {}",
            String::from_utf8_lossy(host.error())
        );
        assert_eq!(r, Value::Str(b"kept".to_vec()), "the fixed-line rule: {r:?}");
    }

    #[test]
    fn the_packing_keeps_a_neighbours_way_out() {
        // packing.c's pack_neighbours_ok/pack_leads_out over a fake map: the one placeable spot would shut an old
        // house in (its last free ring tile is the new footprint), so it is refused (the log's pocket=1) and no spot
        // is chosen; with the house and its blockers gone the same search finds one. The map is plain Lua: packing.lua
        // reads the game only through `ai`, so the test states the ground itself.
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data");
        let read_root = root.clone();
        let config = Config {
            session: Default::default(),
            world: None,
            seed: 1,
            budget: 4_000_000,
            memory_limit: 32 << 20,
            check_memory: false,
            read: Some(Box::new(move |path: &str| {
                let rel = path.replace('\\', "/");
                let rel = rel.strip_prefix("Data/").or_else(|| rel.strip_prefix("data/")).unwrap_or(&rel).to_string();
                std::fs::read(read_root.join(rel)).ok()
            })),
            write: None,
            open: None,
            open_context: ptr::null_mut(),
        };
        let mut host = LuaHost::new(config);
        let src = r#"
            local logs = {}
            print = function(...)
                local parts = {}
                for i = 1, select('#', ...) do parts[i] = tostring(select(i, ...)) end
                logs[#logs + 1] = table.concat(parts, " ")
            end
            -- the old house O at 10,10, its ring blocked except (11,11), a kin house K at 13,10 for the search
            local blds = {
                {type = "b_house", x = 10, y = 10},
                {type = "b_house", x = 13, y = 10},
                {type = "b_tower", x = 9, y = 9}, {type = "b_tower", x = 10, y = 9},
                {type = "b_tower", x = 11, y = 9}, {type = "b_tower", x = 9, y = 10},
                {type = "b_tower", x = 11, y = 10}, {type = "b_tower", x = 12, y = 10},
                {type = "b_tower", x = 9, y = 11}, {type = "b_tower", x = 10, y = 11},
            }
            local under = {}
            local function relist()
                under = {}
                for _, b in ipairs(blds) do
                    for ty = b.y, b.y + 0 do for tx = b.x, b.x + 0 do under[tx * 4096 + ty] = true end end
                end
            end
            relist()
            local mode = "pocket"
            ai = {
                class = function(t)
                    if t == "b_barracks" then return {size = 2} end
                    return {size = 1}
                end,
                units = function()
                    local ids = {}
                    for i = 1, #blds do ids[i] = i end
                    return ids
                end,
                get = function(ids, _cols)
                    local out = {type = {}, x = {}, y = {}}
                    for k, id in ipairs(ids) do
                        out.type[k], out.x[k], out.y[k] = blds[id].type, blds[id].x, blds[id].y
                    end
                    return out
                end,
                tile = function(x, y)
                    if x < 1 or y < 1 or x > 48 or y > 48 then return nil end
                    return {explored = true, continent = under[x * 4096 + y] and 0 or 7}
                end,
                can_place = function(_t, x, y)
                    if mode == "pocket" then return x == 11 and y == 11 end
                    for ty = y, y + 1 do
                        for tx = x, x + 1 do
                            if tx < 1 or ty < 1 or tx > 48 or ty > 48 or under[tx * 4096 + ty] then return false end
                        end
                    end
                    return true
                end,
                resources = function() return {} end,
                seen = function() return {} end,
                danger = function() return 0 end,
            }
            local P = require("ageofai.packing")
            local view = {town_x = 20, town_y = 20, time = 100000}
            local spot = P.spot(view, {}, "b_barracks")
            local pocket = logs[#logs] or ""
            -- control: only the kin house stands; a spot must be found
            blds = {{type = "b_house", x = 13, y = 10}}
            relist()
            mode = "free"
            local spot2 = P.spot(view, {}, "b_barracks")
            local found = logs[#logs] or ""
            return string.format("%s|%s|%s|%s", tostring(spot == nil),
                tostring(string.find(pocket, "pocket=1", 1, true) ~= nil),
                tostring(spot2 ~= nil), tostring(string.find(found, "packing spot", 1, true) ~= nil))
        "#;
        let mut r = Value::Nil;
        assert!(
            host.run(src.as_bytes(), c"packing", &mut r),
            "the chunk failed to run: {}",
            String::from_utf8_lossy(host.error())
        );
        assert_eq!(r, Value::Str(b"true|true|true|true".to_vec()), "the shut-in spot and the control spot: {r:?}");
    }

    #[test]
    fn the_fort_corners_and_walls_hold() {
        // expand.c FORT's geometry over fake ground: the four corners round the mine (SF_R), the guard it wants
        // (a third of the citizens, 8 once an enemy was seen, at most 12), and a wall run between two corners on the
        // side after the open one, as far as the stock goes (towns.lua's sf_corner/ex_guard_want/ex_fort_walls).
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data");
        let read_root = root.clone();
        let config = Config {
            session: Default::default(),
            world: None,
            seed: 1,
            budget: 8_000_000,
            memory_limit: 64 << 20,
            check_memory: false,
            read: Some(Box::new(move |path: &str| {
                let rel = path.replace('\\', "/");
                let rel = rel.strip_prefix("Data/").or_else(|| rel.strip_prefix("data/")).unwrap_or(&rel).to_string();
                std::fs::read(read_root.join(rel)).ok()
            })),
            write: None,
            open: None,
            open_context: ptr::null_mut(),
        };
        let mut host = LuaHost::new(config);
        let src = r#"
            local walls = {}
            ai = {
                tile = function(x, y)
                    if x < 1 or y < 1 or x > 100 or y > 100 then return nil end
                    return {explored = true, continent = 7}
                end,
                can_place = function() return true end,
                units = function() return {1, 2} end,
                wall = function(ids, t, x1, y1, x2, y2)
                    walls[#walls + 1] = {t = t, x1 = x1, y1 = y1, x2 = x2, y2 = y2, n = #ids}
                    return "ok"
                end,
            }
            local T = require("ageofai.towns")
            local f = {x = 50, y = 50}
            local corners = {}
            for k = 0, 3 do
                local x, y = T._sf_corner(f, k)
                corners[#corners + 1] = string.format("%d,%d", x, y)
            end
            local view = {
                town_x = 20, town_y = 20, time = 100000,
                costs = {{type = "b_wall_space", cost = {food = 0, wood = 0, stone = 10, gold = 0, iron = 0}}},
                stock = {food = 0, wood = 0, stone = 200, gold = 0, iron = 0},
            }
            local x = {cont = 1, fort = {x = 50, y = 50, open = 0, tries = 0}}
            T._ex_fort_walls(view, x)
            local w = walls[1]
            local wall = w and string.format("%s %d,%d-%d,%d n=%d tries=%d walls=%d", w.t, w.x1, w.y1, w.x2, w.y2,
                w.n, x.fort.tries, x.walls) or "none"
            -- the guard wanted: base 3; a third of the citizens; 8 on a recent enemy; at most 12
            local S = require("ageofai.settings")
            local was = S.expand_islands
            S.expand_islands = 256
            local base = T._ex_guard_want({ncit = 0, foe_t = 0}, 100000)
            local third = T._ex_guard_want({ncit = 30, foe_t = 0}, 100000)
            local cap = T._ex_guard_want({ncit = 60, foe_t = 0}, 100000)
            local foe = T._ex_guard_want({ncit = 10, foe_t = 10000}, 100000)
            local foe_old = T._ex_guard_want({ncit = 10, foe_t = 10000}, 100000 + 400000)
            S.expand_islands = was
            return string.format("%s|%s|%d %d %d %d %d", table.concat(corners, " "), wall, base, third, cap, foe, foe_old)
        "#;
        let mut r = Value::Nil;
        assert!(
            host.run(src.as_bytes(), c"fort", &mut r),
            "the chunk failed to run: {}",
            String::from_utf8_lossy(host.error())
        );
        assert_eq!(
            r,
            Value::Str(b"46,46 54,46 54,54 46,54|b_wall_space 54,48-54,52 n=2 tries=1 walls=1|3 10 12 8 3".to_vec()),
            "the fort's corners, wall and guard: {r:?}"
        );
    }

    #[test]
    fn citizens_useful_counts_only_those_that_can_work() {
        // expand.c citizens_useful: aboard/inside, on a land with a drop site, or able to build one (wood for a
        // Settlement) count; a stranded citizen counts only when a free transport on its sea and a drop site's shore
        // on that sea could fetch it. The fake world: drop site land 1, one citizen there, one stranded on land 2, one
        // aboard; then wood for a Settlement; then a free transport on the stranded land's sea.
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data");
        let read_root = root.clone();
        let config = Config {
            session: Default::default(),
            world: None,
            seed: 1,
            budget: 8_000_000,
            memory_limit: 64 << 20,
            check_memory: false,
            read: Some(Box::new(move |path: &str| {
                let rel = path.replace('\\', "/");
                let rel = rel.strip_prefix("Data/").or_else(|| rel.strip_prefix("data/")).unwrap_or(&rel).to_string();
                std::fs::read(read_root.join(rel)).ok()
            })),
            write: None,
            open: None,
            open_context: ptr::null_mut(),
        };
        let mut host = LuaHost::new(config);
        let src = r#"
            local transports = {}
            ai = {
                units = function(f)
                    if f ~= nil and f.category == "building" then return {1} end
                    if f ~= nil and f.category == "transport" then return transports end
                    if f ~= nil and f.category == "citizen" then return {10, 11, 12} end
                    return {}
                end,
                get = function(ids, _cols)
                    local out = {type = {}, x = {}, y = {}, inside = {}, cargo = {}}
                    for i, id in ipairs(ids) do
                        if id == 1 then out.type[i], out.x[i], out.y[i] = "b_settlement", 10, 10 end
                        if id == 10 then out.x[i], out.y[i] = 12, 10 end
                        if id == 11 then out.x[i], out.y[i] = 30, 30 end
                        if id == 12 then out.x[i], out.y[i], out.inside[i] = 31, 30, 5 end
                    end
                    return out
                end,
                unit = function(id)
                    if id == 20 then return {id = 20, type = "b_transport", cargo = 0, x = 33, y = 30} end
                    return nil
                end,
                class = function(t)
                    if t == "b_transport" then return {transport = 4} end
                    return {size = 1}
                end,
                tile = function(x, y)
                    if x >= 30 and x <= 40 and y >= 30 and y <= 40 then return {explored = true, continent = 2, sea = 0} end
                    if x >= 32 and x <= 36 and y >= 28 and y <= 32 then return {explored = true, continent = 0, sea = 5} end
                    if x >= 0 and x <= 20 and y >= 0 and y <= 20 then return {explored = true, continent = 1, sea = 0} end
                    return nil
                end,
                shore = function(x, y, o)
                    if x == 30 and y == 30 then return 32, 30, 5 end
                    if x == 10 and y == 10 then return 12, 10, 5 end
                    if x == 33 and y == 30 then return 32, 30, 5 end
                    return nil
                end,
            }
            local T = require("ageofai.towns")
            local view = {
                town_x = 10, town_y = 10, time = 100000,
                costs = {{type = "b_settlement", cost = {food = 0, wood = 50, stone = 0, gold = 0, iron = 0}}},
                stock = {food = 0, wood = 0, stone = 0, gold = 0, iron = 0},
            }
            local n1, s1 = T.citizens_useful(view, {})
            view.stock.wood = 100
            local n2, s2 = T.citizens_useful(view, {})
            view.stock.wood = 0
            transports = {20}
            local n3, s3 = T.citizens_useful(view, {})
            return string.format("%d %d|%d %d|%d %d", n1, s1, n2, s2, n3, s3)
        "#;
        let mut r = Value::Nil;
        assert!(
            host.run(src.as_bytes(), c"useful", &mut r),
            "the chunk failed to run: {}",
            String::from_utf8_lossy(host.error())
        );
        assert_eq!(r, Value::Str(b"2 1|3 0|3 0".to_vec()), "the useful/stranded split: {r:?}");
    }

    #[test]
    fn a_taken_site_is_forgotten() {
        // towns.c site_taken: a site the detachments failed at is forgotten once its own town went up at it (a town
        // within 18 tiles). towns.lua founds the claim and cannot reach the detachments' memory (detach requires
        // towns), so detach.lua prunes it on its step; the fake memory states the three sites and the one town.
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data");
        let read_root = root.clone();
        let config = Config {
            session: Default::default(),
            world: None,
            seed: 1,
            budget: 4_000_000,
            memory_limit: 32 << 20,
            check_memory: false,
            read: Some(Box::new(move |path: &str| {
                let rel = path.replace('\\', "/");
                let rel = rel.strip_prefix("Data/").or_else(|| rel.strip_prefix("data/")).unwrap_or(&rel).to_string();
                std::fs::read(read_root.join(rel)).ok()
            })),
            write: None,
            open: None,
            open_context: ptr::null_mut(),
        };
        let mut host = LuaHost::new(config);
        let src = r#"
            ai = {time = function() return 1000 end, memory = function() return {} end}
            local D = require("ageofai.detach")
            local mem = {towns = {towns = {{state = 1, x = 10, y = 10}}}}
            local d = {sites = {
                {x = 10, y = 12, tries = 2, fails = 1, t = 5000, foe_hp = 0, hit_t = 0},
                {x = 50, y = 50, tries = 1, fails = 1, t = 5000, foe_hp = 0, hit_t = 0},
                {x = 60, y = 60, tries = 1, fails = 0, t = 0, foe_hp = 0, hit_t = 7000},
            }}
            D._sites_forget(mem, d)
            local out = {}
            for _, s in ipairs(d.sites) do out[#out + 1] = string.format("%d,%d", s.x, s.y) end
            table.sort(out)
            return string.format("%d|%s", #d.sites, table.concat(out, ";"))
        "#;
        let mut r = Value::Nil;
        assert!(
            host.run(src.as_bytes(), c"taken", &mut r),
            "the chunk failed to run: {}",
            String::from_utf8_lossy(host.error())
        );
        // the site under the town goes; the far failed one and the hit one stay (the swap keeps their set)
        assert_eq!(r, Value::Str(b"2|50,50;60,60".to_vec()), "the sites' memory: {r:?}");
    }

    #[test]
    fn the_rescue_fetches_stranded_citizens() {
        // expand.c rs_look/rs_act: an idle citizen on a land with no drop site is watched 30 s, then a free transport
        // on its sea is sent, the citizen loaded, and the ship unloaded by a drop site at home. The fake sea and ship
        // make the phases walkable in time (the ship stands at its pick water from the start).
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data");
        let read_root = root.clone();
        let config = Config {
            session: Default::default(),
            world: None,
            seed: 1,
            budget: 8_000_000,
            memory_limit: 64 << 20,
            check_memory: false,
            read: Some(Box::new(move |path: &str| {
                let rel = path.replace('\\', "/");
                let rel = rel.strip_prefix("Data/").or_else(|| rel.strip_prefix("data/")).unwrap_or(&rel).to_string();
                std::fs::read(read_root.join(rel)).ok()
            })),
            write: None,
            open: None,
            open_context: ptr::null_mut(),
        };
        let mut host = LuaHost::new(config);
        let src = r#"
            local moved, loaded, unloaded = 0, 0, 0
            local craft = {id = 20, type = "b_transport", category = "transport", cargo = 0, x = 33, y = 30, inside = nil,
                           action = "idle"}
            local cit = {id = 11, type = "citizen", category = "citizen", x = 30, y = 30, inside = nil, action = "idle"}
            ai = {
                units = function(f)
                    if f ~= nil and f.category == "building" then return {1} end
                    if f ~= nil and f.category == "transport" then return {20} end
                    if f ~= nil and f.category == "citizen" then return {11} end
                    return {}
                end,
                get = function(ids, _cols)
                    local out = {type = {}, x = {}, y = {}, inside = {}, action = {}}
                    for i, id in ipairs(ids) do
                        if id == 1 then out.type[i], out.x[i], out.y[i] = "b_settlement", 10, 10 end
                        if id == 11 then
                            out.type[i], out.x[i], out.y[i], out.inside[i], out.action[i] =
                                cit.type, cit.x, cit.y, cit.inside, cit.action
                        end
                    end
                    return out
                end,
                unit = function(id)
                    if id == 20 then return craft end
                    if id == 11 then return cit end
                    return nil
                end,
                class = function(t)
                    if t == "b_transport" then return {transport = 4} end
                    return {size = 1}
                end,
                tile = function(x, y)
                    if x >= 30 and x <= 40 and y >= 30 and y <= 40 and not (x >= 32 and x <= 36) then
                        return {explored = true, continent = 2, sea = 0}
                    end
                    if x >= 32 and x <= 36 and y >= 28 and y <= 32 then return {explored = true, continent = 0, sea = 5} end
                    if x >= 0 and x <= 20 and y >= 0 and y <= 20 then return {explored = true, continent = 1, sea = 0} end
                    return nil
                end,
                shore = function(x, y, o)
                    if x == 30 and y == 30 then return 32, 30, 5 end
                    if x == 10 and y == 10 then return 12, 10, 5 end
                    if x == 33 and y == 30 then return 32, 30, 5 end
                    return nil
                end,
                move = function() moved = moved + 1; return "ok", "none" end,
                load = function() loaded = loaded + 1; cit.inside = 20; craft.cargo = 1; return "ok", "none" end,
                unload = function() unloaded = unloaded + 1; cit.inside = nil; craft.cargo = 0; return "ok", "none" end,
            }
            local T = require("ageofai.towns")
            local view = {
                town_x = 10, town_y = 10, time = 100000,
                costs = {{type = "b_settlement", cost = {food = 0, wood = 50, stone = 0, gold = 0, iron = 0}}},
                stock = {food = 0, wood = 0, stone = 0, gold = 0, iron = 0},
            }
            local memory = {}
            T._rs_act(view, memory, 100000)   -- the look: the land starts its 30 s
            local phase0 = memory.rescue.phase
            view.time = 131000
            T._rs_act(view, memory, 131000)   -- 30 s: the ship is sent
            local phase1, ship = memory.rescue.phase, memory.rescue.ship
            view.time = 132000
            T._rs_act(view, memory, 132000)   -- there: loading
            local phase2 = memory.rescue.phase
            view.time = 152000
            T._rs_act(view, memory, 152000)   -- aboard: unloaded at home
            local phase3 = memory.rescue.phase
            view.time = 153000
            T._rs_act(view, memory, 153000)   -- nobody aboard: home
            return string.format("%d|%d,%d|%d|%d|%d|%d %d %d", phase0, phase1, ship, phase2, phase3,
                memory.rescue.phase, moved, loaded, unloaded)
        "#;
        let mut r = Value::Nil;
        assert!(
            host.run(src.as_bytes(), c"rescue", &mut r),
            "the chunk failed to run: {}",
            String::from_utf8_lossy(host.error())
        );
        assert_eq!(r, Value::Str(b"0|1,20|2|3|0|1 1 1".to_vec()), "the rescue's phases and orders: {r:?}");
    }

    #[test]
    fn aa_strong_lays_its_blocks() {
        // defence.c aa_strong's blocks over a fake map: a town short of 2 AA buildings gets a 2x2 block laid (the
        // nearest free spots 3..8 out); with 2 standing nothing is laid; a 4-block lays the four spots. airguard.lua's
        // aa_block_at/aa_strong_blocks, the layer the priority row's held cost pays for.
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data");
        let read_root = root.clone();
        let config = Config {
            session: Default::default(),
            world: None,
            seed: 1,
            budget: 8_000_000,
            memory_limit: 64 << 20,
            check_memory: false,
            read: Some(Box::new(move |path: &str| {
                let rel = path.replace('\\', "/");
                let rel = rel.strip_prefix("Data/").or_else(|| rel.strip_prefix("data/")).unwrap_or(&rel).to_string();
                std::fs::read(read_root.join(rel)).ok()
            })),
            write: None,
            open: None,
            open_context: ptr::null_mut(),
        };
        let mut host = LuaHost::new(config);
        let src = r#"
            local builds, aa = {}, {}
            ai = {
                units = function(f)
                    if f ~= nil and f.category == "building" then
                        local ids = {1}
                        for k, a in ipairs(aa) do ids[#ids + 1] = 2 + k - 1 end
                        return ids
                    end
                    if f ~= nil and f.category == "citizen" then return {10, 11} end
                    return {}
                end,
                get = function(ids, _cols)
                    local out = {type = {}, x = {}, y = {}, inside = {}}
                    for i, id in ipairs(ids) do
                        if id == 1 then out.type[i], out.x[i], out.y[i] = "b_town_center", 10, 10 end
                        if id == 10 then out.x[i], out.y[i] = 9, 9 end
                        if id == 11 then out.x[i], out.y[i] = 11, 11 end
                        if id >= 2 and aa[id - 1] ~= nil then out.type[i], out.x[i], out.y[i] = "b_aa10_gun_88", aa[id - 1].x, aa[id - 1].y end
                    end
                    return out
                end,
                unit = function(id)
                    if id == 1 then return {id = 1, type = "b_town_center", x = 10, y = 10} end
                    if id >= 2 and aa[id - 1] ~= nil then return {id = id, type = "b_aa10_gun_88", x = aa[id - 1].x, y = aa[id - 1].y} end
                    if id == 10 then return {id = 10, type = "citizen", x = 9, y = 9} end
                    if id == 11 then return {id = 11, type = "citizen", x = 11, y = 11} end
                    return nil
                end,
                class = function(t)
                    if t == "b_aa10_gun_88" then return {size = 1, building = true, family = 46, epoch = 5} end
                    return {size = 1}
                end,
                can_place = function() return true end,
                build = function(ids, t, x, y)
                    builds[#builds + 1] = string.format("%s@%d,%d n=%d", t, x, y, #ids)
                    return "ok", "none", 1, 100 + #builds
                end,
                seen = function() return {} end,
                danger = function() return 0 end,
            }
            local T = require("ageofai.airguard")
            local S = require("ageofai.settings")
            local was = S.aa_strong
            S.aa_strong = true
            local view = {
                town_x = 10, town_y = 10, time = 100000, epoch = 5,
                costs = {{type = "b_aa10_gun_88", building = true, cost = {food = 0, wood = 10, stone = 10, gold = 0, iron = 0}}},
                stock = {food = 0, wood = 1000, stone = 1000, gold = 1000, iron = 1000},
            }
            local n1 = T._aa_strong_blocks(view, {aa_urgent = 1, aa_block = 2}, 100000)
            local first = table.concat(builds, " ")
            builds = {}
            aa = {{x = 7, y = 7}, {x = 8, y = 7}}
            local n2 = T._aa_strong_blocks(view, {aa_urgent = 1, aa_block = 2}, 200000)
            local n3 = T._aa_strong_blocks(view, {aa_urgent = 1, aa_block = 4}, 300000)
            local four = table.concat(builds, " ")
            S.aa_strong = was
            return string.format("%d|%s|%d|%d|%s", n1, first, n2, n3, four)
        "#;
        let mut r = Value::Nil;
        assert!(
            host.run(src.as_bytes(), c"aa", &mut r),
            "the chunk failed to run: {}",
            String::from_utf8_lossy(host.error())
        );
        assert_eq!(
            r,
            Value::Str(b"2|b_aa10_gun_88@7,7 n=2 b_aa10_gun_88@8,7 n=2|0|4|b_aa10_gun_88@7,7 n=2 b_aa10_gun_88@8,7 n=2 b_aa10_gun_88@7,8 n=2 b_aa10_gun_88@8,8 n=2".to_vec()),
            "the AA blocks: {r:?}"
        );
    }

    #[test]
    fn the_shelf_lets_a_few_out() {
        // bunker.c LET OUT FEW's Lua wiring: the shelf passes the fortress, the wanted count and "citizen" to
        // ai.let_out (the engine's unit_let_out one at a time), and takes its count back.
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data");
        let read_root = root.clone();
        let config = Config {
            session: Default::default(),
            world: None,
            seed: 1,
            budget: 8_000_000,
            memory_limit: 64 << 20,
            check_memory: false,
            read: Some(Box::new(move |path: &str| {
                let rel = path.replace('\\', "/");
                let rel = rel.strip_prefix("Data/").or_else(|| rel.strip_prefix("data/")).unwrap_or(&rel).to_string();
                std::fs::read(read_root.join(rel)).ok()
            })),
            write: None,
            open: None,
            open_context: ptr::null_mut(),
        };
        let mut host = LuaHost::new(config);
        let src = r#"
            local calls, answer = {}, 3
            ai = {
                let_out = function(id, n, kind)
                    calls[#calls + 1] = string.format("%d %d %s", id, n, tostring(kind))
                    return answer
                end,
            }
            local T = require("ageofai.tactics")
            local got = T._let_out_few({id = 7}, 4, "citizen")
            answer = 0
            local none = T._let_out_few({id = 8}, 15, "citizen")
            return string.format("%s|%d|%s|%d", table.concat(calls, ","), got, calls[2] or "", none)
        "#;
        let mut r = Value::Nil;
        assert!(
            host.run(src.as_bytes(), c"letout", &mut r),
            "the chunk failed to run: {}",
            String::from_utf8_lossy(host.error())
        );
        assert_eq!(r, Value::Str(b"7 4 citizen,8 15 citizen|3|8 15 citizen|0".to_vec()), "the let-out calls: {r:?}");
    }

    #[test]
    fn the_site_fort_lays_its_corners_and_walls() {
        // defence.c sf_build's Lua wiring over fake ground: the newest tower at the next corner (SF_R 4 round the
        // mine), a corner with no room passed, then a wall run between the corners of the first side away from the
        // base (sf_walls), and the busy rule (towers or walls still to order, within 30 minutes).
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data");
        let read_root = root.clone();
        let config = Config {
            session: Default::default(),
            world: None,
            seed: 1,
            budget: 8_000_000,
            memory_limit: 64 << 20,
            check_memory: false,
            read: Some(Box::new(move |path: &str| {
                let rel = path.replace('\\', "/");
                let rel = rel.strip_prefix("Data/").or_else(|| rel.strip_prefix("data/")).unwrap_or(&rel).to_string();
                std::fs::read(read_root.join(rel)).ok()
            })),
            write: None,
            open: None,
            open_context: ptr::null_mut(),
        };
        let mut host = LuaHost::new(config);
        let src = r#"
            local orders, walls, no_room = {}, {}, false
            ai = {
                units = function(q)
                    if q.type ~= nil then return {} end
                    return {1, 2}
                end,
                unit = function(id) return {id = id, x = 0, y = 0} end,
                find_site = function(_, x, y)
                    if no_room then return nil end
                    return x, y
                end,
                tile = function() return {explored = true, continent = 7} end,
                can_place = function() return true end,
                wall = function(ids, t, x1, y1, x2, y2)
                    walls[#walls + 1] = string.format("%s %d,%d-%d,%d n=%d", t, x1, y1, x2, y2, #ids)
                    return "ok"
                end,
            }
            local T = require("ageofai.tactics")
            local view = {
                time = 100000,
                costs = {
                    {type = "b_guard_tower_middle", cost = {food = 0, wood = 0, stone = 10, gold = 0, iron = 0}},
                    {type = "b_wall_middle", cost = {food = 0, wood = 0, stone = 10, gold = 0, iron = 0}},
                },
                stock = {food = 0, wood = 0, stone = 200, gold = 0, iron = 0},
            }
            local order = function(o) orders[#orders + 1] = string.format("%s %d,%d", o.type, o.x, o.y) end
            local f = {x = 50, y = 50, open = 0, towers = 0, tries = 0, t = 1000, step_t = 0}
            T._site_fort_build(view, f, order)
            view.time = view.time + 20000
            T._site_fort_build(view, f, order)
            f.towers = 4
            view.time = view.time + 20000
            T._site_fort_build(view, f, order)
            local g = {x = 50, y = 50, open = 1, towers = 0, tries = 0, t = 1000, step_t = 0}
            no_room = true
            view.time = view.time + 20000
            T._site_fort_build(view, g, order)
            local busy = T._site_forts_busy({{t = 1000, towers = 4, tries = 0}}, 100000)
            local done = T._site_forts_busy({{t = 1000, towers = 4, tries = 3}}, 100000)
            local old = T._site_forts_busy({{t = 1000, towers = 0, tries = 0}}, 2000000)
            -- sf_stone: three towers still to order and all three wall sides, then a fort that is done
            local fs = T.fort_stone(view, {army = {site_forts = {{t = 1000, towers = 1, tries = 0},
                {t = 1000, towers = 4, tries = 3}}}})
            -- sf_pick's score: the sea's extra beats the largest crowd; the fort's own mine is taken
            local m = T._pick_site_fort({{cx = 10, cy = 10, citizens = 3}, {cx = 30, cy = 30, citizens = 2, sea = true},
                {cx = 40, cy = 40, citizens = 4}}, {{x = 10, y = 10}})
            return string.format("%s|%s|%d|%d|%s %s %s|%d|%d|%d", table.concat(orders, ","), table.concat(walls, ","),
                f.towers, f.tries, tostring(busy), tostring(done), tostring(old), g.towers, fs, m and m.cx or -1)
        "#;
        let mut r = Value::Nil;
        assert!(
            host.run(src.as_bytes(), c"sitefort", &mut r),
            "the chunk failed to run: {}",
            String::from_utf8_lossy(host.error())
        );
        assert_eq!(
            r,
            Value::Str(
                b"b_guard_tower_middle 46,46,b_guard_tower_middle 54,46|b_wall_middle 54,48-54,52 n=2|4|1|true false false|1|180|30"
                    .to_vec()
            ),
            "the site fort's corners, wall, busy rule and stone: {r:?}"
        );
    }

    #[test]
    fn the_fight_estimate_reads_the_damage_tables() {
        // stats.c st_shot_t/st_side_dps over fabricated classes: a shot is attack x the class table x the hit factor
        // less the target's armour (at least 1), the 1.5 class-table entries, a hit factor of 0, the minimum range at
        // contact (a mobile target inside an artillery's minimum range takes nothing) and area damage (a target
        // counts with its neighbours, at most ST_AREA_MAX).
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data");
        let read_root = root.clone();
        let config = Config {
            session: Default::default(),
            world: None,
            seed: 1,
            budget: 4_000_000,
            memory_limit: 32 << 20,
            check_memory: false,
            read: Some(Box::new(move |path: &str| {
                let rel = path.replace('\\', "/");
                let rel = rel.strip_prefix("Data/").or_else(|| rel.strip_prefix("data/")).unwrap_or(&rel).to_string();
                std::fs::read(read_root.join(rel)).ok()
            })),
            write: None,
            open: None,
            open_context: ptr::null_mut(),
        };
        let mut host = LuaHost::new(config);
        let src = r#"
            local A = {hp = 1, attack = 0, range = 0, speed = 0, reload = 0, weapon = 0, min_range = 0, area = 0,
                ammo = 0, family = 0}
            local C = {
                sword = {hp = 100, attack = 10, range = 100, speed = 0, reload = 1000, weapon = 0, ammo = 1, family = 1,
                    min_range = 0, area = 0, armor = {2, 0, 0, 0, 0, 0}},
                archer = {hp = 100, attack = 10, range = 600, speed = 0, reload = 1000, weapon = 2, ammo = 2, family = 2,
                    min_range = 0, area = 0, armor = {0, 1, 0, 0, 0, 0}},
                artillery = {hp = 100, attack = 100, range = 800, speed = 0, reload = 1000, weapon = 2, ammo = 3,
                    family = 3, min_range = 300, area = 0, armor = {0, 0, 0, 0, 0, 0}},
                infantry = {hp = 100, attack = 10, range = 200, speed = 100, reload = 1000, weapon = 0, ammo = 1,
                    family = 1, min_range = 0, area = 0, armor = {0, 0, 0, 0, 0, 0}},
                cat = {hp = 100, attack = 10, range = 600, speed = 0, reload = 1000, weapon = 3, ammo = 4, family = 4,
                    min_range = 0, area = 100, armor = {0, 0, 0, 0, 0, 0}},
                foe = {hp = 10, attack = 0, range = 100, speed = 0, reload = 1000, weapon = 0, ammo = 1, family = 1,
                    min_range = 0, area = 0, armor = {0, 0, 0, 0, 0, 0}},
            }
            local FACT = {["sword\0sword"] = 100, ["archer\0sword"] = 100, ["artillery\0infantry"] = 100,
                ["cat\0foe"] = 100}
            ai = {
                class = function(t) return C[t] end,
                damage = function(a, t) return FACT[a .. "\0" .. t] or 0 end,
                unit = function() return nil end,
            }
            local S = require("ageofai.stats")
            local function g(t, hp) return {type = t, hp = hp or 100} end
            local sword, archer, art, inf = g("sword"), g("archer"), g("artillery"), g("infantry")
            -- armour 2 against shock: 10 - 2
            local s1 = S._shot(S._side({sword}).groups[1], S._side({sword}).groups[1])
            -- the class table: an archer's pierce at a shock target, 1.5
            local s2 = S._shot(S._side({archer}).groups[1], S._side({sword}).groups[1])
            -- no hit factor: nothing
            local s3 = S._shot(S._side({sword}).groups[1], S._side({inf}).groups[1])
            -- the minimum range at contact: 3 tiles against an infantry's 2 - no contact damage, free fire yes
            local a, b = S._side({art}), S._side({inf})
            local contact = S._side_dps(a, b, true)
            local free = S._side_dps(a, b, false)
            -- area: two foes adjacent (within 1 tile) each take the shell's damage
            local cat = S._side({g("cat")})
            local crowd = S._side({{type = "foe", hp = 10, x = 50, y = 50}, {type = "foe", hp = 10, x = 51, y = 50}})
            local spread = S._side_dps(cat, crowd, false)
            local alone = S._side_dps(cat, S._side({{type = "foe", hp = 10, x = 50, y = 50}}), false)
            return string.format("%d|%d|%d|%d|%.3f|%.3f|%.3f", s1, s2, s3, contact, free, spread, alone)
        "#;
        let mut r = Value::Nil;
        assert!(
            host.run(src.as_bytes(), c"fightest", &mut r),
            "the chunk failed to run: {}",
            String::from_utf8_lossy(host.error())
        );
        // 8, 15, 0, 0 contact, 100 x 1.5 / 3 free (pierce at shock), the crowd twice the alone case
        assert_eq!(
            r,
            Value::Str(b"8|15|0|0|50.000|6.667|3.333".to_vec()),
            "the fight estimate's damage: {r:?}"
        );
    }

    #[test]
    fn the_army_scout_looks_at_the_land_near_the_enemy_it_knows() {
        // armies.c SCOUTING: with no enemy soldier seen, the fastest soldier of the force at home looks at the home
        // land's cell nearest a known enemy building that was not looked at for 3 minutes; its time up (4 minutes)
        // and nothing left to look at: home, the force's again.
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data");
        let read_root = root.clone();
        let config = Config {
            session: Default::default(),
            world: None,
            seed: 1,
            budget: 4_000_000,
            memory_limit: 32 << 20,
            check_memory: false,
            read: Some(Box::new(move |path: &str| {
                let rel = path.replace('\\', "/");
                let rel = rel.strip_prefix("Data/").or_else(|| rel.strip_prefix("data/")).unwrap_or(&rel).to_string();
                std::fs::read(read_root.join(rel)).ok()
            })),
            write: None,
            open: None,
            open_context: ptr::null_mut(),
        };
        let mut host = LuaHost::new(config);
        let src = r#"
            local now, visible, moves, taken = 1000000, false, {}, {}
            local units = {
                [1] = {id = 1, type = "a", x = 24, y = 24, hp = 100, speed = 50},
                [2] = {id = 2, type = "b", x = 24, y = 25, hp = 100, speed = 80},
            }
            local logs = {}
            print = function(...) logs[#logs + 1] = table.concat({...}, " ") end
            ai = {
                time = function() return now end,
                map = function() return {width = 48, height = 48} end,
                tile = function(x, y)
                    if x < 1 or y < 1 or x > 48 or y > 48 then return nil end
                    return {land = true, continent = 7, visible = visible}
                end,
                danger = function() return 0 end,
                -- the engine's "looked at" layer (airstrike.c ah_looked, armies.c ar_look_cell): the fake's world
                -- is looked at only where it is in sight
                looked_ago = function() return visible and 0 or 4294967295 end,
                memory = function(q)
                    if q.buildings then return {{type = "b_house", x = 40, y = 10}} end
                    return {}
                end,
                class = function(t) return {speed = t == "b" and 80 or 50, hp = 100, category = "soldier"} end,
                unit = function(id) return units[id] end,
                keys = function(t)
                    local out = {}
                    for k in pairs(t) do out[#out + 1] = k end
                    table.sort(out)
                    return out
                end,
                take = function(ids) for _, id in ipairs(ids) do taken[#taken + 1] = id end return #ids end,
                stop = function() return 1 end,
                release = function() return 1 end,
                move = function(ids, x, y) moves[#moves + 1] = string.format("%d:%d,%d", ids[1], x, y) return "ok" end,
                attack = function() return "ok" end,
            }
            local G = require("lib.groups")
            local D = require("ageofai.detach")
            local memory = {army = {}}
            local force = G.create(memory, {task = "defend", role = "force", x = 24, y = 24, radius = 8})
            G.add(memory, force, {1, 2})
            local view = {town_x = 24, town_y = 24, time = now, threat_strength = 0}
            local mem = {home_x = 24, home_y = 24, out = false}
            D.scout_tick(view, memory, mem, force)
            local id, target = mem.det.scout.id, string.format("%d,%d", mem.det.scout.tx, mem.det.scout.ty)
            local look = G.role(memory, "army_scout")
            local scout_n = look ~= nil and #look.units or 0
            -- its time is up, everything visible (nothing left to look at): home
            units[2].x, units[2].y = mem.det.scout.tx, mem.det.scout.ty
            visible = true
            view.time = now + 250000
            now = view.time
            D.scout_tick(view, memory, mem, force)
            return string.format("%s|%s|%s|%d|%d|%d|%d", tostring(id), target, table.concat(moves, ";"), scout_n,
                #force.units, mem.det.scout_home or 0, #taken)
        "#;
        let mut r = Value::Nil;
        assert!(
            host.run(src.as_bytes(), c"armyscout", &mut r),
            "the chunk failed to run: {}",
            String::from_utf8_lossy(host.error())
        );
        // the fastest (2) to the cell nearest the house at 40,10: (42,6); the force keeps 1; home again after 4 min
        // (the first two moves are lib.groups' forming of the force, the last its own)
        assert_eq!(
            r,
            Value::Str(b"2|42,6|1:24,24;2:24,25;2:42,6;1:24,24|1|2|1|4".to_vec()),
            "the army scout: {r:?}"
        );
    }

    #[test]
    fn the_soldier_is_picked_by_the_need() {
        // armies.c ar_fill_type over fake classes: of two candidates the one whose 1000 resources' worth raises the
        // fight estimate against the enemy expected (army_view's memory.av.fields) most wins; a type that cannot hurt
        // it gains nothing; no expected enemy: no pick (the strongest stands in).
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data");
        let read_root = root.clone();
        let config = Config {
            session: Default::default(),
            world: None,
            seed: 1,
            budget: 4_000_000,
            memory_limit: 32 << 20,
            check_memory: false,
            read: Some(Box::new(move |path: &str| {
                let rel = path.replace('\\', "/");
                let rel = rel.strip_prefix("Data/").or_else(|| rel.strip_prefix("data/")).unwrap_or(&rel).to_string();
                std::fs::read(read_root.join(rel)).ok()
            })),
            write: None,
            open: None,
            open_context: ptr::null_mut(),
        };
        let mut host = LuaHost::new(config);
        let src = r#"
            local C = {
                ["o"] = {hp = 100, attack = 10, range = 100, speed = 100, reload = 1000, weapon = 0, ammo = 1, family = 1,
                    min_range = 0, area = 0, armor = {0, 0, 0, 0, 0, 0}},
                ["f"] = {hp = 100, attack = 10, range = 100, speed = 100, reload = 1000, weapon = 0, ammo = 1, family = 1,
                    min_range = 0, area = 0, armor = {0, 0, 0, 0, 0, 0}},
                ["a"] = {hp = 100, attack = 20, range = 100, speed = 100, reload = 1000, weapon = 0, ammo = 1, family = 1,
                    min_range = 0, area = 0, armor = {0, 0, 0, 0, 0, 0}},
                ["b"] = {hp = 100, attack = 20, range = 100, speed = 100, reload = 1000, weapon = 0, ammo = 1, family = 1,
                    min_range = 0, area = 0, armor = {0, 0, 0, 0, 0, 0}},
            }
            local FACT = {["a\0f"] = 100, ["o\0f"] = 100, ["f\0o"] = 100, ["f\0a"] = 100, ["f\0b"] = 100}
            ai = {
                class = function(t) return C[t] end,
                damage = function(a, t) return FACT[a .. "\0" .. t] or 0 end,
                unit = function(id) return {id = id, type = "o", hp = 100, x = 40, y = 40} end,
            }
            local A = require("ageofai.army")
            local cost = function(n) return {food = 0, wood = 0, stone = 0, gold = n, iron = 0} end
            local view = {costs = {
                {type = "a", military = true, building = false, producer = "p", producers = 1, cost = cost(100)},
                {type = "b", military = true, building = false, producer = "p", producers = 1, cost = cost(100)},
            }}
            local avail = {food = 999, wood = 999, stone = 999, gold = 999, iron = 999}
            local memory = {av = {fields = {[2] = {f = 2000}}}}
            local pick = A.pick_by_need(view, avail, {1, 2}, memory, 40, 40)
            memory.av = {fields = {}}
            local none = A.pick_by_need(view, avail, {1, 2}, memory, 40, 40)
            -- nothing it cannot pay for: no pick either
            memory.av = {fields = {[2] = {f = 2000}}}
            local broke = A.pick_by_need(view, {food = 0, wood = 0, stone = 0, gold = 50, iron = 0}, {1, 2}, memory, 40, 40)
            return string.format("%s|%s|%s", pick and pick.type or "-", tostring(none), tostring(broke))
        "#;
        let mut r = Value::Nil;
        assert!(
            host.run(src.as_bytes(), c"byneed", &mut r),
            "the chunk failed to run: {}",
            String::from_utf8_lossy(host.error())
        );
        assert_eq!(r, Value::Str(b"a|nil|nil".to_vec()), "the soldier by need: {r:?}");
    }

    #[test]
    fn the_crew_follows_the_push_and_goes_home() {
        // towns.c 256's crew (tn_crew_start/follow/release): six free citizens taken along, walked 12 tiles behind the
        // force's middle on the side of home, sent home when the force does; not one when the town bit is off.
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data");
        let read_root = root.clone();
        let config = Config {
            session: Default::default(),
            world: None,
            seed: 1,
            budget: 4_000_000,
            memory_limit: 32 << 20,
            check_memory: false,
            read: Some(Box::new(move |path: &str| {
                let rel = path.replace('\\', "/");
                let rel = rel.strip_prefix("Data/").or_else(|| rel.strip_prefix("data/")).unwrap_or(&rel).to_string();
                std::fs::read(read_root.join(rel)).ok()
            })),
            write: None,
            open: None,
            open_context: ptr::null_mut(),
        };
        let mut host = LuaHost::new(config);
        let src = r#"
            local logs, moves = {}, {}
            print = function(...) logs[#logs + 1] = table.concat({...}, " ") end
            local cits = {}
            for k = 1, 10 do cits[k] = {id = 500 + k, type = "c", x = 50, y = 50, hp = 50, action = "idle"} end
            local byid = {}
            for _, u in ipairs(cits) do byid[u.id] = u end
            ai = {
                units = function(q)
                    local out = {}
                    if q.category == "citizen" then
                        for _, u in ipairs(cits) do out[#out + 1] = u.id end
                    end
                    return out
                end,
                get = function(ids, cols)
                    local out = {}
                    for _, c in ipairs(cols) do out[c] = {} end
                    for k, id in ipairs(ids) do
                        local u = byid[id]
                        if u ~= nil then
                            for _, c in ipairs(cols) do out[c][k] = u[c] end
                        end
                    end
                    return out
                end,
                unit = function(id) return byid[id] end,
                reach = function() return true end,
                move = function(id, x, y) moves[#moves + 1] = string.format("%d:%d,%d", id, x, y) return "ok" end,
            }
            require("ageofai.settings").towns = 17
            local T = require("ageofai.towns")
            local view = {town_x = 40, town_y = 50, epoch = 5, citizens = 25, threat_strength = 0, time = 100000}
            local memory = {towns = {towns = {}, crew = {}}}
            local off = T.crew_start(view, memory, 40, 50)
            -- MINE RAIDS alone takes a crew too (towns.c 512: TN_TAKE or TN_RAID)
            require("ageofai.settings").mine_raids = true
            local raid = T.crew_start(view, memory, 40, 50)
            require("ageofai.settings").mine_raids = false
            memory.towns.crew = {}
            require("ageofai.settings").towns = 273
            local n = T.crew_start(view, memory, 40, 50)
            T.crew_follow(memory, 50, 50, 40, 50, 100000)
            local behind = moves[1] or ""
            T.crew_release(memory, 40, 50)
            return string.format("%d|%d|%d|%d|%s|%d|%s", off, raid, n, #memory.towns.crew, behind, #moves,
                string.find(logs[#logs] or "", "crew", 1, true) ~= nil and "say" or "-")
        "#;
        let mut r = Value::Nil;
        assert!(
            host.run(src.as_bytes(), c"crew", &mut r),
            "the chunk failed to run: {}",
            String::from_utf8_lossy(host.error())
        );
        // bit off: none; on: 6 of the 10; 12 tiles behind the middle (50,50) on the home side -> 38,50; then 6 moves
        // home (12 in all) and the list cleared
        assert_eq!(
            r,
            Value::Str(b"0|6|6|0|501:38,50|12|say".to_vec()),
            "the crew's start, follow and release: {r:?}"
        );
    }

    #[test]
    fn the_town_fort_draws_its_square_walls_and_garrison() {
        // towns.c 128 FORT over fake ground: the square round the mine nearest the drop site (open towards the drop
        // site), a wall run once two towers stand (sf_walls), and the garrison of land soldiers held by the AI.
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data");
        let read_root = root.clone();
        let config = Config {
            session: Default::default(),
            world: None,
            seed: 1,
            budget: 8_000_000,
            memory_limit: 64 << 20,
            check_memory: false,
            read: Some(Box::new(move |path: &str| {
                let rel = path.replace('\\', "/");
                let rel = rel.strip_prefix("Data/").or_else(|| rel.strip_prefix("data/")).unwrap_or(&rel).to_string();
                std::fs::read(read_root.join(rel)).ok()
            })),
            write: None,
            open: None,
            open_context: ptr::null_mut(),
        };
        let mut host = LuaHost::new(config);
        let src = r#"
            local walls, taken, released = {}, {}, {}
            local logs = {}
            print = function(...) logs[#logs + 1] = table.concat({...}, " ") end
            local mine = {id = 101, type = "b_gold_mine", x = 20, y = 20, amount = 500}
            local soldiers = {}
            for k = 1, 20 do
                soldiers[k] = {id = k, type = "s" .. k, x = 40 + k, y = 40, hp = 100, held = "engine", action = "idle"}
            end
            local citizens = {{id = 91, type = "c", x = 21, y = 21, hp = 50, held = "engine", action = "idle"},
                {id = 92, type = "c", x = 22, y = 21, hp = 50, held = "engine", action = "idle"}}
            local byid = {[101] = mine}
            for _, u in ipairs(soldiers) do byid[u.id] = u end
            for _, u in ipairs(citizens) do byid[u.id] = u end
            ai = {
                resources = function(q) if q.kind == "gold" then return {101} end return {} end,
                unit = function(id) return byid[id] end,
                class = function(t)
                    if t == "b_gold_mine" then return {size = 2} end
                    return {hp = 100}
                end,
                tile = function() return {explored = true, continent = 7} end,
                seen = function() return {} end,
                get = function(ids, cols)
                    local out = {}
                    for _, c in ipairs(cols) do out[c] = {} end
                    for k, id in ipairs(ids) do
                        local u = byid[id]
                        if u ~= nil then
                            for _, c in ipairs(cols) do out[c][k] = u[c] end
                        end
                    end
                    return out
                end,
                units = function(q)
                    local out = {}
                    if q.category == "soldier" then
                        for _, u in ipairs(soldiers) do out[#out + 1] = u.id end
                    elseif q.category == "citizen" then
                        for _, u in ipairs(citizens) do out[#out + 1] = u.id end
                    end
                    return out
                end,
                take = function(ids) for _, id in ipairs(ids) do taken[#taken + 1] = id end return #ids end,
                release = function(ids) for _, id in ipairs(ids) do released[#released + 1] = id end return #ids end,
                move = function() return "ok" end,
                stop = function() return 1 end,
                time = function() return 100000 end,
                keys = function(t)
                    local out = {}
                    for k in pairs(t) do out[#out + 1] = k end
                    table.sort(out)
                    return out
                end,
                can_place = function() return true end,
                wall = function(ids, t, x1, y1, x2, y2)
                    walls[#walls + 1] = string.format("%s %d,%d-%d,%d n=%d", t, x1, y1, x2, y2, #ids)
                    return "ok"
                end,
            }
            local T = require("ageofai.towns")
            local view = {
                time = 100000,
                stock = {food = 0, wood = 0, stone = 800, gold = 0, iron = 0},
                costs = {{type = "b_wall_middle", cost = {food = 0, wood = 0, stone = 10, gold = 0, iron = 0}}},
            }
            local t = {x = 18, y = 31, state = 1, cit = {91, 92, 93}, gar = {}, proj = {
                {kind = 1, state = 2, x = 18, y = 31}, {kind = 2, state = 1}, {kind = 2, state = 2},
                {kind = 2, state = 1}},
                claim = false, esc = {}, esc_t = 0, t = 1000, gar_t = 0, foe_t = 0}
            local f = T.town_fort_set(t)
            -- one tower standing: no wall; two: a run
            T.town_fort_walls(view, t, 100000)
            local before = #walls
            t.proj[4].state = 2
            view.time = view.time + 20000
            T.town_fort_walls(view, t, view.time)
            local mem = {towns = {t}, guards = 0}
            local memory = {towns = mem, army = {}}
            T.town_garrison_run(mem, memory, view, t, 100000)
            T.town_fort_release(t)
            return string.format("%d,%d,%d|%d|%d|%s|%d|%d", f.x, f.y, f.open, before, #walls,
                table.concat(walls, ","), #taken, #released)
        "#;
        let mut r = Value::Nil;
        assert!(
            host.run(src.as_bytes(), c"townfort", &mut r),
            "the chunk failed to run: {}",
            String::from_utf8_lossy(host.error())
        );
        // the mine's middle (20,20 + half of its 2x2), open towards the drop site at 18,31 (side 3: +y); no wall
        // before two towers, then the first side away from the open one; the garrison holds 3 (a third of 3 citizens,
        // at least 3) of the 20 soldiers, at most a quarter of the land army
        assert_eq!(
            r,
            Value::Str(b"21,21,3|0|1|b_wall_middle 17,23-17,19 n=2|3|3".to_vec()),
            "the town fort's square, wall and garrison: {r:?}"
        );
    }

    #[test]
    fn the_fleet_counts_its_kills_and_losses() {
        // fleet.c fleet_kill/fleet_lost over died events: a kill by one of its ships counts the dead by kind (a
        // warship also goes into the sunk ring); an enemy's kill of one of its warships is a loss (the lost ring), a
        // citizen's no ship loss.
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data");
        let read_root = root.clone();
        let config = Config {
            session: Default::default(),
            world: None,
            seed: 1,
            budget: 8_000_000,
            memory_limit: 64 << 20,
            check_memory: false,
            read: Some(Box::new(move |path: &str| {
                let rel = path.replace('\\', "/");
                let rel = rel.strip_prefix("Data/").or_else(|| rel.strip_prefix("data/")).unwrap_or(&rel).to_string();
                std::fs::read(read_root.join(rel)).ok()
            })),
            write: None,
            open: None,
            open_context: ptr::null_mut(),
        };
        let mut host = LuaHost::new(config);
        let src = r#"
            ai = {
                unit = function(id)
                    if id == 10 then return {id = 10, player = 1, type = "frigate_ship"} end
                    if id == 20 then return {id = 20, player = 2, type = "frigate_ship"} end
                    return nil
                end,
                class = function(t)
                    if t == "b_barracks" then return {building = true, category = "building"} end
                    if t == "citizen" then return {building = false, category = "citizen"} end
                    return {building = false, category = "ship"}
                end,
            }
            local F = require("ageofai.fleet")
            local mem = {fl = {}}
            F._fleet_died(mem, {
                {kind = "died", type = "frigate_ship", killer = 10, unit = 101},
                {kind = "died", type = "fishing_boat", killer = 10, unit = 102},
                {kind = "died", type = "b_barracks", killer = 10, unit = 103},
                {kind = "died", type = "frigate_ship", killer = 20, unit = 104},
                {kind = "died", type = "citizen", killer = 20, unit = 105},
            }, 100000, 1)
            local k = mem.fl.kills
            local s = mem.fl.sunkm and mem.fl.sunkm[1] or {}
            local l = mem.fl.lostm and mem.fl.lostm[1] or {}
            return string.format("%d %d %d %d %d %d|%d|%d|%d", k[1], k[2], k[3], k[4], k[5], k[6], mem.fl.lost or 0,
                s.n or 0, l.n or 0)
        "#;
        let mut r = Value::Nil;
        assert!(
            host.run(src.as_bytes(), c"fleet", &mut r),
            "the chunk failed to run: {}",
            String::from_utf8_lossy(host.error())
        );
        assert_eq!(r, Value::Str(b"1 1 0 0 1 0|1|1|1".to_vec()), "the fleet's counts: {r:?}");
    }

    #[test]
    fn the_reserve_picks_the_territory_short_of_its_stash() {
        // stations.c THE RESERVE BY TERRITORY: the territory whose Fortresses fall shortest of its share (want + 2 a
        // foe, each Fortress 40) gets the next one; an unsafe territory, a sea, a share under 3 and a refused one are
        // out.
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data");
        let read_root = root.clone();
        let config = Config {
            session: Default::default(),
            world: None,
            seed: 1,
            budget: 8_000_000,
            memory_limit: 64 << 20,
            check_memory: false,
            read: Some(Box::new(move |path: &str| {
                let rel = path.replace('\\', "/");
                let rel = rel.strip_prefix("Data/").or_else(|| rel.strip_prefix("data/")).unwrap_or(&rel).to_string();
                std::fs::read(read_root.join(rel)).ok()
            })),
            write: None,
            open: None,
            open_context: ptr::null_mut(),
        };
        let mut host = LuaHost::new(config);
        let src = r#"
            ai = {}
            local T = require("ageofai.tactics")
            local info = {
                {land = true, state = 0, want = 8, foe = 0},
                {land = true, state = 0, want = 4, foe = 0},
                {land = true, state = 2, want = 9, foe = 0},
                {land = false, state = 0, want = 9, foe = 0},
                {land = true, state = 0, want = 2, foe = 0},
            }
            local caps = {[1] = 40, [2] = 0}
            local i1, d1 = T._pick_territory(5, function(i) return info[i] end, caps, function() return false end)
            caps[2] = 40
            local i2 = T._pick_territory(5, function(i) return info[i] end, caps, function() return false end)
            caps[2] = 0
            local i3 = T._pick_territory(5, function(i) return info[i] end, caps, function(i) return i == 2 end)
            return string.format("%d,%d|%s|%s", i1, d1, tostring(i2), tostring(i3))
        "#;
        let mut r = Value::Nil;
        assert!(
            host.run(src.as_bytes(), c"territory", &mut r),
            "the chunk failed to run: {}",
            String::from_utf8_lossy(host.error())
        );
        assert_eq!(r, Value::Str(b"2,4|nil|nil".to_vec()), "the territory picker: {r:?}");
    }

    #[test]
    fn the_reserve_capacity_follows_the_territories_shares() {
        // stations.c sn_res_view: the reserve's whole by the territories' shares (want + 2 a foe), a share under 20
        // going to a neighbour on its land with the most; a sea or unsafe territory has none. The Fortresses' holds
        // stay with their territory.
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data");
        let read_root = root.clone();
        let config = Config {
            session: Default::default(),
            world: None,
            seed: 1,
            budget: 8_000_000,
            memory_limit: 64 << 20,
            check_memory: false,
            read: Some(Box::new(move |path: &str| {
                let rel = path.replace('\\', "/");
                let rel = rel.strip_prefix("Data/").or_else(|| rel.strip_prefix("data/")).unwrap_or(&rel).to_string();
                std::fs::read(read_root.join(rel)).ok()
            })),
            write: None,
            open: None,
            open_context: ptr::null_mut(),
        };
        let mut host = LuaHost::new(config);
        let src = r#"
            ai = {}
            local T = require("ageofai.tactics")
            local info = {
                {land = true, state = 0, want = 8, foe = 0},
                {land = true, state = 0, want = 4, foe = 0},
                {land = true, state = 0, want = 30, foe = 0},
                {land = false, state = 0, want = 40, foe = 0},
                {land = true, state = 2, want = 40, foe = 0},
            }
            local neigh = function(i)
                if i == 2 then return {{o = 3, land = true}} end
                if i == 1 then return {{o = 3, land = true}} end
                return {{o = 3, land = true}}
            end
            local cap, held, walk = T._reserve_capacity(5, function(i) return info[i] end, neigh,
                {{ter = 1, held = 40, walk = 2}}, 200)
            local zero = T._reserve_capacity(2, function() return {land = true, state = 0, want = 0, foe = 0} end,
                function() return {} end, {}, 50)
            return string.format("%d %d %d %d %d|%d %d|%d %d", cap[1], cap[2], cap[3], cap[4], cap[5], held[1], walk[1],
                zero[1], zero[2])
        "#;
        let mut r = Value::Nil;
        assert!(
            host.run(src.as_bytes(), c"capacity", &mut r),
            "the chunk failed to run: {}",
            String::from_utf8_lossy(host.error())
        );
        assert_eq!(r, Value::Str(b"38 0 162 0 0|40 2|0 0".to_vec()), "the capacity split: {r:?}");
    }

    #[test]
    fn aa_strong_trains_its_land_units() {
        // defence.c aa_strong's AA UNITS: the newest land AA type (family 32, an epoch tie broken by the last), up to 5
        // a look while the threat wants more, through the train verb.
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data");
        let read_root = root.clone();
        let config = Config {
            session: Default::default(),
            world: None,
            seed: 1,
            budget: 8_000_000,
            memory_limit: 64 << 20,
            check_memory: false,
            read: Some(Box::new(move |path: &str| {
                let rel = path.replace('\\', "/");
                let rel = rel.strip_prefix("Data/").or_else(|| rel.strip_prefix("data/")).unwrap_or(&rel).to_string();
                std::fs::read(read_root.join(rel)).ok()
            })),
            write: None,
            open: None,
            open_context: ptr::null_mut(),
        };
        let mut host = LuaHost::new(config);
        let src = r#"
            local orders, have = {}, 1
            ai = {
                units = function(f)
                    if f ~= nil and f.type == "aa13_tank_skywatcher" then
                        local ids = {}
                        for k = 1, have do ids[k] = 100 + k end
                        return ids
                    end
                    return {}
                end,
                class = function(t)
                    if t == "aa13_tank_skywatcher" then return {family = 32, epoch = 13, building = false, cost = {food = 0, wood = 10, stone = 0, gold = 20, iron = 0}} end
                    if t == "aa10_stinger_soldier" then return {family = 32, epoch = 10, building = false, cost = {food = 0, wood = 10, stone = 0, gold = 10, iron = 0}} end
                    if t == "b_aa10_gun_88mm" then return {family = 46, epoch = 10, building = true, cost = {food = 0, wood = 30, stone = 30, gold = 0, iron = 0}} end
                    return {family = 0, building = false}
                end,
            }
            local T = require("ageofai.airguard")
            local S = require("ageofai.settings")
            local was = S.aa_strong
            S.aa_strong = true
            local view = {
                town_x = 10, town_y = 10, time = 100000, epoch = 10, population_cap = 200,
                costs = {
                    {type = "aa10_stinger_soldier", building = false, cost = {food = 0, wood = 10, stone = 0, gold = 10, iron = 0}},
                    {type = "aa13_tank_skywatcher", building = false, cost = {food = 0, wood = 10, stone = 0, gold = 20, iron = 0}},
                    {type = "b_aa10_gun_88mm", building = true, cost = {food = 0, wood = 30, stone = 30, gold = 0, iron = 0}},
                },
                stock = {food = 0, wood = 1000, stone = 1000, gold = 1000, iron = 1000},
            }
            local best = T._aa_unit_newest(view)
            local s = {aa_urgent = 1}
            T._aa_units_tick(view, s, orders, 3, 100000)
            local first = orders[1] ~= nil and string.format("%s n=%d", orders[1].type, orders[1].n) or "none"
            have = 5
            orders = {}
            T._aa_units_tick(view, s, orders, 3, 120000)
            S.aa_strong = was
            return string.format("%s|%s|%d", best ~= nil and best.type or "none", first, #orders)
        "#;
        let mut r = Value::Nil;
        assert!(
            host.run(src.as_bytes(), c"aaunits", &mut r),
            "the chunk failed to run: {}",
            String::from_utf8_lossy(host.error())
        );
        assert_eq!(r, Value::Str(b"aa13_tank_skywatcher|aa13_tank_skywatcher n=4|0".to_vec()), "the AA units: {r:?}");
    }

    #[test]
    fn the_production_goes_to_the_town_near_the_enemy() {
        // towns.c 4 FORWARD: the standing town nearest a known enemy building, when it is 15+ tiles nearer than the
        // base; a town with 5 production buildings is out.
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data");
        let read_root = root.clone();
        let config = Config {
            session: Default::default(),
            world: None,
            seed: 1,
            budget: 8_000_000,
            memory_limit: 64 << 20,
            check_memory: false,
            read: Some(Box::new(move |path: &str| {
                let rel = path.replace('\\', "/");
                let rel = rel.strip_prefix("Data/").or_else(|| rel.strip_prefix("data/")).unwrap_or(&rel).to_string();
                std::fs::read(read_root.join(rel)).ok()
            })),
            write: None,
            open: None,
            open_context: ptr::null_mut(),
        };
        let mut host = LuaHost::new(config);
        let src = r#"
            ai = {}
            local T = require("ageofai.towns")
            local function town(x, y, prods)
                local p = {}
                for k = 1, prods do p[k] = {kind = 3, state = 0} end
                return {x = x, y = y, state = 2, forward = false, proj = p}
            end
            local t1, d1, b1 = T._prod_town({town(100, 100, 0)}, 10, 10, {{110, 100}})
            local t2 = T._prod_town({town(100, 100, 5)}, 10, 10, {{110, 100}})
            local t3 = T._prod_town({town(12, 12, 0)}, 10, 10, {{12, 17}})
            return string.format("%d,%d,%d|%s|%s", t1.x, d1, b1, tostring(t2), tostring(t3))
        "#;
        let mut r = Value::Nil;
        assert!(
            host.run(src.as_bytes(), c"prod", &mut r),
            "the chunk failed to run: {}",
            String::from_utf8_lossy(host.error())
        );
        assert_eq!(r, Value::Str(b"100,10,134|nil|nil".to_vec()), "the production town: {r:?}");
    }

    #[test]
    fn the_scout_looks_at_the_unseen_land_by_its_towns() {
        // towns.c's SCOUT: the unseen home-continent cell nearest the towns, no nearer to the enemy than the front (the
        // base and its towns' nearest enemy building) and outside a known defence; none beyond the line.
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data");
        let read_root = root.clone();
        let config = Config {
            session: Default::default(),
            world: None,
            seed: 1,
            budget: 8_000_000,
            memory_limit: 64 << 20,
            check_memory: false,
            read: Some(Box::new(move |path: &str| {
                let rel = path.replace('\\', "/");
                let rel = rel.strip_prefix("Data/").or_else(|| rel.strip_prefix("data/")).unwrap_or(&rel).to_string();
                std::fs::read(read_root.join(rel)).ok()
            })),
            write: None,
            open: None,
            open_context: ptr::null_mut(),
        };
        let mut host = LuaHost::new(config);
        let src = r#"
            ai = {}
            local T = require("ageofai.towns")
            local map = {width = 32, height = 32}
            local base = {10, 10}
            local own = {{10, 10}}
            local foe = {{28, 28}}
            local function only(x0, y0)
                return function(x, y) return x == x0 and y == y0 end
            end
            local x1, y1, d1 = T._scout_target(map, base, own, foe, only(4, 4), function() return false end)
            local x2 = T._scout_target(map, base, own, foe, only(20, 20), function() return false end)
            local x3, y3, d3 = T._scout_target(map, base, own, {}, only(28, 28), function() return false end)
            local x4 = T._scout_target(map, base, own, foe, only(4, 4), function() return true end)
            return string.format("%d,%d,%d|%s|%d,%d,%d|%s", x1, y1, d1, tostring(x2), x3, y3, d3, tostring(x4))
        "#;
        let mut r = Value::Nil;
        assert!(
            host.run(src.as_bytes(), c"scout", &mut r),
            "the chunk failed to run: {}",
            String::from_utf8_lossy(host.error())
        );
        assert_eq!(r, Value::Str(b"4,4,8|nil|28,28,25|nil".to_vec()), "the scout target: {r:?}");
    }

    #[test]
    fn towns_grow_the_one_with_the_fewest_buildings() {
        // towns.c GROW: the standing town with the fewest built and nothing going up; towers to 6, then Hospital,
        // Temple, University, then production to 3.
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data");
        let read_root = root.clone();
        let config = Config {
            session: Default::default(),
            world: None,
            seed: 1,
            budget: 8_000_000,
            memory_limit: 64 << 20,
            check_memory: false,
            read: Some(Box::new(move |path: &str| {
                let rel = path.replace('\\', "/");
                let rel = rel.strip_prefix("Data/").or_else(|| rel.strip_prefix("data/")).unwrap_or(&rel).to_string();
                std::fs::read(read_root.join(rel)).ok()
            })),
            write: None,
            open: None,
            open_context: ptr::null_mut(),
        };
        let mut host = LuaHost::new(config);
        let src = r#"
            ai = {}
            local T = require("ageofai.towns")
            local function proj(kind, state, want) return {kind = kind, state = state, want = want} end
            local t1 = {x = 11, y = 1, state = 2, forward = false, proj = {proj(2, 2), proj(2, 1)}}
            local t2 = {x = 22, y = 2, state = 2, forward = false, proj = {proj(2, 2)}}
            local t3 = {x = 33, y = 3, state = 2, forward = false, proj = {}}
            local t4 = {x = 44, y = 4, state = 2, forward = true, proj = {}}
            local t5 = {x = 55, y = 5, state = 1, proj = {}}
            local bt, bn = T._grow_town({t1, t2, t3, t4, t5})
            local view = {costs = {
                {type = "b_hospital", building = true, cost = {}},
                {type = "b_temple", building = true, cost = {}},
                {type = "b_university", building = true, cost = {}},
            }}
            local mem = {army = {last_producer = "b_barracks"}}
            local k0, w0 = T._grow_project({proj = {}}, view, mem)
            local six = {}
            for k = 1, 6 do six[k] = proj(2, 2) end
            local k1, w1 = T._grow_project({proj = six}, view, mem)
            local full = {}
            for k = 1, 6 do full[#full + 1] = proj(2, 2) end
            full[#full + 1] = proj(3, 2, "b_hospital")
            full[#full + 1] = proj(3, 2, "b_temple")
            full[#full + 1] = proj(3, 2, "b_university")
            for k = 1, 3 do full[#full + 1] = proj(3, 2, "b_barracks") end
            local k2 = T._grow_project({proj = full}, view, mem)
            return string.format("%d,%d|%d,%s|%d,%s|%s", bt.x, bn, k0, tostring(w0), k1, tostring(w1), tostring(k2))
        "#;
        let mut r = Value::Nil;
        assert!(
            host.run(src.as_bytes(), c"grow", &mut r),
            "the chunk failed to run: {}",
            String::from_utf8_lossy(host.error())
        );
        assert_eq!(r, Value::Str(b"33,0|2,nil|3,b_hospital|nil".to_vec()), "the growth choice: {r:?}");
    }

    #[test]
    fn the_stations_spare_soldiers_fill_a_short_land() {
        // stations.c sn_ferry_pick: a pool's soldiers on a land beyond their territories' shares, not a push's, the
        // nearest to the pick-up first; a territory under its share gives none.
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data");
        let read_root = root.clone();
        let config = Config {
            session: Default::default(),
            world: None,
            seed: 1,
            budget: 8_000_000,
            memory_limit: 64 << 20,
            check_memory: false,
            read: Some(Box::new(move |path: &str| {
                let rel = path.replace('\\', "/");
                let rel = rel.strip_prefix("Data/").or_else(|| rel.strip_prefix("data/")).unwrap_or(&rel).to_string();
                std::fs::read(read_root.join(rel)).ok()
            })),
            write: None,
            open: None,
            open_context: ptr::null_mut(),
        };
        let mut host = LuaHost::new(config);
        let src = r#"
            ai = {
                unit = function(id)
                    if id == 10 then return {id = 10, x = 10, y = 10, inside = nil} end
                    if id == 12 then return {id = 12, x = 20, y = 20, inside = nil} end
                    if id == 11 then return {id = 11, x = 50, y = 50, inside = nil} end
                    return nil
                end,
            }
            local S = require("ageofai.stations")
            local units = {
                {id = 10, pool = 1, scout = 0, hp = 100, ter = 1},
                {id = 11, pool = 1, scout = 0, hp = 100, ter = 2},
                {id = 12, pool = 1, scout = 0, hp = 100, ter = 1},
                {id = 13, pool = 2, scout = 0, hp = 100, ter = 1},
                {id = 14, pool = 1, scout = 1, hp = 100, ter = 1},
            }
            local tc = {[1] = 1, [2] = 2}
            local area = {[1] = 7, [2] = 7}
            local got = S._spare_pick(units, tc, 2, function(r) return area[r] end, 7, 10, 10, 2,
                function(id) return ai.unit(id) end, function() return false end)
            local none = S._spare_pick(units, tc, 2, function(r) return area[r] end, 7, 10, 10, 2,
                function(id) return ai.unit(id) end, function(ter) return ter == 1 end)
            return string.format("%d,%d|%s", got[1], got[2], #none == 0 and "none" or "some")
        "#;
        let mut r = Value::Nil;
        assert!(
            host.run(src.as_bytes(), c"spare", &mut r),
            "the chunk failed to run: {}",
            String::from_utf8_lossy(host.error())
        );
        assert_eq!(r, Value::Str(b"10,12|none".to_vec()), "the spare soldiers: {r:?}");
    }

    #[test]
    fn the_taken_mine_founds_its_claim() {
        // towns.c TAKE MINES: the gatherable mines it has seen near the site, and the claim's plan - no houses, four
        // towers round the mine, the claim flag.
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data");
        let read_root = root.clone();
        let config = Config {
            session: Default::default(),
            world: None,
            seed: 1,
            budget: 8_000_000,
            memory_limit: 64 << 20,
            check_memory: false,
            read: Some(Box::new(move |path: &str| {
                let rel = path.replace('\\', "/");
                let rel = rel.strip_prefix("Data/").or_else(|| rel.strip_prefix("data/")).unwrap_or(&rel).to_string();
                std::fs::read(read_root.join(rel)).ok()
            })),
            write: None,
            open: None,
            open_context: ptr::null_mut(),
        };
        let mut host = LuaHost::new(config);
        let src = r#"
            ai = {
                resources = function(f)
                    if f ~= nil and f.kind == "stone" then return {1} end
                    if f ~= nil and f.kind == "gold" then return {2} end
                    return {}
                end,
                unit = function(id)
                    if id == 1 then return {id = 1, amount = 100} end
                    if id == 2 then return {id = 2, amount = 0} end
                    return nil
                end,
            }
            local T = require("ageofai.towns")
            local n = T._mine_near(50, 50, 12)
            local t = {proj = {{kind = 1}, {kind = 4}, {kind = 2}}}
            T._claim_plan(t)
            local towers = 0
            for _, p in ipairs(t.proj) do towers = towers + (p.kind == 2 and 1 or 0) end
            return string.format("%d|%d,%d,%s", n, #t.proj, towers, tostring(t.claim))
        "#;
        let mut r = Value::Nil;
        assert!(
            host.run(src.as_bytes(), c"claim", &mut r),
            "the chunk failed to run: {}",
            String::from_utf8_lossy(host.error())
        );
        assert_eq!(r, Value::Str(b"1|5,4,true".to_vec()), "the mine claim: {r:?}");
    }

    #[test]
    fn aa_strong_lays_its_maker() {
        // defence.c aa_strong's maker: when the land AA units have no producer of their own, the building that makes
        // them is laid near the base with two builders (the port's own producer search stands in for the tech tree's).
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data");
        let read_root = root.clone();
        let config = Config {
            session: Default::default(),
            world: None,
            seed: 1,
            budget: 8_000_000,
            memory_limit: 64 << 20,
            check_memory: false,
            read: Some(Box::new(move |path: &str| {
                let rel = path.replace('\\', "/");
                let rel = rel.strip_prefix("Data/").or_else(|| rel.strip_prefix("data/")).unwrap_or(&rel).to_string();
                std::fs::read(read_root.join(rel)).ok()
            })),
            write: None,
            open: None,
            open_context: ptr::null_mut(),
        };
        let mut host = LuaHost::new(config);
        let src = r#"
            local builds, logs = {}, {}
            print = function(...) local parts = {}; for i = 1, select('#', ...) do parts[i] = tostring(select(i, ...)) end
                logs[#logs + 1] = table.concat(parts, " ") end
            ai = {
                units = function(f)
                    if f ~= nil and f.category == "citizen" then return {10, 11} end
                    return {}
                end,
                get = function(ids, _cols)
                    local out = {x = {}, y = {}, inside = {}}
                    for k, id in ipairs(ids) do
                        if id == 10 then out.x[k], out.y[k] = 9, 9 end
                        if id == 11 then out.x[k], out.y[k] = 11, 11 end
                    end
                    return out
                end,
                class = function(t)
                    if t == "aa10_stinger_soldier" then return {family = 32, epoch = 10, building = false, cost = {food = 0, wood = 10, stone = 0, gold = 10, iron = 0}} end
                    if t == "b_tank_factory" then return {family = 46, epoch = 10, building = true, cost = {food = 0, wood = 20, stone = 40, gold = 0, iron = 0}} end
                    if t == "b_aa10_gun_88mm" then return {family = 46, epoch = 10, building = true, cost = {food = 0, wood = 30, stone = 30, gold = 0, iron = 0}} end
                    return {family = 0, building = false}
                end,
                find_site = function() return 5, 5 end,
                build = function(ids, t, x, y)
                    builds[#builds + 1] = string.format("%s@%d,%d n=%d", t, x, y, #ids)
                    return "ok", "none", 1, 700 + #builds
                end,
            }
            local T = require("ageofai.airguard")
            local S = require("ageofai.settings")
            local was = S.aa_strong
            S.aa_strong = true
            local view = {
                town_x = 10, town_y = 10, time = 100000, epoch = 10, population_cap = 200,
                costs = {
                    {type = "aa10_stinger_soldier", building = false, cost = {food = 0, wood = 10, stone = 0, gold = 10, iron = 0}},
                    {type = "b_aa10_gun_88mm", building = true, cost = {food = 0, wood = 30, stone = 30, gold = 0, iron = 0}},
                    {type = "b_tank_factory", building = true, cost = {food = 0, wood = 20, stone = 40, gold = 0, iron = 0}},
                },
                stock = {food = 0, wood = 1000, stone = 1000, gold = 1000, iron = 1000},
            }
            local prod = T._aa_producer(view)
            T._aa_maker_tick(view, {aa_urgent = 1}, 100000)
            S.aa_strong = was
            return string.format("%s|%s", prod, table.concat(builds, " "))
        "#;
        let mut r = Value::Nil;
        assert!(
            host.run(src.as_bytes(), c"aamaker", &mut r),
            "the chunk failed to run: {}",
            String::from_utf8_lossy(host.error())
        );
        assert_eq!(r, Value::Str(b"b_tank_factory|b_tank_factory@5,5 n=2".to_vec()), "the maker: {r:?}");
    }

    #[test]
    fn aa_threat_weights_aircraft_and_the_floor() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data");
        let read_root = root.clone();
        let config = Config {
            session: Default::default(),
            world: None,
            seed: 1,
            budget: 8_000_000,
            memory_limit: 64 << 20,
            check_memory: false,
            read: Some(Box::new(move |path: &str| {
                let rel = path.replace('\\', "/");
                let rel = rel.strip_prefix("Data/").or_else(|| rel.strip_prefix("data/")).unwrap_or(&rel).to_string();
                std::fs::read(read_root.join(rel)).ok()
            })),
            write: None,
            open: None,
            open_context: ptr::null_mut(),
        };
        let mut host = LuaHost::new(config);
        let src = r#"
            ai = {
                memory = function(f)
                    if f ~= nil and f.buildings and f.type == "b_airport" then return {{type = "b_airport"}} end
                    return {}
                end,
            }
            local T = require("ageofai.airguard")
            local view = {epoch = 9, time = 100000}
            local s = {}
            local logs = {}
            print = function(...) local parts = {}; for i = 1, select('#', ...) do parts[i] = tostring(select(i, ...)) end
                logs[#logs + 1] = table.concat(parts, " ") end
            local t1 = T._aa_threat(view, s, 100000, 0, 0, 0)
                        local logs = {}
            print = function(...) local parts = {}; for i = 1, select('#', ...) do parts[i] = tostring(select(i, ...)) end
                logs[#logs + 1] = table.concat(parts, " ") end
            local t1 = T._aa_threat(view, s, 100000, 0, 0, 0)
                        local logs = {}
            print = function(...) local parts = {}; for i = 1, select('#', ...) do parts[i] = tostring(select(i, ...)) end
                logs[#logs + 1] = table.concat(parts, " ") end
            local t1 = T._aa_threat(view, s, 100000, 0, 0, 0)
                        local t1 = T._aa_threat(view, s, 100000, 0, 0, 0)
            ai = { memory = function() return {} end }
            local t2 = T._aa_threat(view, s, 100000, 3, 3, 3)
            local t3 = T._aa_threat(view, s, 100000, 0, 0, 0)
            return string.format("%s|%s|%s", tostring(t1), tostring(t2), tostring(t3))
        "#;
        let mut r = Value::Nil;
        assert!(
            host.run(src.as_bytes(), c"threat", &mut r),
            "the chunk failed to run: {}",
            String::from_utf8_lossy(host.error())
        );
        assert_eq!(r, Value::Str(b"3.0|3|1.5".to_vec()), "the threat: {r:?}");
    }

    #[test]
    fn the_army_view_sums_and_links() {
        // army_view.c's pure parts: the summary of members, its damage a second at a target, and the linking of
        // known enemies into armies (the game records are the caller's; these are plain tables).
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data");
        let read_root = root.clone();
        let config = Config {
            session: Default::default(),
            world: None,
            seed: 1,
            budget: 4_000_000,
            memory_limit: 32 << 20,
            check_memory: false,
            read: Some(Box::new(move |path: &str| {
                let rel = path.replace('\\', "/");
                let rel = rel.strip_prefix("Data/").or_else(|| rel.strip_prefix("data/")).unwrap_or(&rel).to_string();
                std::fs::read(read_root.join(rel)).ok()
            })),
            write: None,
            open: None,
            open_context: ptr::null_mut(),
        };
        let mut host = LuaHost::new(config);
        let src = r#"
            local AV = require("ageofai.army_view")
            local members = {
                {type = 1, hp = 100, hp_max = 100, atk = 10, range = 5, speed = 1.0, reload = 1.0, x = 10, y = 10},
                {type = 1, hp = 50, hp_max = 100, atk = 10, range = 5, speed = 1.0, reload = 1.0, x = 12, y = 10},
                {type = 2, hp = 200, hp_max = 200, atk = 20, range = 1, speed = 0.5, reload = 2.0, x = 20, y = 20,
                 siege = true, ram = true},
                {type = 3, hp = 40, hp_max = 40, atk = 5, range = 0, speed = 1.5, reload = 0.5, x = 0, y = 0,
                 aboard = true},
            }
            local s = AV.summary(members)
            local dmg = AV.damage(s, 9, function() return 50 end)
            local armies = AV.armies({
                {player = 2, field = 1, area = 1, x = 10, y = 10},
                {player = 2, field = 1, area = 1, x = 15, y = 10},
                {player = 2, field = 1, area = 1, x = 40, y = 10},
                {player = 2, field = 1, area = 2, x = 12, y = 10},
                {player = 3, field = 1, area = 1, x = 10, y = 10},
            })
            return string.format("%d %d %d %d %d %d %d %d %.1f %.1f %.1f %d %d %.2f %.3f %d",
                s.n, s.aboard, s.siege, s.rams, s.ranged, s.cnt[1], s.hp, s.hp_full, s.reach, s.slowest, s.speed,
                s.mid_x, s.mid_y, s.spread, dmg, #armies)
        "#;
        let mut r = Value::Nil;
        assert!(
            host.run(src.as_bytes(), c"army_view", &mut r),
            "the chunk failed to run: {}",
            String::from_utf8_lossy(host.error())
        );
        assert_eq!(
            r,
            Value::Str(b"4 1 1 1 2 2 390 440 5.0 0.5 1.0 14 13 6.39 6.833 4".to_vec()),
            "the army view: {r:?}"
        );
    }

    #[test]
    fn the_convoy_reads_a_loss() {
        // convoy.c's LIFEBOAT window on plain hp/time rings: a real loss gives its rate and the time to sinking; a
        // stray shot (below CY_HIT of the hit points) and a flat hold give nothing.
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data");
        let read_root = root.clone();
        let config = Config {
            session: Default::default(),
            world: None,
            seed: 1,
            budget: 4_000_000,
            memory_limit: 32 << 20,
            check_memory: false,
            read: Some(Box::new(move |path: &str| {
                let rel = path.replace('\\', "/");
                let rel = rel.strip_prefix("Data/").or_else(|| rel.strip_prefix("data/")).unwrap_or(&rel).to_string();
                std::fs::read(read_root.join(rel)).ok()
            })),
            write: None,
            open: None,
            open_context: ptr::null_mut(),
        };
        let mut host = LuaHost::new(config);
        let src = r#"
            local CV = require("ageofai.convoy")
            -- top 1200 at 0 s, a look 1 s ago at 800, now 600 of 6000: 600 lost at 150 a second, 4 s to sinking
            local rate, die = CV.loss({1200, 800}, {0, 1000}, 2, 600, 6000, 4000)
            -- the same 600 lost from 20000 hit points is a stray shot (under 8 percent)
            local stray = CV.loss({1200, 800}, {0, 1000}, 2, 600, 20000, 4000)
            -- no loss now
            local flat = CV.loss({600}, {3000}, 1, 600, 6000, 4000)
            return string.format("%.0f %.1f %s %s %s %s", rate or 0, die or 0, tostring(stray), tostring(flat),
                tostring(CV.makes(10, 1, 5)), tostring(CV.makes(4, 1, 5)))
        "#;
        let mut r = Value::Nil;
        assert!(
            host.run(src.as_bytes(), c"convoy", &mut r),
            "the chunk failed to run: {}",
            String::from_utf8_lossy(host.error())
        );
        assert_eq!(r, Value::Str(b"150 4.0 nil nil true false".to_vec()), "the lifeboat's loss: {r:?}");
    }

    #[test]
    fn the_convoy_turns_a_sinking_transport() {
        // convoy.c's LIFEBOAT over a fake ai interface: a loaded transport losing hit points turns for the shore's
        // beach and unloads there; its manager sees M.lifeboat; once empty the ship is the managers' again.
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data");
        let read_root = root.clone();
        let config = Config {
            session: Default::default(),
            world: None,
            seed: 1,
            budget: 4_000_000,
            memory_limit: 32 << 20,
            check_memory: false,
            read: Some(Box::new(move |path: &str| {
                let rel = path.replace('\\', "/");
                let rel = rel.strip_prefix("Data/").or_else(|| rel.strip_prefix("data/")).unwrap_or(&rel).to_string();
                std::fs::read(read_root.join(rel)).ok()
            })),
            write: None,
            open: None,
            open_context: ptr::null_mut(),
        };
        let mut host = LuaHost::new(config);
        let src = r#"
            local CV = require("ageofai.convoy")
            local hp, cargo, calls = 1200, 5, {}
            local A = {
                units = function() return {7} end,
                unit = function(id)
                    return {id = id, type = "transport", x = 10, y = 10, hp = hp, hp_max = 6000, cargo = cargo,
                            speed = 100, action = "move", tx = 90, ty = 90}
                end,
                class = function(t) return {type = t, domain = "sea", is_transport = true} end,
                tile = function() return {sea = 2} end,
                shore = function() return 5, 12 end,
                unload = function(id, x, y) calls[#calls + 1] = string.format("%d:%d:%d", id, x, y) end,
            }
            local mem, view = {}, {time = 1000, player = 2}
            CV.step(view, mem, A)
            hp = 1100; view.time = 2000; CV.step(view, mem, A)
            hp = 1000; view.time = 3000; CV.step(view, mem, A)
            hp = 900; view.time = 4000; CV.step(view, mem, A)
            hp = 800; view.time = 5000; CV.step(view, mem, A)
            hp = 700; view.time = 6000; CV.step(view, mem, A)
            local turned = CV.lifeboat(7)
            cargo = 0; view.time = 7000; CV.step(view, mem, A)
            return string.format("%s %s %s %d %d", tostring(turned), tostring(calls[1]), tostring(CV.lifeboat(7)),
                mem.convoy.saved, mem.convoy.lifeboats)
        "#;
        let mut r = Value::Nil;
        assert!(
            host.run(src.as_bytes(), c"convoy_step", &mut r),
            "the chunk failed to run: {}",
            String::from_utf8_lossy(host.error())
        );
        assert_eq!(r, Value::Str(b"true 7:5:12 false 5 1".to_vec()), "the lifeboat: {r:?}");
    }

    #[test]
    fn the_ferry_queues_a_prophets_crossing() {
        // holy.c's PROPHETS ACROSS: the prophet asks, the ask is refreshed on the same slot, and the trip's passenger
        // list says the ferry has it (no game state: the ferry's ask queue and the trips are memory).
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data");
        let read_root = root.clone();
        let config = Config {
            session: Default::default(),
            world: None,
            seed: 1,
            budget: 4_000_000,
            memory_limit: 32 << 20,
            check_memory: false,
            read: Some(Box::new(move |path: &str| {
                let rel = path.replace('\\', "/");
                let rel = rel.strip_prefix("Data/").or_else(|| rel.strip_prefix("data/")).unwrap_or(&rel).to_string();
                std::fs::read(read_root.join(rel)).ok()
            })),
            write: None,
            open: None,
            open_context: ptr::null_mut(),
        };
        let mut host = LuaHost::new(config);
        let src = r#"
            local FY = require("ageofai.ferry")
            local mem, view = {}, {time = 1000, player = 2}
            local ok = FY.holy_ask(view, mem, 7, 1, 2, 30, 40)
            local a = mem.ferry.holy[1]
            local carried = FY.carries(mem, 7)
            mem.ferry.trips = {{pass = {7}}}
            local aboard = FY.carries(mem, 7)
            view.time = 2000
            FY.holy_ask(view, mem, 7, 1, 2, 35, 45)
            local again = mem.ferry.holy[1]
            return string.format("%s %d %d %d %s %s %s", tostring(ok), a.from, a.to, #mem.ferry.holy,
                tostring(carried), tostring(aboard), tostring(again.x == 35 and again.t == 2000))
        "#;
        let mut r = Value::Nil;
        assert!(
            host.run(src.as_bytes(), c"prophets_across", &mut r),
            "the chunk failed to run: {}",
            String::from_utf8_lossy(host.error())
        );
        assert_eq!(r, Value::Str(b"true 1 2 1 false true true".to_vec()), "the ask: {r:?}");
    }

    #[test]
    fn the_creep_mode_and_guard_read_the_stalemate() {
        // creep.c's consumers read the mode (a stalemate and a tower it can build) and the guard (a creep on: the
        // crew's place). The settings table is the script's, so the test turns the creep on itself.
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data");
        let read_root = root.clone();
        let config = Config {
            session: Default::default(),
            world: None,
            seed: 1,
            budget: 4_000_000,
            memory_limit: 32 << 20,
            check_memory: false,
            read: Some(Box::new(move |path: &str| {
                let rel = path.replace('\\', "/");
                let rel = rel.strip_prefix("Data/").or_else(|| rel.strip_prefix("data/")).unwrap_or(&rel).to_string();
                std::fs::read(read_root.join(rel)).ok()
            })),
            write: None,
            open: None,
            open_context: ptr::null_mut(),
        };
        let mut host = LuaHost::new(config);
        let src = r#"
            local CR = require("ageofai.creep")
            local S = require("ageofai.settings")
            local mem = {creep = {fed_t = 1000, target = 7, behind_x = 12, behind_y = 34}}
            local view = {time = 181000, costs = {}}
            local off = CR.mode(view, mem)                 -- the creep is off
            local g_off = CR.guard(mem)
            S.tower_creep = true
            local no_tower = CR.mode(view, mem)            -- no tower it can build
            view.costs = {{type = "b_guard_tower_paleo"}}
            local late = CR.mode(view, mem)                -- 180000 ms without a food gatherer
            local early = CR.mode({time = 180000, costs = view.costs}, mem)
            local gx, gy = CR.guard(mem)
            mem.creep.wood = 1
            local wood1 = CR.wood({}, mem)
            mem.creep.wood = 0
            local wood0 = CR.wood({}, mem)
            return string.format("%s %s %s %s %s %s,%s %s %s", tostring(off), tostring(g_off), tostring(no_tower),
                tostring(late), tostring(early), tostring(gx), tostring(gy), tostring(wood1), tostring(wood0))
        "#;
        let mut r = Value::Nil;
        assert!(
            host.run(src.as_bytes(), c"creep_mode", &mut r),
            "the chunk failed to run: {}",
            String::from_utf8_lossy(host.error())
        );
        assert_eq!(r, Value::Str(b"false nil false true false 12,34 true false".to_vec()), "the creep's mode: {r:?}");
    }

    #[test]
    fn the_priority_holds_the_next_tower_and_temple() {
        // creep.c THE STONE: in the stalemate the next tower's price is held from units (and a Temple's with an enemy
        // prophet known); buildings may use it, and nothing is held without the mode.
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data");
        let read_root = root.clone();
        let config = Config {
            session: Default::default(),
            world: None,
            seed: 1,
            budget: 4_000_000,
            memory_limit: 32 << 20,
            check_memory: false,
            read: Some(Box::new(move |path: &str| {
                let rel = path.replace('\\', "/");
                let rel = rel.strip_prefix("Data/").or_else(|| rel.strip_prefix("data/")).unwrap_or(&rel).to_string();
                std::fs::read(read_root.join(rel)).ok()
            })),
            write: None,
            open: None,
            open_context: ptr::null_mut(),
        };
        let mut host = LuaHost::new(config);
        let src = r#"
            local P = require("ageofai.priority")
            local view = {time = 1000,
                costs = {
                    {type = "b_guard_tower_paleo", cost = {food = 0, wood = 30, stone = 90, gold = 0, iron = 0}},
                    {type = "b_temple", cost = {food = 0, wood = 100, stone = 0, gold = 50, iron = 0}},
                },
                stock = {food = 100, wood = 1000, stone = 1000, gold = 1000, iron = 1000},
                gatherers = {food = 0, wood = 0}}
            local mem = {creep = {mode = 1, can = 1, ttype = "b_guard_tower_paleo", prophets = 1}}
            local r = P.hold(view, mem, P.S_MIL)
            local b = P.hold(view, mem, P.S_BUILD)
            mem.creep.prophets = 0
            local r2 = P.hold(view, mem, P.S_MIL)
            mem.creep.mode = 0
            local r3 = P.hold(view, mem, P.S_MIL)
            return string.format("%d/%d/%d/%d/%d %d/%d %d/%d/%d %d/%d/%d", r.food, r.wood, r.stone, r.gold, r.iron,
                b.wood, b.stone, r2.wood, r2.stone, r2.gold, r3.wood, r3.stone, r3.gold)
        "#;
        let mut r = Value::Nil;
        assert!(
            host.run(src.as_bytes(), c"creep_stone", &mut r),
            "the chunk failed to run: {}",
            String::from_utf8_lossy(host.error())
        );
        assert_eq!(r, Value::Str(b"0/130/90/50/0 0/0 30/90/0 0/0/0".to_vec()), "THE STONE: {r:?}");
    }

    #[test]
    fn the_stalemates_food_places_cap_the_food_need() {
        // work.c wk_food_places and the mode's cap: fields one each, a bush six, an animal three (none with nothing
        // left); with no place the food need is 0 and the 4% floor passes it by.
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data");
        let read_root = root.clone();
        let config = Config {
            session: Default::default(),
            world: None,
            seed: 1,
            budget: 4_000_000,
            memory_limit: 32 << 20,
            check_memory: false,
            read: Some(Box::new(move |path: &str| {
                let rel = path.replace('\\', "/");
                let rel = rel.strip_prefix("Data/").or_else(|| rel.strip_prefix("data/")).unwrap_or(&rel).to_string();
                std::fs::read(read_root.join(rel)).ok()
            })),
            write: None,
            open: None,
            open_context: ptr::null_mut(),
        };
        let mut host = LuaHost::new(config);
        let src = r#"
            local W = require("ageofai.work")
            local food = {{type = "bush", amount = 100}, {type = "deer", amount = 50}, {type = "bush", amount = 0}}
            local classes = {bush = {family = 0x10}, deer = {family = 0x11}}
            local places = W.food_places({}, {eco = {fields = 2}}, nil, food, function(t) return classes[t] end)
            local none = W.food_places({}, {eco = {}}, nil, {}, function() return nil end)
            local f1, t1, s1 = W.stale_food(50, 100, 2, 20)
            local f2, t2, s2 = W.stale_food(50, 100, 0, 20)
            return string.format("%d %d %d/%d/%s %d/%d/%s", places, none, f1, t1, tostring(s1), f2, t2, tostring(s2))
        "#;
        let mut r = Value::Nil;
        assert!(
            host.run(src.as_bytes(), c"food_places", &mut r),
            "the chunk failed to run: {}",
            String::from_utf8_lossy(host.error())
        );
        assert_eq!(r, Value::Str(b"11 0 40/90/false 0/50/true".to_vec()), "the food places: {r:?}");
    }

    #[test]
    fn the_squadrons_answer_a_transports_escort_ask() {
        // convoy.c / squadrons.c ESCORT: the ask is refreshed on one slot, a second transport fills another, and the
        // pick is a scout group on the transport's sea not running before a main squadron.
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data");
        let read_root = root.clone();
        let config = Config {
            session: Default::default(),
            world: None,
            seed: 1,
            budget: 4_000_000,
            memory_limit: 32 << 20,
            check_memory: false,
            read: Some(Box::new(move |path: &str| {
                let rel = path.replace('\\', "/");
                let rel = rel.strip_prefix("Data/").or_else(|| rel.strip_prefix("data/")).unwrap_or(&rel).to_string();
                std::fs::read(read_root.join(rel)).ok()
            })),
            write: None,
            open: None,
            open_context: ptr::null_mut(),
        };
        let mut host = LuaHost::new(config);
        let src = r#"
            local SQ = require("ageofai.squadrons")
            local mem, view = {}, {time = 1000}
            local ok = SQ.escort_ask(view, mem, 7, 2, 10, 10, 90, 90)
            local fx1 = mem.squadrons.esc[1].from_x
            view.time = 2000
            SQ.escort_ask(view, mem, 7, 2, 11, 11, 91, 91)
            local fx2 = mem.squadrons.esc[1].from_x
            SQ.escort_ask(view, mem, 8, 2, 12, 12, 92, 92)
            local n = #mem.squadrons.esc
            local groups = {
                {i = 1, on = true, kind = SQ.KIND.main, ocean = 2, state = "rest", zc_x = 10, zc_y = 10},
                {i = 2, on = true, kind = SQ.KIND.scout, ocean = 2, state = "rest", zc_x = 50, zc_y = 50},
                {i = 3, on = true, kind = SQ.KIND.scout, ocean = 2, state = "flee", zc_x = 12, zc_y = 12},
                {i = 4, on = true, kind = SQ.KIND.scout, ocean = 3, state = "rest", zc_x = 11, zc_y = 11},
            }
            local pick = SQ.escort_pick(groups, 2, 12, 12)
            groups[2].escort = {ship = 7}
            local pick2 = SQ.escort_pick(groups, 2, 12, 12)
            return string.format("%s %d %d %d %d %d", tostring(ok), fx1, fx2, n, pick.i, pick2.i)
        "#;
        let mut r = Value::Nil;
        assert!(
            host.run(src.as_bytes(), c"escort", &mut r),
            "the chunk failed to run: {}",
            String::from_utf8_lossy(host.error())
        );
        assert_eq!(r, Value::Str(b"true 10 11 2 2 1".to_vec()), "the escort: {r:?}");
    }

    #[test]
    fn the_fleet_by_need_picks_the_ships_gain_per_cost() {
        // army_view.c fleet_need_pick over plain records: the candidate whose 1000 resources' worth adds most to the
        // fight estimate; with nothing expected at sea the mix's pick; a zero-cost candidate is no candidate.
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data");
        let read_root = root.clone();
        let config = Config {
            session: Default::default(),
            world: None,
            seed: 1,
            budget: 4_000_000,
            memory_limit: 32 << 20,
            check_memory: false,
            read: Some(Box::new(move |path: &str| {
                let rel = path.replace('\\', "/");
                let rel = rel.strip_prefix("Data/").or_else(|| rel.strip_prefix("data/")).unwrap_or(&rel).to_string();
                std::fs::read(read_root.join(rel)).ok()
            })),
            write: None,
            open: None,
            open_context: ptr::null_mut(),
        };
        let mut host = LuaHost::new(config);
        let src = r#"
            local AV = require("ageofai.army_view")
            local own = {{type = "galley", hp = 100}}
            local enemy = {{type = "battleship", hp = 1000}}
            local costs = {galley = 100, frigate = 500, battleship = 1000, none = 0}
            local hps = {galley = 100, frigate = 500, battleship = 2000, none = 1000}
            local cands = {"galley", "frigate", "battleship", "none"}
            local function ratio(o, e)
                local oh, eh = 0, 0
                for _, u in ipairs(o) do oh = oh + u.hp end
                for _, u in ipairs(e) do eh = eh + u.hp end
                return oh / eh
            end
            local function cost(t) return costs[t] end
            local function hp(t) return hps[t] end
            local best = AV.fleet_pick(own, enemy, cands, cost, hp, "frigate", ratio)
            local none = AV.fleet_pick(own, {}, cands, cost, hp, "frigate", ratio)
            return string.format("%s %s %d", tostring(best), tostring(none), #own)
        "#;
        let mut r = Value::Nil;
        assert!(
            host.run(src.as_bytes(), c"fleet_need", &mut r),
            "the chunk failed to run: {}",
            String::from_utf8_lossy(host.error())
        );
        assert_eq!(r, Value::Str(b"battleship frigate 1".to_vec()), "the fleet by need: {r:?}");
    }

    #[test]
    fn the_army_view_maps_a_counter_class_to_its_type() {
        // army_view.c avx_class_type/avx_counters over fabricated classes: the class is the class's AI kind (a
        // spearman's 6, a clubman's 4, an archer's 24), the class's strongest type, and the 3/2/1 vote at
        // AVX_ANTICIPATE of what the enemy fields.
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data");
        let read_root = root.clone();
        let config = Config {
            session: Default::default(),
            world: None,
            seed: 1,
            budget: 4_000_000,
            memory_limit: 32 << 20,
            check_memory: false,
            read: Some(Box::new(move |path: &str| {
                let rel = path.replace('\\', "/");
                let rel = rel.strip_prefix("Data/").or_else(|| rel.strip_prefix("data/")).unwrap_or(&rel).to_string();
                std::fs::read(read_root.join(rel)).ok()
            })),
            write: None,
            open: None,
            open_context: ptr::null_mut(),
        };
        let mut host = LuaHost::new(config);
        let src = r#"
            local AV = require("ageofai.army_view")
            local pool = {"inf02_spearman", "inf01_clubman", "arch03_simple_bowman", "gun_spear06_balistae",
                          "inf12_halberdier"}
            local kinds = {inf02_spearman = {ai_kind = 6}, inf01_clubman = {ai_kind = 4},
                           arch03_simple_bowman = {ai_kind = 24}, gun_spear06_balistae = {ai_kind = 10},
                           inf12_halberdier = {ai_kind = 6}}
            local stats = {inf02_spearman = {hp = 85, attack = 15, epoch = 1},
                           inf01_clubman = {hp = 135, attack = 8, epoch = 0},
                           arch03_simple_bowman = {hp = 75, attack = 6, epoch = 1},
                           gun_spear06_balistae = {hp = 60, attack = 20, epoch = 2},
                           inf12_halberdier = {hp = 40, attack = 5, epoch = 3}}
            local counters = {inf01_clubman = {6, 0, 0}, arch03_simple_bowman = {4, 4, 10},
                              inf02_spearman = {24, 24, 20}}
            local function rps(t) return AV.rps_kind(kinds[t]) end
            local function st(t) return stats[t] end
            local function cs(t) return counters[t] end
            local spear = AV.class_type(pool, 6, rps, st, 1)
            local newer = AV.class_type(pool, 6, rps, st, 3)
            local arch = AV.class_type(pool, 24, rps, st, 1)
            local field = AV.class_type(pool, 10, rps, st, 2)
            local exp = AV.counters({inf01_clubman = 2}, pool, rps, st, 1, 10, cs)
            return string.format("%s %s %s %s %.0f", tostring(spear), tostring(newer), tostring(arch),
                tostring(field), exp["inf02_spearman"] or 0)
        "#;
        let mut r = Value::Nil;
        assert!(
            host.run(src.as_bytes(), c"counters", &mut r),
            "the chunk failed to run: {}",
            String::from_utf8_lossy(host.error())
        );
        assert_eq!(
            r,
            Value::Str(b"inf02_spearman inf12_halberdier arch03_simple_bowman gun_spear06_balistae 5".to_vec()),
            "the counters: {r:?}"
        );
    }

    #[test]
    fn module_names_and_paths() {
        assert!(module_name(b"lib.util") && module_name(&[b'a'; 96]) && !module_name(&[b'a'; 97]));
        for bad in [&b""[..], b".a", b"a.", b"a..b", b"a/b", b"a\\b", b"C:", b"a-b"] {
            assert!(!module_name(bad));
        }
        let (p, c) = module_paths(b"lib.deep.x");
        assert_eq!(CStr::from_bytes_until_nul(&p).unwrap().to_bytes(), b"ai\\lib\\deep\\x.lua");
        assert_eq!(CStr::from_bytes_until_nul(&c).unwrap().to_bytes(), b"@ai/lib/deep/x.lua");
    }

    #[test]
    fn luaconf_facts() {
        // what the host's own code assumes of Lua 5.5's luaconf.h (mlua-sys's constants)
        assert_eq!(LUA_REGISTRYINDEX, -(i32::MAX / 2 + 1000));
        assert_eq!(LUAL_BUFFERSIZE, 1024);
        assert_eq!(std::mem::size_of::<luaL_Buffer>(), 4 * 8 + 1024);
        assert_eq!(LUA_MASKCOUNT, 8);
        assert_eq!((LUA_NOREF, LUA_REFNIL), (-2, -1));
        assert_eq!(std::mem::size_of::<lua_Integer>(), 8);
    }
}
