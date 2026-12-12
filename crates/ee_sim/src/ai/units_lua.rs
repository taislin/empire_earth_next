//! The per-unit bindings' Lua helpers (`EECPNextUnits.cpp`, docs/AI_LUA_UNITS.md): the argument readers (ids,
//! optional fields, `near`, a class, a layer, the units filter) and the result pushers (a command's result, a
//! record's fields, a sorted id list). The bindings (`ai.units`, `ai.move`, ...) stay C++ over the game's objects
//! and call these.
//!
//! Every Lua API call is the C++'s, in its order (the same blocks allocated, the same metamethods run). A metamethod
//! may raise (a script's `__index`): the functions here are `extern "C-unwind"` over `lua_api`'s `extern "C"`
//! declarations and hold nothing with a destructor, so the error crosses them as it crossed the C++ (no abort pad
//! under the release profile's `panic = "abort"`, see lua_api.rs). Values keep the C++'s `long` (`c_long`: 32 bits on
//! Windows, 64 on the others), truncated where the C++ cast them, so a comparison sees what the C++ saw.
#![allow(clippy::missing_safety_doc)] // each function's contract is its doc's "Safety:"

use std::ffi::CStr;

use crate::ai::lua_api::*;

/// The ids one call takes (`kMaxIds`).
pub(crate) const MAX_IDS: usize = 4000;
/// Class names in one filter's `type` list (`kUnitsMaxTypes`).
pub(crate) const MAX_TYPES: usize = 16;

/// A command's refusal reasons (`CmdReason`), by index.
const REASON_NAMES: [&CStr; 11] = [
    c"none",
    c"bad_argument",
    c"not_own",
    c"not_seen",
    c"unexplored",
    c"cannot_place",
    c"cannot_afford",
    c"cannot_do",
    c"limit",
    c"full",
    c"not_in_epoch",
];

/// An `(sort key, id)` pair of the C++'s `std::vector<std::pair<long long, long>>` (the same layout).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct EeAiUnitsSortEntry {
    pub key: i64,
    pub id: i32,
}

/// `EECPUnitsFilter` (ai.units' and ai.seen's filter).
#[derive(Clone, Copy, Debug)]
pub struct EeAiUnitsFilter<'a> {
    pub kind_type: i32,
    pub types: [i32; 16], // MAX_TYPES
    pub type_count: i32,
    pub category: Option<&'a CStr>,
    pub has_near: bool,
    pub x: i32,
    pub y: i32,
    pub r: i32,
    pub idle: i32,
    pub built: i32,
    pub armed: i32,
    pub held: Option<&'a CStr>,
    pub action: Option<&'a CStr>,
    pub player: i32,
    pub enemy: i32,
    pub kind: i32,
    pub limit: i32,
}

impl Default for EeAiUnitsFilter<'_> {
    fn default() -> Self {
        Self {
            kind_type: -1,
            types: [0; MAX_TYPES],
            type_count: 0,
            category: None,
            has_near: false,
            x: 0,
            y: 0,
            r: 0,
            idle: -1,
            built: -1,
            armed: -1,
            held: None,
            action: None,
            player: -1,
            enemy: -1,
            kind: -1,
            limit: -1,
        }
    }
}

/// `EECPUnitsClassArg`: an integer (a class id) or a class name at `index` -> the class (negative: none).
pub(crate) fn class_arg(l: LuaCtx<'_>, index: i32, by_name: fn(&CStr) -> i32) -> i32 {
    if l.type_of(index) == LUA_TNUMBER && l.is_integer(index) {
        return l.to_integer(index) as i32;
    }
    if l.type_of(index) != LUA_TSTRING {
        return -1;
    }
    l.to_cstr(index).map_or(-1, by_name)
}

/// `EECPUnitsReadIds`: the ids at `index` (an integer, or an array of integers, at most `out.len()`) into `out` ->
/// `(count, bad)`. No error.
pub(crate) fn read_ids(l: LuaCtx<'_>, index: i32, out: &mut [i32]) -> (usize, i32) {
    let cap = out.len().min(MAX_IDS);
    let mut count = 0usize;
    let mut bad: i32 = 0;
    if l.type_of(index) == LUA_TNUMBER {
        if l.is_integer(index) {
            if cap > 0 {
                out[0] = l.to_integer(index) as i32;
                count = 1;
            }
        } else {
            bad += 1;
        }
        return (count, bad);
    }
    if l.type_of(index) != LUA_TTABLE {
        return (0, 1);
    }
    let n = l.raw_len(index) as i64;
    let mut i: i64 = 1;
    while i <= n && count < cap {
        l.raw_geti(index, i);
        if l.is_integer(-1) {
            out[count] = l.to_integer(-1) as i32;
            count += 1;
        } else {
            bad += 1;
        }
        l.pop(1);
        i += 1;
    }
    (count, bad)
}

