//! The part of Lua's C API that `lua_host` calls, declared `extern "C"` (cannot unwind) over `mlua-sys`'s types and
//! constants (`lua55`, `vendored`: Lua 5.5 compiled unmodified from the `lua-src` crate, in the Rust library).
//!
//! Why not `mlua-sys`'s own functions: it declares them `extern "C-unwind"`. Lua raises an error with longjmp, and the
//! MSVC CRT's longjmp unwinds the stack (an SEH unwind). With `panic = "abort"` (the release profile) every Rust
//! function cannot unwind, so rustc puts an abort pad around each call of a function that may unwind: the first
//! script error crossing a Rust frame aborted the game ("panic in a function that cannot unwind"). Declared
//! `extern "C"`, the calls get no pad in either profile; the functions Lua calls are `extern "C-unwind"` (no pad
//! under `panic = "unwind"`, the tests' profile, either). Every macro of `lua.h`/`lauxlib.h` used is spelt here as
//! the C defines it.
#![allow(non_snake_case, non_camel_case_types, clippy::missing_safety_doc)]

use std::ffi::{c_char, c_void, CStr};

pub use mlua_sys::{
    luaL_Buffer, lua_Debug, lua_Integer, lua_Number, lua_State, lua_upvalueindex, LUAL_BUFFERSIZE, LUA_ERRMEM,
    LUA_ERRSYNTAX, LUA_MASKCOUNT, LUA_NOREF, LUA_OK, LUA_REFNIL, LUA_REGISTRYINDEX, LUA_RIDX_GLOBALS, LUA_TBOOLEAN,
    LUA_TFUNCTION, LUA_TLIGHTUSERDATA, LUA_TNIL, LUA_TNUMBER, LUA_TSTRING, LUA_TTABLE, LUA_TTHREAD, LUA_TUSERDATA,
};

/// A C function Lua calls (`lua_CFunction`): it may raise (longjmp).
pub(crate) type lua_CFunction = unsafe extern "C-unwind" fn(L: *mut lua_State) -> i32;
/// The count hook (`lua_Hook`): it may raise.
pub(crate) type lua_Hook = unsafe extern "C-unwind" fn(L: *mut lua_State, ar: *mut lua_Debug);
/// The allocator (`lua_Alloc`): it never raises.
pub(crate) type lua_Alloc =
    unsafe extern "C" fn(ud: *mut c_void, ptr: *mut c_void, osize: usize, nsize: usize) -> *mut c_void;
type lua_KFunction = unsafe extern "C-unwind" fn(L: *mut lua_State, status: i32, ctx: isize) -> i32;

