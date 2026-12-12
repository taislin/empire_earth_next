//! Account input checks shared by the Internet forms and the control replays.

/// `LobbyIsValidEmail`: an `@` after the first character, a `.` after it with text after the dot.
pub(crate) fn is_valid_email(email: &[u8]) -> bool {
    if email.is_empty() {
        return false;
    }
    let Some(at) = email.iter().skip(1).position(|&c| c == b'@').map(|p| p + 1) else {
        return false;
    };
    let Some(dot) = email[at..].iter().position(|&c| c == b'.').map(|p| p + at) else {
        return false;
    };
    email.len() > dot + 1
}

/// `IsValidBirthDate`: month 1-12, day 1-31, year 1890-1999.
pub fn is_valid_birth_date(month: i32, day: i32, year: i32) -> bool {
    !(month <= 0 || day <= 0 || year <= 1889 || month > 12 || day > 31 || year > 1999)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_email_needs_an_at_after_the_first_character_and_a_dot_with_text_after_it() {
        for (e, ok) in [
            ("a@b.c", true),
            ("@b.c", false),
            ("ab@c", false),
            ("ab@c.", false),
            ("a.b@c", false),
            ("q@w.e.r", true),
            ("", false),
            ("a@.b", true),
        ] {
            assert_eq!(is_valid_email(e.as_bytes()), ok, "{e}");
        }
    }

    #[test]
    fn birth_date_matches_the_original_forms_inclusive_ranges() {
        assert!(is_valid_birth_date(1, 1, 1890) && is_valid_birth_date(12, 31, 1999));
        assert!(!is_valid_birth_date(0, 1, 1950) && !is_valid_birth_date(13, 1, 1950));
        assert!(
            !is_valid_birth_date(1, 32, 1950) && !is_valid_birth_date(1, 1, 1889) && !is_valid_birth_date(1, 1, 2000)
        );
    }
}