/// `EECPUnitsOptInt`: an integer field of the table at `table` -> found, the value in `*out`.
pub(crate) fn opt_int(l: LuaCtx<'_>, table: i32, key: &CStr, out: &mut i32) -> bool {
    if l.type_of(table) != LUA_TTABLE {
        return false;
    }
    l.get_field(table, key);
    let found = l.is_integer(-1);
    if found {
        *out = l.to_integer(-1) as i32;
    }
    l.pop(1);
    found
}

/// `EECPUnitsOptBool`: a field's truth (nil, or no table: `default`).
pub(crate) fn opt_bool(l: LuaCtx<'_>, table: i32, key: &CStr, default: bool) -> bool {
    if l.type_of(table) != LUA_TTABLE {
        return default;
    }
    l.get_field(table, key);
    let v = if l.is_nil(-1) { default } else { l.to_boolean(-1) };
    l.pop(1);
    v
}

/// `EECPUnitsOptString`: a string field -> a borrowed Lua string (valid while the table holds it), or `None`.
pub(crate) fn opt_string<'a>(l: LuaCtx<'a>, table: i32, key: &CStr) -> Option<&'a CStr> {
    if l.type_of(table) != LUA_TTABLE {
        return None;
    }
    l.get_field(table, key);
    let v = if l.type_of(-1) == LUA_TSTRING { l.to_cstr(-1) } else { None };
    l.pop(1);
    v
}

/// `EECPUnitsOptNear`: `near = {x, y[, r]}` -> `Some((x, y, r))` (r 1,000,000 when it is not an integer).
pub(crate) fn opt_near(l: LuaCtx<'_>, table: i32) -> Option<(i32, i32, i32)> {
    if l.type_of(table) != LUA_TTABLE {
        return None;
    }
    l.get_field(table, c"near");
    let mut out = None;
    if l.type_of(-1) == LUA_TTABLE {
        let t = l.get_top();
        l.raw_geti(t, 1);
        l.raw_geti(t, 2);
        l.raw_geti(t, 3);
        if l.is_integer(-3) && l.is_integer(-2) {
            let x = l.to_integer(-3) as i32;
            let y = l.to_integer(-2) as i32;
            let r = if l.is_integer(-1) { l.to_integer(-1) as i32 } else { 1_000_000 };
            out = Some((x, y, r));
        }
        l.pop(3);
    }
    l.pop(1);
    out
}

/// `EECPUnitsOptAmount`: an integer field, 0 when missing or negative (as a `long`).
pub(crate) fn opt_amount(l: LuaCtx<'_>, table: i32, key: &CStr) -> i32 {
    if l.type_of(table) != LUA_TTABLE {
        return 0;
    }
    l.get_field(table, key);
    let v = if l.is_integer(-1) { l.to_integer(-1) as i32 } else { 0 };
    l.pop(1);
    v.max(0)
}

/// `EECPUnitsSetInt`: `t[key] = value` on the table on top.
pub(crate) fn set_int(l: LuaCtx<'_>, key: &CStr, value: i32) {
    l.push_integer(value as i64);
    l.set_field(-2, key);
}

/// `EECPUnitsSetStr`.
pub(crate) fn set_str(l: LuaCtx<'_>, key: &CStr, value: &CStr) {
    l.push_cstr(value);
    l.set_field(-2, key);
}

/// `EECPUnitsSetBool`.
pub(crate) fn set_bool(l: LuaCtx<'_>, key: &CStr, value: bool) {
    l.push_boolean(value);
    l.set_field(-2, key);
}

/// The improvement kind an `ai.improve_cost` name stands for (dbupgrade's enum: 0 area effect, 1 attack, 2 arrow
/// armour, 3 gun, 4 laser, 5 missile, 6 pierce, 7 shock, 8 flight time or power, 9 hit points, 10 leadership,
/// 11 range, 12 repair, 13 kind 13, 14 speed, 15 transport); -1 for no name
pub(crate) fn improvement_kind(name: &[u8]) -> i32 {
    match name {
        b"area_effect" => 0,
        b"attack" => 1,
        b"arrow_armor" => 2,
        b"gun_armor" => 3,
        b"laser_armor" => 4,
        b"missile_armor" => 5,
        b"pierce_armor" => 6,
        b"shock_armor" => 7,
        b"flight" => 8,
        b"hit_points" => 9,
        b"leadership" => 10,
        b"range" => 11,
        b"repair" => 12,
        b"speed" => 14,
        b"transport" => 15,
        _ => -1,
    }
}