// (Lua's own declarations come from lua.h: lib.rs keeps this module out of the headers)
extern "C" {
    pub fn lua_newstate(f: lua_Alloc, ud: *mut c_void, seed: u32) -> *mut lua_State;
    pub fn lua_close(L: *mut lua_State);
    pub fn lua_atpanic(L: *mut lua_State, panicf: lua_CFunction) -> Option<lua_CFunction>;
    pub fn lua_getallocf(L: *mut lua_State, ud: *mut *mut c_void) -> lua_Alloc;
    pub fn lua_sethook(L: *mut lua_State, func: Option<lua_Hook>, mask: i32, count: i32);

    pub fn lua_absindex(L: *mut lua_State, idx: i32) -> i32;
    pub fn lua_gettop(L: *mut lua_State) -> i32;
    pub fn lua_settop(L: *mut lua_State, idx: i32);
    pub fn lua_pushvalue(L: *mut lua_State, idx: i32);
    pub fn lua_rotate(L: *mut lua_State, idx: i32, n: i32);
    pub fn lua_copy(L: *mut lua_State, fromidx: i32, toidx: i32);
    pub fn lua_checkstack(L: *mut lua_State, n: i32) -> i32;

    pub fn lua_isinteger(L: *mut lua_State, idx: i32) -> i32;
    pub fn lua_type(L: *mut lua_State, idx: i32) -> i32;
    pub fn lua_typename(L: *mut lua_State, tp: i32) -> *const c_char;
    pub fn lua_tonumberx(L: *mut lua_State, idx: i32, isnum: *mut i32) -> lua_Number;
    pub fn lua_tointegerx(L: *mut lua_State, idx: i32, isnum: *mut i32) -> lua_Integer;
    pub fn lua_toboolean(L: *mut lua_State, idx: i32) -> i32;
    pub fn lua_tolstring(L: *mut lua_State, idx: i32, len: *mut usize) -> *const c_char;
    pub fn lua_touserdata(L: *mut lua_State, idx: i32) -> *mut c_void;
    pub fn lua_rawlen(L: *mut lua_State, idx: i32) -> u64;
    pub fn lua_topointer(L: *mut lua_State, idx: i32) -> *const c_void;

    pub fn lua_pushnil(L: *mut lua_State);
    pub fn lua_pushinteger(L: *mut lua_State, n: lua_Integer);
    pub fn lua_pushlstring(L: *mut lua_State, s: *const c_char, len: usize) -> *const c_char;
    pub fn lua_pushstring(L: *mut lua_State, s: *const c_char) -> *const c_char;
    pub fn lua_pushcclosure(L: *mut lua_State, f: lua_CFunction, n: i32);
    pub fn lua_pushboolean(L: *mut lua_State, b: i32);
    pub fn lua_pushlightuserdata(L: *mut lua_State, p: *mut c_void);

    pub fn lua_getfield(L: *mut lua_State, idx: i32, k: *const c_char) -> i32;
    pub fn lua_rawget(L: *mut lua_State, idx: i32) -> i32;
    pub fn lua_rawgeti(L: *mut lua_State, idx: i32, n: lua_Integer) -> i32;
    pub fn lua_geti(L: *mut lua_State, idx: i32, n: lua_Integer) -> i32;
    pub fn lua_seti(L: *mut lua_State, idx: i32, n: lua_Integer);
    pub fn lua_compare(L: *mut lua_State, idx1: i32, idx2: i32, op: i32) -> i32;
    pub fn lua_createtable(L: *mut lua_State, narr: i32, nrec: i32);
    pub fn lua_newuserdatauv(L: *mut lua_State, sz: usize, nuvalue: i32) -> *mut c_void;
    pub fn lua_getmetatable(L: *mut lua_State, objindex: i32) -> i32;
    pub fn lua_setfield(L: *mut lua_State, idx: i32, k: *const c_char);
    pub fn lua_rawset(L: *mut lua_State, idx: i32);
    pub fn lua_rawseti(L: *mut lua_State, idx: i32, n: lua_Integer);

    pub fn lua_callk(L: *mut lua_State, nargs: i32, nresults: i32, ctx: isize, k: Option<lua_KFunction>);
    pub fn lua_pcallk(
        L: *mut lua_State,
        nargs: i32,
        nresults: i32,
        errfunc: i32,
        ctx: isize,
        k: Option<lua_KFunction>,
    ) -> i32;
    pub fn lua_error(L: *mut lua_State) -> i32;
    pub fn lua_next(L: *mut lua_State, idx: i32) -> i32;
    pub fn lua_gettable(L: *mut lua_State, idx: i32) -> i32;
    pub fn lua_settable(L: *mut lua_State, idx: i32);

    pub fn luaL_getmetafield(L: *mut lua_State, obj: i32, e: *const c_char) -> i32;
    pub fn luaL_tolstring(L: *mut lua_State, idx: i32, len: *mut usize) -> *const c_char;
    pub fn luaL_argerror(L: *mut lua_State, arg: i32, extramsg: *const c_char) -> i32;
    pub fn luaL_checklstring(L: *mut lua_State, arg: i32, l: *mut usize) -> *const c_char;
    pub fn luaL_checkinteger(L: *mut lua_State, arg: i32) -> lua_Integer;
    pub fn luaL_checkstack(L: *mut lua_State, sz: i32, msg: *const c_char);
    pub fn luaL_checktype(L: *mut lua_State, arg: i32, t: i32);
    pub fn luaL_checkany(L: *mut lua_State, arg: i32);
    pub fn luaL_error(L: *mut lua_State, fmt: *const c_char, ...) -> i32;
    pub fn luaL_len(L: *mut lua_State, idx: i32) -> lua_Integer;
    pub fn luaL_ref(L: *mut lua_State, t: i32) -> i32;
    pub fn luaL_unref(L: *mut lua_State, t: i32, r: i32);
    pub fn luaL_loadbufferx(
        L: *mut lua_State,
        buff: *const c_char,
        sz: usize,
        name: *const c_char,
        mode: *const c_char,
    ) -> i32;
    pub fn luaL_traceback(L: *mut lua_State, L1: *mut lua_State, msg: *const c_char, level: i32);
    pub fn luaL_requiref(L: *mut lua_State, modname: *const c_char, openf: lua_CFunction, glb: i32);
    pub fn luaL_buffinit(L: *mut lua_State, B: *mut luaL_Buffer);
    pub fn luaL_prepbuffsize(B: *mut luaL_Buffer, sz: usize) -> *mut c_char;
    pub fn luaL_addvalue(B: *mut luaL_Buffer);
    pub fn luaL_pushresult(B: *mut luaL_Buffer);
}

