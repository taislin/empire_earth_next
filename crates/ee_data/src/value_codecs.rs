//! Save/load codecs for the engine's math value types (`GETransformation`, `GE3DPoint`, `GEOrientation`,
//! `GERectangle`, `GEColor`) over `FieldIo` / `CppFile`.

use ee_base::fs::field_io::{CppFileIo, FieldIo, OK};
use ee_base::fs::CppFile;
use ee_base::math::types::{Ge3DPoint, GeOrientation, GeRectangle, GeTransformation};

/// `Load(FSFile&)` (`write` false) or `Save(FSFile&)`: the sixteen elements row by row through the file's own
/// float reads or writes, stopping at the first error (a load leaves the elements read so far).
pub fn transform_io(t: &mut GeTransformation, io: &mut impl FieldIo, write: bool) -> i32 {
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

/// `GETransformation::Load(FSFile&)` over a C++ file ([`transform_io`]).
pub fn transform_load(t: &mut GeTransformation, file: CppFile) -> i32 {
    transform_io(t, &mut CppFileIo(file), false)
}

/// `GETransformation::Save(FSFile&)` over a C++ file ([`transform_io`]).
pub fn transform_save(t: &GeTransformation, file: CppFile) -> i32 {
    let mut copy = *t;
    transform_io(&mut copy, &mut CppFileIo(file), true)
}

/// `kErrorNotOpen`.
const NOT_OPEN: i32 = 4;

/// The value types' file codecs (`GE3DPoint`, `GEOrientation`, `GERectangle`, `GEColor` `Load`/`Save`): the fields in
/// the order given through the file's own float reads or writes, stopping at the first error. `open` is the file's
/// `GetIsOpen()` (false: `kErrorNotOpen` with no access), or -1 for the codecs that do not ask (`GEColor`). `restore`:
/// the position is read first (its error returned as is) and set back after a failed field.
pub fn fields_io(fields: &mut [&mut f32], io: &mut impl FieldIo, open: i32, write: bool, restore: bool) -> i32 {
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
fn file_fields_io(fields: &mut [&mut f32], file: CppFile, ask_open: bool, write: bool) -> i32 {
    let open = if ask_open { i32::from(file.is_open()) } else { -1 };
    fields_io(fields, &mut CppFileIo(file), open, write, false)
}

/// `GE3DPoint::Load(F&)`: x, y, z; `kErrorNotOpen` when the file is not open ([`fields_io`]).
pub fn point_3d_load(v: &mut Ge3DPoint, file: CppFile) -> i32 {
    file_fields_io(&mut [&mut v.x, &mut v.y, &mut v.z], file, true, false)
}

/// `GE3DPoint::Save(F&)`: as the load.
pub fn point_3d_save(value: &Ge3DPoint, file: CppFile) -> i32 {
    let mut v = *value;
    file_fields_io(&mut [&mut v.x, &mut v.y, &mut v.z], file, true, true)
}

/// `GEOrientation::Load(F&)`: yaw, pitch, roll; `kErrorNotOpen` when the file is not open ([`fields_io`]).
pub fn orientation_load(v: &mut GeOrientation, file: CppFile) -> i32 {
    file_fields_io(&mut [&mut v.yaw, &mut v.pitch, &mut v.roll], file, true, false)
}

/// `GEOrientation::Save(F&)`: as the load.
pub fn orientation_save(value: &GeOrientation, file: CppFile) -> i32 {
    let mut v = *value;
    file_fields_io(&mut [&mut v.yaw, &mut v.pitch, &mut v.roll], file, true, true)
}

/// `GERectangle::Load(F&)`: left, top, right, bottom; `kErrorNotOpen` when the file is not open ([`fields_io`]).
pub fn rect_load(v: &mut GeRectangle, file: CppFile) -> i32 {
    file_fields_io(&mut [&mut v.left, &mut v.top, &mut v.right, &mut v.bottom], file, true, false)
}

/// `GERectangle::Save(F&)`: as the load.
pub fn rect_save(value: &GeRectangle, file: CppFile) -> i32 {
    let mut v = *value;
    file_fields_io(&mut [&mut v.left, &mut v.top, &mut v.right, &mut v.bottom], file, true, true)
}

/// `GEColor::Load(F&)`: red, green, blue (it does not ask whether the file is open) ([`fields_io`]).
pub fn color_load(value: &mut [f32; 3], file: CppFile) -> i32 {
    let [r, g, b] = value;
    file_fields_io(&mut [r, g, b], file, false, false)
}

/// `GEColor::Save(F&)`: as the load.
pub fn color_save(value: &[f32; 3], file: CppFile) -> i32 {
    let [mut r, mut g, mut b] = *value;
    file_fields_io(&mut [&mut r, &mut g, &mut b], file, false, true)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Default)]
    struct MemIo {
        floats: Vec<f32>,
        cursor: usize,
        fail_at: Option<usize>,
        pos: i32,
    }

    impl FieldIo for MemIo {
        fn read_u8(&mut self, _: &mut u8) -> i32 {
            unreachable!()
        }
        fn read_u16(&mut self, _: &mut u16) -> i32 {
            unreachable!()
        }
        fn read_u32(&mut self, _: &mut u32) -> i32 {
            unreachable!()
        }
        fn write_u8(&mut self, _: u8) -> i32 {
            unreachable!()
        }
        fn write_u16(&mut self, _: u16) -> i32 {
            unreachable!()
        }
        fn write_u32(&mut self, _: u32) -> i32 {
            unreachable!()
        }
        fn read_bytes(&mut self, _: &mut [u8], _: &mut u32) -> i32 {
            unreachable!()
        }
        fn write_bytes(&mut self, _: &[u8], _: &mut u32) -> i32 {
            unreachable!()
        }
        fn read_f32(&mut self, out: &mut f32) -> i32 {
            if self.fail_at == Some(self.cursor) {
                return 9;
            }
            *out = self.floats[self.cursor];
            self.cursor += 1;
            OK
        }
        fn write_f32(&mut self, value: f32) -> i32 {
            if self.fail_at == Some(self.floats.len()) {
                return 7;
            }
            self.floats.push(value);
            OK
        }
        fn get_position(&mut self, out: &mut i32) -> i32 {
            *out = self.pos;
            OK
        }
        fn set_position(&mut self, position: i32) -> i32 {
            self.pos = position;
            OK
        }
    }

    #[test]
    fn transform_io_round_trip() {
        let mut t = GeTransformation::IDENTITY;
        t.m[0][3] = 42.5;
        t.m[2][1] = -3.25;
        let mut io = MemIo::default();
        assert_eq!(transform_io(&mut t, &mut io, true), OK);
        assert_eq!(io.floats.len(), 16);
        let mut loaded = GeTransformation::default();
        assert_eq!(transform_io(&mut loaded, &mut io, false), OK);
        assert_eq!(loaded.m, t.m);
    }

    #[test]
    fn fields_io_handles_not_open_and_restore() {
        let mut io = MemIo { floats: vec![1.0, 2.0, 3.0], fail_at: Some(1), pos: 55, ..Default::default() };
        let (mut a, mut b) = (0.0f32, 0.0f32);
        assert_eq!(fields_io(&mut [&mut a, &mut b], &mut io, 0, false, false), NOT_OPEN);
        assert_eq!(fields_io(&mut [&mut a, &mut b], &mut io, 1, false, true), 9);
        assert_eq!(a, 1.0);
        assert_eq!(io.pos, 55);
    }
}
