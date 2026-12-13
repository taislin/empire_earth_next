//! Main form persistence.

// the forwards are the FFI module's (absent from a test binary)
#![cfg_attr(test, allow(dead_code))]

use crate::screens::game_cpp::Cpp;

/// `EEUIFMainGame::Load(major, minor, file)`: the information and civilization builder blinking flags, from saved
/// games of version 1.210 on (`major > 1 || (major == 0 && minor >= 0xd2)`, the original's test), each read only
/// after the last succeeded.
pub(crate) fn main_load<C: Cpp + ?Sized>(
    c: &mut C,
    info: &mut bool,
    button: &mut bool,
    major: u32,
    minor: u32,
    file: usize,
) -> i64 {
    let mut result = 0;
    if major > 1 || (major == 0 && minor >= 0xd2) {
        result = c.mff_read_bool(file, info);
        if result == 0 {
            result = c.mff_read_bool(file, button);
        }
    }
    result
}

/// `EEUIFMainGame::Save(file)`: the two flags, the second only after the first was written.
pub(crate) fn main_save<C: Cpp + ?Sized>(c: &mut C, info: bool, button: bool, file: usize) -> i64 {
    let mut result = c.mff_write_bool(file, info);
    if result == 0 {
        result = c.mff_write_bool(file, button);
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::screens::game_cpp::Fake;

    #[test]
    fn the_main_form_flags_load_and_save() {
        let mut fake = Fake::default();
        let (mut info, mut button) = (false, true);
        assert_eq!(main_load(&mut fake, &mut info, &mut button, 0, 0xd1, 9), 0);
        assert_eq!(fake.calls(), "");
        assert_eq!((info, button), (false, true));
        fake.answer("mff_read_bool", &[0, 0, 5]);
        fake.out("mff_read_bool", 1).out("mff_read_bool", 0);
        assert_eq!(main_load(&mut fake, &mut info, &mut button, 0, 0xd2, 9), 0);
        assert_eq!((info, button), (true, false));
        assert_eq!(main_load(&mut fake, &mut info, &mut button, 2, 0, 9), 5);
        assert_eq!((info, button), (true, false));
        assert_eq!(fake.calls(), "mff_read_bool(9, false)\nmff_read_bool(9, true)\nmff_read_bool(9, true)");
        let mut fake = Fake::default();
        fake.answer("mff_write_bool", &[3]);
        assert_eq!(main_save(&mut fake, true, false, 9), 3);
        assert_eq!(main_save(&mut fake, true, false, 9), 0);
        assert_eq!(fake.calls(), "mff_write_bool(9, true)\nmff_write_bool(9, true)\nmff_write_bool(9, false)");
    }
}