extern "C-unwind" {
    // only passed to luaL_requiref, never called from Rust
    pub fn luaopen_base(L: *mut lua_State) -> i32;
    pub fn luaopen_table(L: *mut lua_State) -> i32;
    pub fn luaopen_string(L: *mut lua_State) -> i32;
    pub fn luaopen_math(L: *mut lua_State) -> i32;
    pub fn luaopen_utf8(L: *mut lua_State) -> i32;
}

// ---- lua.h's and lauxlib.h's constants

/// `lua_compare`'s less-than.
pub const LUA_OPLT: i32 = 1;

/// Borrowed handle to a live `lua_State` inside a Lua callback or host method.
///
/// Zero-cost, `Copy`, and has no `Drop` impl so it is safe across Lua `longjmp` errors.
#[derive(Clone, Copy)]
pub(crate) struct LuaCtx<'a>(*mut lua_State, std::marker::PhantomData<&'a ()>);

macro_rules! lua_methods {
    (
        $(
            fn $name:ident($($arg:ident : $ty:ty),* $(,)?) $(-> $ret:ty)? => |$l:ident| $body:expr;
        )*
    ) => {
        $(
            #[inline(always)]
            pub(crate) fn $name(self, $($arg: $ty),*) $(-> $ret)? {
                let $l = self.0;
                unsafe { $body }
            }
        )*
    };
}

#[cfg_attr(test, allow(dead_code))]
impl<'a> LuaCtx<'a> {
    /// Wraps a live `lua_State` pointer passed by Lua into a callback.
    #[inline(always)]
    pub(crate) fn from_raw(l: *mut lua_State) -> Self {
        Self(l, std::marker::PhantomData)
    }

    #[inline(always)]
    pub(crate) fn raw(self) -> *mut lua_State {
        self.0
    }