/// `EECPUnitsPushSorted`: sorts the pairs in place (by key, then id) and pushes the first `limit` ids (negative:
/// all) as a Lua array.
#[cfg(test)]
mod improvement_kind_tests {
    use super::improvement_kind;

    #[test]
    fn the_improvement_names_are_dbupgrades_kinds() {
        // ai.improve_cost's names over dbupgrade's enum (AreaEffect, Attack, ArrowArmor, GunArmor, LaserArmor,
        // MissileArmor, PierceArmor, ShockArmor, FlightTimeOrPower, HitPoints, Leadership, Range, Repair, Kind13,
        // Speed, Transport) and no name for anything else
        let all = [
            (b"area_effect".as_slice(), 0),
            (b"attack".as_slice(), 1),
            (b"arrow_armor".as_slice(), 2),
            (b"gun_armor".as_slice(), 3),
            (b"laser_armor".as_slice(), 4),
            (b"missile_armor".as_slice(), 5),
            (b"pierce_armor".as_slice(), 6),
            (b"shock_armor".as_slice(), 7),
            (b"flight".as_slice(), 8),
            (b"hit_points".as_slice(), 9),
            (b"leadership".as_slice(), 10),
            (b"range".as_slice(), 11),
            (b"repair".as_slice(), 12),
            (b"speed".as_slice(), 14),
            (b"transport".as_slice(), 15),
            (b"kind13".as_slice(), -1),
            (b"".as_slice(), -1),
        ];
        for (name, want) in all {
            assert_eq!(improvement_kind(name), want, "{}", String::from_utf8_lossy(name));
        }
    }
}

#[cfg(test)]
pub(crate) fn push_sorted(l: LuaCtx<'_>, entries: &mut [EeAiUnitsSortEntry], limit: i32) {
    if !entries.is_empty() {
        entries.sort();
    }
    let mut n = entries.len() as i32;
    if limit >= 0 && n > limit {
        n = limit;
    }
    l.create_table(n, 0);
    for (k, e) in entries.iter().take(n.max(0) as usize).enumerate() {
        l.push_integer(e.id as i64);
        l.raw_seti(-2, k as i64 + 1);
    }
}

/// `EECPUnitsResult`: a command's result: "ok"/"refused", the reason's name, the count, the id (nil for 0) -> 4.
pub(crate) fn push_result(l: LuaCtx<'_>, reason: i32, count_id: (i32, i32)) -> i32 {
    let (count, id) = count_id;
    l.push_cstr(if reason == 0 { c"ok" } else { c"refused" });
    l.push_cstr(REASON_NAMES[reason as usize]);
    l.push_integer(count as i64);
    if id != 0 {
        l.push_integer(id as i64);
    } else {
        l.push_nil();
    }
    4
}

/// `EECPUnitsLayerArg`: the layer an optional string argument names -> 0 threat (also the default: not a string),
/// 1 lost, 2 influence, -1 unknown.
pub(crate) fn layer_arg(l: LuaCtx<'_>, index: i32) -> i32 {
    if l.type_of(index) != LUA_TSTRING {
        return 0;
    }
    match l.to_cstr(index).map_or(&b""[..], CStr::to_bytes) {
        b"threat" => 0,
        b"lost" => 1,
        b"influence" => 2,
        _ => -1,
    }
}

fn opt_flag(l: LuaCtx<'_>, table: i32, key: &CStr, out: &mut i32) {
    l.get_field(table, key);
    if !l.is_nil(-1) {
        *out = i32::from(l.to_boolean(-1));
    }
    l.pop(1);
}

