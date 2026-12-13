//! C runtime state shared by the game UI and the WON lobby. Keep these calls on
//! the calling thread: the Windows CRT random stream is thread-local, whereas
//! glibc shares its stream across the process.

use std::ffi::{CStr, CString};

/// Seed at the original UI operation. Settings may draw several times before
/// the next seed, while a lobby start sends its first draw in the loading record.
pub(crate) fn seed_ui_random_from_clock() {
    let seed = ee_base::time::ee_time_get();
    // SAFETY: srand accepts every unsigned seed. The UI invokes this and the
    // matching draws in order on its own thread.
    unsafe { libc::srand(seed) }
}

/// Consume exactly one native draw, preserving the target's RAND_MAX.
pub(crate) fn ui_random() -> u32 {
    // SAFETY: rand takes no pointers and returns a nonnegative C int. Use the
    // runtime's own state, including its default sequence before the first seed.
    unsafe { libc::rand() as u32 }
}

/// Called only by the UI's startup locale operation. A failed category change
/// leaves that category untouched and must not prevent the later overrides.
pub(crate) fn set_startup_locale(language: &[u8]) {
    apply_locale(language, |category, name| {
        // SAFETY: startup supplies a platform category and a live C string.
        // Locale changes must not race other locale operations. Discard the
        // result immediately because the next setlocale may invalidate it.
        unsafe {
            libc::setlocale(category, name.as_ptr());
        }
    });
}

fn apply_locale(language: &[u8], mut set: impl FnMut(libc::c_int, &CStr)) {
    // Preserve the original narrow bytes up to the first NUL. An empty name
    // asks the runtime to use the environment, unlike a null query pointer.
    let prefix = language.split(|&b| b == 0).next().unwrap_or_default();
    let name = CString::new(prefix).expect("locale prefix contains no NUL");
    set(libc::LC_ALL, &name);
    set(libc::LC_NUMERIC, c"English");
    set(libc::LC_CTYPE, c"C");
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn locale_preserves_narrow_names_and_applies_overrides_last() {
        for (input, expected) in
            [(b"French\0unused".as_slice(), b"French".as_slice()), (b"\xff", b"\xff"), (b"", b""), (b"\0French", b"")]
        {
            let mut calls = Vec::new();
            apply_locale(input, |category, name| calls.push((category, name.to_bytes().to_vec())));
            assert_eq!(
                calls,
                [
                    (libc::LC_ALL, expected.to_vec()),
                    (libc::LC_NUMERIC, b"English".to_vec()),
                    (libc::LC_CTYPE, b"C".to_vec()),
                ]
            );
        }
    }

    #[test]
    fn ui_random_replays_the_native_sequence_in_a_child() {
        // Both the locale and the generator may be process-wide.
        const CHILD: &str = "EE_GAME_NATIVE_RUNTIME_TEST_CHILD";
        if std::env::var_os(CHILD).is_none() {
            let output = std::process::Command::new(std::env::current_exe().unwrap())
                .args(["ui_random_replays_the_native_sequence_in_a_child", "--nocapture"])
                .env(CHILD, "1")
                .output()
                .unwrap();
            assert!(output.status.success(), "{output:?}");
            assert!(String::from_utf8_lossy(&output.stdout).contains("native draws checked"));
            return;
        }

        set_startup_locale(b"C\0ignored");
        let draws = || {
            seed_ui_random_from_clock();
            std::array::from_fn::<_, 4, _>(|_| ui_random())
        };
        ee_base::time::ee_time_pin(1234);
        let sequence = draws();
        assert_eq!(draws(), sequence);
        #[cfg(all(target_os = "linux", target_env = "gnu"))]
        assert_eq!(sequence, [479142414, 465566339, 961126155, 1057886067]);
        #[cfg(windows)]
        assert_eq!(sequence, [4068, 213, 12761, 8758]);
        ee_base::time::ee_time_pin(1);
        assert_ne!(draws(), sequence);
        ee_base::time::ee_time_pin(-1);
        println!("native draws checked");
    }
}