    lua_methods! {
        fn alloc_userdata() -> *mut c_void => |l| {
            let mut ud = std::ptr::null_mut();
            lua_getallocf(l, &mut ud);
            ud
        };
        fn set_hook(func: Option<lua_Hook>, mask: i32, count: i32) => |l| lua_sethook(l, func, mask, count);
        fn abs_index(idx: i32) -> i32 => |l| lua_absindex(l, idx);
        fn get_top() -> i32 => |l| lua_gettop(l);
        fn set_top(idx: i32) => |l| lua_settop(l, idx);
        fn push_value(idx: i32) => |l| lua_pushvalue(l, idx);
        fn insert(idx: i32) => |l| lua_rotate(l, idx, 1);
        fn replace(idx: i32) => |l| {
            lua_copy(l, -1, idx);
            lua_settop(l, -2);
        };
        fn check_stack(extra: i32) -> bool => |l| lua_checkstack(l, extra) != 0;
        fn check_stack_msg(sz: i32, msg: &CStr) => |l| luaL_checkstack(l, sz, msg.as_ptr());
        fn type_of(idx: i32) -> i32 => |l| lua_type(l, idx);
        fn type_name(tp: i32) -> &'a CStr => |l| CStr::from_ptr(lua_typename(l, tp));
        fn is_integer(idx: i32) -> bool => |l| lua_isinteger(l, idx) != 0;
        fn to_boolean(idx: i32) -> bool => |l| lua_toboolean(l, idx) != 0;
        fn to_integer(idx: i32) -> i64 => |l| lua_tointegerx(l, idx, std::ptr::null_mut());
        fn to_number(idx: i32) -> f64 => |l| lua_tonumberx(l, idx, std::ptr::null_mut());
        fn to_bytes(idx: i32) -> Option<&'a [u8]> => |l| {
            let mut len = 0usize;
            let p = lua_tolstring(l, idx, &mut len);
            if p.is_null() {
                None
            } else if len == 0 {
                Some(&[])
            } else {
                Some(std::slice::from_raw_parts(p.cast::<u8>(), len))
            }
        };
        fn to_cstr(idx: i32) -> Option<&'a CStr> => |l| {
            let p = lua_tolstring(l, idx, std::ptr::null_mut());
            if p.is_null() {
                None
            } else {
                Some(CStr::from_ptr(p))
            }
        };
        fn to_userdata(idx: i32) -> *mut c_void => |l| lua_touserdata(l, idx);
        fn raw_len(idx: i32) -> u64 => |l| lua_rawlen(l, idx);
        fn to_pointer(idx: i32) -> *const c_void => |l| lua_topointer(l, idx);
        fn upvalue_userdata(n: i32) -> *mut c_void => |l| lua_touserdata(l, lua_upvalueindex(n));
        fn push_nil() => |l| lua_pushnil(l);
        fn push_boolean(b: bool) => |l| lua_pushboolean(l, i32::from(b));
        fn push_integer(n: i64) => |l| lua_pushinteger(l, n);
        fn push_bytes(s: &[u8]) => |l| {
            lua_pushlstring(l, s.as_ptr().cast(), s.len());
        };
        fn push_cstr(s: &CStr) => |l| {
            lua_pushstring(l, s.as_ptr());
        };
        fn push_cclosure(f: lua_CFunction, n: i32) => |l| lua_pushcclosure(l, f, n);
        fn push_lightuserdata(p: *mut c_void) => |l| lua_pushlightuserdata(l, p);
        fn create_table(narr: i32, nrec: i32) => |l| lua_createtable(l, narr, nrec);
        fn get_metatable(idx: i32) -> bool => |l| lua_getmetatable(l, idx) != 0;
        fn get_field(idx: i32, key: &CStr) -> i32 => |l| lua_getfield(l, idx, key.as_ptr());
        fn set_field(idx: i32, key: &CStr) => |l| lua_setfield(l, idx, key.as_ptr());
        fn get_table(idx: i32) -> i32 => |l| lua_gettable(l, idx);
        fn set_table(idx: i32) => |l| lua_settable(l, idx);
        fn raw_get(idx: i32) -> i32 => |l| lua_rawget(l, idx);
        fn raw_set(idx: i32) => |l| lua_rawset(l, idx);
        fn raw_geti(idx: i32, n: i64) -> i32 => |l| lua_rawgeti(l, idx, n);
        fn raw_seti(idx: i32, n: i64) => |l| lua_rawseti(l, idx, n);
        fn geti(idx: i32, n: i64) -> i32 => |l| lua_geti(l, idx, n);
        fn seti(idx: i32, n: i64) => |l| lua_seti(l, idx, n);
        fn compare_lt(idx1: i32, idx2: i32) -> bool => |l| lua_compare(l, idx1, idx2, LUA_OPLT) != 0;
        fn next(idx: i32) -> bool => |l| lua_next(l, idx) != 0;
        fn call(nargs: i32, nresults: i32) => |l| lua_callk(l, nargs, nresults, 0, None);
        fn pcall(nargs: i32, nresults: i32, errfunc: i32) -> i32 => |l| lua_pcallk(l, nargs, nresults, errfunc, 0, None);
        fn error() -> i32 => |l| lua_error(l);
        fn get_metafield(obj: i32, key: &CStr) -> i32 => |l| luaL_getmetafield(l, obj, key.as_ptr());
        fn tolstring_aux(idx: i32) -> Option<&'a CStr> => |l| {
            let p = luaL_tolstring(l, idx, std::ptr::null_mut());
            if p.is_null() {
                None
            } else {
                Some(CStr::from_ptr(p))
            }
        };
        fn arg_error(arg: i32, msg: &CStr) -> i32 => |l| luaL_argerror(l, arg, msg.as_ptr());
        fn check_bytes(arg: i32) -> &'a [u8] => |l| {
            let mut len = 0usize;
            let p = luaL_checklstring(l, arg, &mut len);
            if len == 0 || p.is_null() {
                &[]
            } else {
                std::slice::from_raw_parts(p.cast::<u8>(), len)
            }
        };
        fn check_cstr(arg: i32) -> &'a CStr => |l| CStr::from_ptr(luaL_checklstring(l, arg, std::ptr::null_mut()));
        fn check_integer(arg: i32) -> i64 => |l| luaL_checkinteger(l, arg);
        fn check_type(arg: i32, t: i32) => |l| luaL_checktype(l, arg, t);
        fn check_any(arg: i32) => |l| luaL_checkany(l, arg);
        fn len_aux(idx: i32) -> i64 => |l| luaL_len(l, idx);
        fn ref_registry() -> i32 => |l| luaL_ref(l, LUA_REGISTRYINDEX);
        fn unref_registry(r: i32) => |l| luaL_unref(l, LUA_REGISTRYINDEX, r);
        fn load_buffer_text(buff: &[u8], name: &CStr) -> i32 => |l| {
            luaL_loadbufferx(l, buff.as_ptr().cast(), buff.len(), name.as_ptr(), c"t".as_ptr())
        };
        fn traceback_self(msg: Option<&CStr>, level: i32) => |l| {
            luaL_traceback(l, l, msg.map_or(std::ptr::null(), CStr::as_ptr), level);
        };
        fn requiref(modname: &CStr, openf: lua_CFunction, glb: bool) => |l| {
            luaL_requiref(l, modname.as_ptr(), openf, i32::from(glb));
        };
        fn error_msg(msg: &CStr) -> i32 => |l| luaL_error(l, c"%s".as_ptr(), msg.as_ptr());
        fn error_cstr(fmt: &CStr, s: &CStr) -> i32 => |l| luaL_error(l, fmt.as_ptr(), s.as_ptr());
        fn error_cstr2(fmt: &CStr, a: &CStr, b: &CStr) -> i32 => |l| luaL_error(l, fmt.as_ptr(), a.as_ptr(), b.as_ptr());
        fn error_int(fmt: &CStr, v: i64) -> i32 => |l| luaL_error(l, fmt.as_ptr(), v);
        fn error_char(fmt: &CStr, ch: u8) -> i32 => |l| luaL_error(l, fmt.as_ptr(), i32::from(ch));
    }

    #[inline(always)]
    pub(crate) fn pop(self, n: i32) {
        self.set_top(-n - 1)
    }

    #[inline(always)]
    pub(crate) fn is_nil(self, idx: i32) -> bool {
        self.type_of(idx) == LUA_TNIL
    }

    #[inline(always)]
    pub(crate) fn is_table(self, idx: i32) -> bool {
        self.type_of(idx) == LUA_TTABLE
    }

    #[inline(always)]
    pub(crate) fn str_eq(self, idx: i32, expected: &CStr) -> bool {
        self.to_cstr(idx) == Some(expected)
    }

    #[inline(always)]
    pub(crate) fn push_cfunction(self, f: lua_CFunction) {
        self.push_cclosure(f, 0)
    }

    #[inline(always)]
    pub(crate) fn push_global_table(self) {
        self.raw_geti(LUA_REGISTRYINDEX, LUA_RIDX_GLOBALS);
    }

    #[inline(always)]
    pub(crate) fn new_table(self) {
        self.create_table(0, 0)
    }

    #[inline(always)]
    pub(crate) fn charge(self, amount: i64) {
        crate::ai::lua_host::charge(self, amount)
    }

    #[inline(always)]
    pub(crate) fn used_binding(self) -> i32 {
        crate::ai::lua_host::used_binding(self)
    }
}