/// `EECPUnitsReadFilter`: the filter table at `table` into `f` (the fields it names; the rest as they were).
pub(crate) fn read_filter<'a>(l: LuaCtx<'a>, table: i32, f: &mut EeAiUnitsFilter<'a>, by_name: fn(&CStr) -> i32) {
    if l.type_of(table) != LUA_TTABLE {
        return;
    }
    l.get_field(table, c"type");
    if l.type_of(-1) == LUA_TTABLE {
        // a list of class names (or ids): any of them; the unknown ones are left out (none known: nothing)
        let list = l.get_top();
        let length = l.raw_len(list) as i64;
        let mut k: i64 = 1;
        while k <= length && (f.type_count as usize) < MAX_TYPES {
            l.raw_geti(list, k);
            let t = class_arg(l, l.get_top(), by_name);
            l.pop(1);
            if t >= 0 {
                f.types[f.type_count as usize] = t;
                f.type_count += 1;
            }
            k += 1;
        }
        f.kind_type = -3;
    } else {
        if !l.is_nil(-1) {
            f.kind_type = class_arg(l, l.get_top(), by_name);
        }
        if !l.is_nil(-1) && f.kind_type < 0 {
            f.kind_type = -2; // an unknown name: matches nothing
        }
    }
    l.pop(1);
    f.category = opt_string(l, table, c"category");
    if let Some((x, y, r)) = opt_near(l, table) {
        f.has_near = true;
        f.x = x;
        f.y = y;
        f.r = r;
    }
    opt_flag(l, table, c"idle", &mut f.idle);
    opt_flag(l, table, c"built", &mut f.built);
    opt_flag(l, table, c"armed", &mut f.armed);
    opt_flag(l, table, c"enemy", &mut f.enemy);
    f.held = opt_string(l, table, c"held");
    f.action = opt_string(l, table, c"action");
    opt_int(l, table, c"player", &mut f.player);
    opt_int(l, table, c"limit", &mut f.limit);
    if let Some(kind) = opt_string(l, table, c"kind") {
        let name = kind.to_bytes();
        for (k, known) in [&b"food"[..], b"wood", b"stone", b"gold", b"iron"].iter().enumerate() {
            if name == *known {
                f.kind = k as i32;
            }
        }
        if f.kind < 0 {
            f.kind = 99;
        }
    }
}

#[cfg(test)]
mod tests {
    //! golden_units_lua.txt: what the scratch driver over the unmodified helpers printed (build/ai3_golden, git
    //! c265af97), replayed here on the Rust helpers over the vendored Lua (lua_host's test link).
    use super::*;
    use std::cell::RefCell;
    use std::fmt::Write;

    thread_local! {
        static OUT: RefCell<String> = const { RefCell::new(String::new()) };
        static BYTES: RefCell<usize> = const { RefCell::new(0) };
        static IDS: RefCell<Vec<i32>> = RefCell::new(vec![0; MAX_IDS]);
    }

    fn out(s: &str) {
        OUT.with(|o| o.borrow_mut().push_str(s));
    }

    fn bytes() -> usize {
        BYTES.with(|b| *b.borrow())
    }

    unsafe extern "C" fn alloc(_: *mut c_void, block: *mut c_void, old: usize, new: usize) -> *mut c_void {
        let old = if block.is_null() { 0 } else { old };
        if new == 0 {
            libc::free(block);
            BYTES.with(|b| *b.borrow_mut() -= old);
            return std::ptr::null_mut();
        }
        let p = libc::realloc(block, new);
        if !p.is_null() {
            BYTES.with(|b| {
                let mut b = b.borrow_mut();
                *b = *b - old + new;
            });
        }
        p
    }

    use std::ffi::{c_char, c_int, c_void};

    fn class_by_name(name: &CStr) -> i32 {
        match name.to_bytes() {
            b"clubman" => 3,
            b"citizen" => 1,
            b"zero" => 0,
            _ => -1,
        }
    }

    fn opt_text(s: Option<&CStr>) -> String {
        match s {
            Some(c) => c.to_string_lossy().into_owned(),
            None => "(null)".into(),
        }
    }

    fn number(v: f64) -> String {
        if v.fract() == 0.0 {
            format!("{}", v as i64)
        } else {
            format!("{v}")
        }
    }

