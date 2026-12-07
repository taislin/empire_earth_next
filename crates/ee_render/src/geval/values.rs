//! The value types' file codecs (`GETransformation`, `GE3DPoint`, `GEOrientation`, `GERectangle`, `GEColor`) and
//! `GEViewport` copy.

use std::ffi::c_void;

use crate::geval::io::{CppFileIo, FieldIo, OK};
use crate::geval::viewport::GeViewport;
use ee_base::fs::CppFile;
use ee_base::math::types::{Ge3DPoint, GeOrientation, GeRectangle, GeTransformation};

/// `Load(FSFile&)` (`write` false) or `Save(FSFile&)`: the sixteen elements row by row through the file's own
/// float reads or writes, stopping at the first error (a load leaves the elements read so far).
pub(crate) fn t_io(t: &mut GeTransformation, io: &mut impl FieldIo, write: bool) -> i32 {
    let mut result = OK;
    'rows: for row in t.m.iter_mut() {
        for element in row.iter_mut() {
            result = if write { io.write_f32(*element) } else { io.read_f32(element) };
            if result != OK {
                break 'rows;
            }
        }
    }
    result
}

/// `GETransformation::Load(FSFile&)` over a C++ file ([`t_io`]).
pub fn ee_ge_t_load(t: &mut GeTransformation, file: *mut c_void) -> i32 {
    t_io(t, &mut CppFileIo(ee_base::fs::CppFile(file)), false)
}

/// `GETransformation::Save(FSFile&)` over a C++ file ([`t_io`]).
pub fn ee_ge_t_save(t: &GeTransformation, file: *mut c_void) -> i32 {
    let mut copy = *t;
    t_io(&mut copy, &mut CppFileIo(ee_base::fs::CppFile(file)), true)
}

/// `kErrorNotOpen`.
const NOT_OPEN: i32 = 4;

/// The value types' file codecs (`GE3DPoint`, `GEOrientation`, `GERectangle`, `GEColor` `Load`/`Save`): the fields in
/// the order given through the file's own float reads or writes, stopping at the first error. `open` is the file's
/// `GetIsOpen()` (false: `kErrorNotOpen` with no access), or -1 for the codecs that do not ask (`GEColor`). `restore`:
/// the position is read first (its error returned as is) and set back after a failed field.
pub(crate) fn fields_io(fields: &mut [&mut f32], io: &mut impl FieldIo, open: i32, write: bool, restore: bool) -> i32 {
    if open == 0 {
        return NOT_OPEN;
    }
    let mut position: i32 = 0;
    if restore {
        let result = io.get_position(&mut position);
        if result != OK {
            return result;
        }
    }
    let mut result = OK;
    for field in fields.iter_mut() {
        result = if write { io.write_f32(**field) } else { io.read_f32(field) };
        if result != OK {
            break;
        }
    }
    if restore && result != OK {
        io.set_position(position);
    }
    result
}

/// [`fields_io`] over an `FSFile*`, asking `GetIsOpen()` first when `ask_open`, with no position to restore.
fn file_fields_io(fields: &mut [&mut f32], file: *mut c_void, ask_open: bool, write: bool) -> i32 {
    let open = if ask_open { i32::from(CppFile(file).is_open()) } else { -1 };
    fields_io(fields, &mut CppFileIo(ee_base::fs::CppFile(file)), open, write, false)
}

/// `GE3DPoint::Load(F&)`: x, y, z; `kErrorNotOpen` when the file is not open ([`fields_io`]).
pub fn ee_ge_3d_point_load(v: &mut Ge3DPoint, file: *mut c_void) -> i32 {
    file_fields_io(&mut [&mut v.x, &mut v.y, &mut v.z], file, true, false)
}

/// `GE3DPoint::Save(F&)`: as the load.
pub fn ee_ge_3d_point_save(value: &Ge3DPoint, file: *mut c_void) -> i32 {
    let mut v = *value;
    file_fields_io(&mut [&mut v.x, &mut v.y, &mut v.z], file, true, true)
}

/// `GEOrientation::Load(F&)`: yaw, pitch, roll; `kErrorNotOpen` when the file is not open ([`fields_io`]).
pub fn ee_ge_orientation_load(v: &mut GeOrientation, file: *mut c_void) -> i32 {
    file_fields_io(&mut [&mut v.yaw, &mut v.pitch, &mut v.roll], file, true, false)
}

/// `GEOrientation::Save(F&)`: as the load.
pub fn ee_ge_orientation_save(value: &GeOrientation, file: *mut c_void) -> i32 {
    let mut v = *value;
    file_fields_io(&mut [&mut v.yaw, &mut v.pitch, &mut v.roll], file, true, true)
}

/// `GERectangle::Load(F&)`: left, top, right, bottom; `kErrorNotOpen` when the file is not open ([`fields_io`]).
pub fn ee_ge_rect_load(v: &mut GeRectangle, file: *mut c_void) -> i32 {
    file_fields_io(&mut [&mut v.left, &mut v.top, &mut v.right, &mut v.bottom], file, true, false)
}

/// `GERectangle::Save(F&)`: as the load.
pub fn ee_ge_rect_save(value: &GeRectangle, file: *mut c_void) -> i32 {
    let mut v = *value;
    file_fields_io(&mut [&mut v.left, &mut v.top, &mut v.right, &mut v.bottom], file, true, true)
}

/// `GEColor::Load(F&)`: red, green, blue (it does not ask whether the file is open) ([`fields_io`]).
pub fn ee_ge_color_load(value: &mut [f32; 3], file: *mut c_void) -> i32 {
    let [r, g, b] = value;
    file_fields_io(&mut [r, g, b], file, false, false)
}

/// `GEColor::Save(F&)`: as the load.
pub fn ee_ge_color_save(value: &[f32; 3], file: *mut c_void) -> i32 {
    let [mut r, mut g, mut b] = *value;
    file_fields_io(&mut [&mut r, &mut g, &mut b], file, false, true)
}

/// `GEViewport::operator=`: every field.
pub fn ee_ge_viewport_copy(out: &mut GeViewport, v: &GeViewport) {
    *out = *v;
}

#[cfg(test)]
#[path = "values_tests.rs"]
mod tests;
