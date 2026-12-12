//! The terrain tab's sorted database rows, canvas creation and paint operations.
use crate::screens::editor_terrain::*;

pub const EE_SCREENS_SETNX_TT_COUNT: u32 = 0;
pub const EE_SCREENS_SETNX_TT_IN_EDITOR: u32 = 1;
pub const EE_SCREENS_SETNX_TT_GET: u32 = 2;
pub const EE_SCREENS_SETNX_T_CLEAR: u32 = 3;
pub const EE_SCREENS_SETNX_T_COUNT: u32 = 4;
pub const EE_SCREENS_SETNX_T_IN_EDITOR: u32 = 5;
pub const EE_SCREENS_SETNX_T_PUSH: u32 = 6;
pub const EE_SCREENS_SETNX_T_SIZE: u32 = 7;
pub const EE_SCREENS_SETNX_T_SORT: u32 = 8;
pub const EE_SCREENS_SETNX_T_AT: u32 = 9;
pub const EE_SCREENS_SETNX_T_ID: u32 = 10;
pub const EE_SCREENS_SETNX_T_COLOR_TYPE: u32 = 11;
pub const EE_SCREENS_SETNX_STRING: u32 = 16;
pub const EE_SCREENS_SETNX_POST_408: u32 = 68;
pub const EE_SCREENS_SETNX_POST_409: u32 = 69;
pub const EE_SCREENS_SETNX_TEXT: u32 = 4008;

/// The load thread's terrain post that is 0x408 (the other 0x409).
const POST_408: i32 = 0x408;

/// One statement: `x(op, p, i, f)` with p the three handles; the answer, i and f as the C++ leaves them.
pub type Setnx<'a> = dyn FnMut(u32, [usize; 3], &mut [i32; 4], &mut [f32; 4]) -> i32 + 'a;

/// A statement on operands p0, p1, p2 with integers a and floats g.
fn raw(x: &mut Setnx, op: u32, p: [usize; 3], a: [i32; 4], g: [f32; 4]) -> i32 {
    let (mut a, mut g) = (a, g);
    x(op, p, &mut a, &mut g)
}

/// A statement on p1 (p2) with one integer.
fn on(x: &mut Setnx, op: u32, p1: usize, p2: usize, v: i32) -> i32 {
    raw(x, op, [0, p1, p2], [v, 0, 0, 0], [0.0; 4])
}

/// A making statement: the object the C++ writes into the out slot p0.
fn mk(x: &mut Setnx, op: u32, p1: usize, p2: usize, a: [i32; 4], g: [f32; 4]) -> usize {
    let mut out: usize = 0;
    raw(x, op, [&mut out as *mut usize as usize, p1, p2], a, g);
    out
}

/// The op's out array's entry `k`.
///
/// # Safety
/// `p0` is an array of at least `k + 1` pointers.
unsafe fn put(p0: usize, k: usize, v: usize) {
    unsafe { *(p0 as *mut usize).add(k) = v };
}

/// The terrain names' order (`EESETerrainNameLess`, 0x1aee71): string `first` before string `second`, compared
/// without case (`PlatMbsICmp`).
pub fn terrain_less(x: &mut Setnx, first: i32, second: i32) -> bool {
    let mut text = |id: i32| -> Vec<u8> {
        on(x, EE_SCREENS_SETNX_STRING, 0, 0, id);
        let bytes = mk(x, EE_SCREENS_SETNX_TEXT, 0, 0, [0; 4], [0.0; 4]);
        if bytes == 0 {
            return vec![0];
        }
        // SAFETY: the host's text, NUL-terminated, lives until the next string
        let mut v =
            unsafe { core::ffi::CStr::from_ptr(bytes as *const core::ffi::c_char) }.to_bytes_with_nul().to_vec();
        v.shrink_to_fit();
        v
    };
    let (a, b) = (text(first), text(second));
    // SAFETY: both NUL-terminated
    unsafe { ee_base::plat_core::string::PlatMbsICmp(a.as_ptr(), b.as_ptr()) < 0 }
}

/// The op composed, or `None` for the C++ host's.
///
/// # Safety
/// `p` are the op's handles as `ee_screenscpp_setn` takes them (its out slots and arrays live).
pub unsafe fn compose(x: &mut Setnx, op: u32, p: [usize; 3], i: &mut [i32; 4], _f: &mut [f32; 4]) -> Option<i32> {
    let z = [0.0f32; 4];
    Some(match op {
        EE_SCREENS_SETN_OP_TABLES => {
            let out = p[0];
            let cap = i[1] as u32;
            if i[0] == 0 {
                let mut count: u32 = 0;
                let n = on(x, EE_SCREENS_SETNX_TT_COUNT, 0, 0, 0) as u32;
                for k in 0..n {
                    if on(x, EE_SCREENS_SETNX_TT_IN_EDITOR, 0, 0, k as i32) == 0 {
                        continue;
                    }
                    if out != 0 && count < cap {
                        let t = mk(x, EE_SCREENS_SETNX_TT_GET, 0, 0, [k as i32, 0, 0, 0], z);
                        // SAFETY: p0 the caller's array of i1 entries
                        unsafe { put(out, count as usize, t) };
                    }
                    count += 1;
                }
                return Some(count as i32);
            }
            on(x, EE_SCREENS_SETNX_T_CLEAR, 0, 0, 0);
            let n = on(x, EE_SCREENS_SETNX_T_COUNT, 0, 0, 0) as u32;
            for k in 0..n {
                if on(x, EE_SCREENS_SETNX_T_IN_EDITOR, 0, 0, k as i32) != 0 {
                    on(x, EE_SCREENS_SETNX_T_PUSH, 0, 0, k as i32);
                }
            }
            if out == 0 {
                return Some(on(x, EE_SCREENS_SETNX_T_SIZE, 0, 0, 0));
            }
            on(x, EE_SCREENS_SETNX_T_SORT, 0, 0, 0);
            let size = on(x, EE_SCREENS_SETNX_T_SIZE, 0, 0, 0);
            let mut k: u32 = 0;
            while k < size as u32 && k < cap {
                let t = mk(x, EE_SCREENS_SETNX_T_AT, 0, 0, [k as i32, 0, 0, 0], z);
                // SAFETY: p0 the caller's array of i1 entries
                unsafe { put(out, k as usize, t) };
                k += 1;
            }
            size
        }
        EE_SCREENS_SETN_OP_TERRAIN => {
            let t = p[0];
            i[0] = on(x, EE_SCREENS_SETNX_T_ID, t, 0, 0);
            i[1] = on(x, EE_SCREENS_SETNX_T_COLOR_TYPE, t, 0, 0);
            0
        }
        EE_SCREENS_SETN_OP_POST => {
            let s = if i[0] == POST_408 { EE_SCREENS_SETNX_POST_408 } else { EE_SCREENS_SETNX_POST_409 };
            on(x, s, p[0], 0, i[1]);
            0
        }
        _ => return None,
    })
}

#[cfg(test)]
#[path = "editor_setnx_tests.rs"]
mod tests;