    fn value(l: LuaCtx<'_>, i: i32) -> String {
        match l.type_of(i) {
            LUA_TNIL => "nil".into(),
            LUA_TBOOLEAN => (if l.to_boolean(i) { "true" } else { "false" }).into(),
            LUA_TNUMBER if l.is_integer(i) => l.to_integer(i).to_string(),
            LUA_TNUMBER => number(l.to_number(i)),
            LUA_TSTRING => format!("\"{}\"", opt_text(l.to_cstr(i))),
            LUA_TTABLE => {
                let mut s = String::from("{");
                let n = l.raw_len(i) as i64;
                for k in 1..=n {
                    l.raw_geti(i, k);
                    s += &value(l, l.get_top());
                    s += ",";
                    l.pop(1);
                }
                let mut keys = Vec::new();
                l.push_nil();
                while l.next(i) {
                    l.pop(1);
                    if l.type_of(-1) == LUA_TSTRING {
                        if let Some(cs) = l.to_cstr(-1) {
                            keys.push(cs.to_owned());
                        }
                    }
                }
                keys.sort();
                for k in keys {
                    l.get_field(i, &k);
                    s += &format!("{}=", k.to_string_lossy());
                    s += &value(l, l.get_top());
                    s += ",";
                    l.pop(1);
                }
                s + "}"
            }
            t => l.type_name(t).to_string_lossy().into_owned(),
        }
    }

    fn hash(v: &[i32]) -> u64 {
        let mut h: u64 = 1469598103934665603;
        for &x in v {
            h ^= x as i64 as u64;
            h = h.wrapping_mul(1099511628211);
        }
        h
    }

    unsafe extern "C-unwind" fn run_helper(l: *mut lua_State) -> c_int {
        let ctx = LuaCtx::from_raw(l);
        let h = ctx.to_integer(lua_upvalueindex(1));
        let mut s = String::new();
        match h {
            0 => {
                let (n, bad) = IDS.with(|ids| read_ids(ctx, 1, &mut ids.borrow_mut()));
                let ids: Vec<i32> = IDS.with(|ids| ids.borrow()[..n].to_vec());
                write!(s, "ids bad={bad} n={n}").unwrap();
                for x in ids.iter().take(6) {
                    write!(s, " {x}").unwrap();
                }
                write!(s, " hash={}", hash(&ids)).unwrap();
            }
            1 => {
                // printed as it goes, as the driver: a raising __index leaves the line cut
                out("optint");
                for k in [c"x", c"limit", c"near", c"player", c"food"] {
                    let mut v: i32 = -77;
                    let f = opt_int(ctx, 1, k, &mut v);
                    out(&format!(" {}={}/{v}", k.to_str().unwrap(), f as i32));
                }
            }
            2 => {
                // the driver's printf arguments, evaluated right to left (clang-cl)
                let d = opt_bool(ctx, 1, c"idle", false) as i32;
                let c = opt_bool(ctx, 1, c"idle", true) as i32;
                let b = opt_bool(ctx, 1, c"flag", false) as i32;
                let a = opt_bool(ctx, 1, c"flag", true) as i32;
                write!(s, "optbool flag={a}/{b} idle={c}/{d}").unwrap();
            }
            3 => {
                let a = opt_text(opt_string(ctx, 1, c"name"));
                let b = opt_text(opt_string(ctx, 1, c"category"));
                write!(s, "optstring name={a} category={b}").unwrap();
            }
            4 => {
                let (ok, (x, y, r)) = match opt_near(ctx, 1) {
                    Some(v) => (1, v),
                    None => (0, (-1, -1, -1)),
                };
                write!(s, "optnear {ok} {x} {y} {r}").unwrap();
            }
            5 => {
                let c = opt_amount(ctx, 1, c"x");
                let b = opt_amount(ctx, 1, c"gold");
                let a = opt_amount(ctx, 1, c"food");
                write!(s, "optamount food={a} gold={b} x={c}").unwrap();
            }
            6 => write!(s, "classarg {}", class_arg(ctx, 1, class_by_name)).unwrap(),
            7 => write!(s, "layer {}", layer_arg(ctx, 1)).unwrap(),
            _ => {
                let mut f = EeAiUnitsFilter::default();
                read_filter(ctx, 1, &mut f, class_by_name);
                write!(s, "filter type={} types={}:", f.kind_type, f.type_count).unwrap();
                for t in &f.types[..f.type_count as usize] {
                    write!(s, "{t},").unwrap();
                }
                write!(
                    s,
                    " category={} near={} {} {} {} idle={} built={} armed={} held={} action={} player={} enemy={} \
                     kind={} limit={}",
                    opt_text(f.category),
                    f.has_near as i32,
                    f.x,
                    f.y,
                    f.r,
                    f.idle,
                    f.built,
                    f.armed,
                    opt_text(f.held),
                    opt_text(f.action),
                    f.player,
                    f.enemy,
                    f.kind,
                    f.limit
                )
                .unwrap();
            }
        }
        out(&s);
        0
    }

    fn others(ctx: LuaCtx<'_>) {
        let top = ctx.get_top();
        for reason in 0..=10 {
            for id in [0, 5, -2] {
                let n = push_result(ctx, reason, (reason * 3 - 4, id));
                let mut s = format!("result {reason} {id} n={n}:");
                for k in top + 1..=ctx.get_top() {
                    s += " ";
                    s += &value(ctx, k);
                }
                out(&format!("{s} top={} bytes={}\n", ctx.get_top(), bytes()));
                ctx.set_top(top);
            }
        }
        ctx.new_table();
        set_int(ctx, c"a", 5);
        set_int(ctx, c"b", -2147483648);
        set_str(ctx, c"s", c"text");
        set_str(ctx, c"e", c"");
        set_bool(ctx, c"t", true);
        set_bool(ctx, c"f", false);
        set_int(ctx, c"a", 6);
        let v = value(ctx, ctx.get_top());
        out(&format!("set {v} top={} bytes={}\n", ctx.get_top(), bytes()));
        ctx.set_top(top);
        let mut g: u64 = 12345;
        for size in [0, 1, 2, 5, 40, 1000] {
            for limit in [-1, 0, 3, 100000] {
                let mut sorted = Vec::new();
                for _ in 0..size {
                    g = g.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
                    let key = ((g >> 33) % 7) as i64 - 3;
                    g = g.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
                    let id = ((g >> 33) % 50000) as i32 - 100;
                    sorted.push(EeAiUnitsSortEntry { key, id });
                }
                push_sorted(ctx, &mut sorted, limit);
                let n = ctx.raw_len(-1) as i64;
                let mut v = Vec::new();
                for k in 1..=n {
                    ctx.raw_geti(-1, k);
                    v.push(ctx.to_integer(-1) as i32);
                    ctx.pop(1);
                }
                out(&format!(
                    "sorted {size} {limit}: n={n} hash={} first={} top={} bytes={}\n",
                    hash(&v),
                    v.first().copied().unwrap_or(0),
                    ctx.get_top(),
                    bytes()
                ));
                ctx.set_top(top);
            }
        }
    }

    #[test]
    fn helpers_as_the_cpp() {
        let cases = include_str!("golden_units_lua_cases.lua");
        unsafe {
            let l = lua_newstate(alloc, std::ptr::null_mut(), 0x5eed_5eed);
            let ctx = LuaCtx::from_raw(l);
            luaL_requiref(l, c"_G".as_ptr(), luaopen_base, 1);
            luaL_requiref(l, c"table".as_ptr(), luaopen_table, 1);
            luaL_requiref(l, c"string".as_ptr(), luaopen_string, 1);
            luaL_requiref(l, c"math".as_ptr(), luaopen_math, 1);
            ctx.set_top(0);
            let st =
                luaL_loadbufferx(l, cases.as_ptr().cast::<c_char>(), cases.len(), c"=cases".as_ptr(), c"t".as_ptr());
            assert_eq!(st, LUA_OK);
            assert_eq!(ctx.pcall(0, 1, 0), LUA_OK);
            let all = ctx.get_top();
            let n = ctx.raw_len(all) as i64;
            for c in 1..=n {
                ctx.raw_geti(all, c);
                let v = value(ctx, ctx.get_top());
                out(&format!("case {c}: {v}\n"));
                let at = ctx.get_top();
                for h in 0..=8 {
                    ctx.push_integer(h);
                    ctx.push_cclosure(run_helper, 1);
                    ctx.push_value(at);
                    out("  ");
                    let st = ctx.pcall(1, 0, 0);
                    if st != LUA_OK {
                        out(&format!("ERROR {st} {}", opt_text(ctx.to_cstr(-1))));
                        ctx.pop(1);
                    }
                    out(&format!(" top={} bytes={}\n", ctx.get_top(), bytes()));
                }
                ctx.set_top(all);
            }
            ctx.set_top(0);
            others(ctx);
            out(&format!("end bytes={}\n", bytes()));
            lua_close(l);
        }
        let got = OUT.with(|o| o.borrow().clone());
        if std::env::var_os("EE_LUA_GOLDEN_WRITE").is_some() {
            // a declared re-baseline (another Lua version)
            let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src/ai/golden_units_lua.txt");
            std::fs::write(path, &got).unwrap();
            return;
        }
        let want = include_str!("golden_units_lua.txt");
        for (i, (g, w)) in got.lines().zip(want.lines()).enumerate() {
            assert_eq!(g, w, "line {}", i + 1);
        }
        assert_eq!(got.lines().count(), want.lines().count());
    }
}
