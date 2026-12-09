//! The constraints the spec puts on request bodies, as code: the limits, the patterns, and [`Validate`].
//!
//! The `#[schema(...)]` attributes repeat these numbers and patterns as literals (the derive takes no constants);
//! `tests/constraints.rs` reads them back from the derived document and compares them with the constants here.

use std::fmt;

/// The limits of the spec's strings and numbers (lengths count characters, as JSON Schema does).
pub mod limits {
    /// An id's shortest length ([`crate::Id`]).
    pub const ID_MIN: usize = 8;
    /// An id's longest length.
    pub const ID_MAX: usize = 32;
    /// An account name's shortest length.
    pub const ACCOUNT_NAME_MIN: usize = 3;
    /// An account name's longest length.
    pub const ACCOUNT_NAME_MAX: usize = 16;
    /// A password's shortest length (accounts).
    pub const PASSWORD_MIN: usize = 8;
    /// A password's longest length (accounts).
    pub const PASSWORD_MAX: usize = 128;
    /// An email address's longest length (RFC 5321's path limit).
    pub const EMAIL_MAX: usize = 254;
    /// A room's or a game's name: the longest length.
    pub const NAME_MAX: usize = 32;
    /// A room's or a game's password: the longest length.
    pub const ROOM_PASSWORD_MAX: usize = 32;
    /// A chat line's longest length.
    pub const CHAT_TEXT_MAX: usize = 256;
    /// A report's detail: the longest length.
    pub const REPORT_DETAIL_MAX: usize = 512;
    /// The user search's text: the longest length.
    pub const USER_QUERY_MAX: usize = 32;
    /// The game list's text filter: the longest length.
    pub const GAME_QUERY_MAX: usize = 32;
    /// The fewest players a game can be created for.
    pub const MAX_PLAYERS_MIN: u8 = 2;
    /// The most players a game can be created for.
    pub const MAX_PLAYERS_MAX: u8 = 8;
    /// The staging room's slots (players, computers and observers): indexes `0..SLOTS`.
    pub const SLOTS: u8 = 16;
}

/// The spec's patterns, as written in the document.
pub mod patterns {
    /// [`crate::Id`].
    pub const ID: &str = "^[A-Za-z0-9_-]{8,32}$";
    /// An account name.
    pub const ACCOUNT_NAME: &str = "^[A-Za-z0-9_ .-]+$";
    /// [`crate::Sha256`]: lowercase hex.
    pub const SHA256: &str = "^[0-9a-f]{64}$";
}

/// What is wrong with a value.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Violation {
    /// Shorter than `min` characters.
    TooShort { min: usize },
    /// Longer than `max` characters.
    TooLong { max: usize },
    /// Does not match the pattern.
    Pattern(&'static str),
    /// Outside `min..=max`.
    OutOfRange { min: i64, max: i64 },
    /// Not of the format (e.g. `email`).
    Format(&'static str),
}

/// A request field that breaks the spec's constraints; the server answers it with [`crate::ProblemCode::Invalid`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ValidationError {
    /// The field's JSON name (camelCase), e.g. `acceptTermsVersion`.
    pub field: &'static str,
    /// What is wrong with it.
    pub violation: Violation,
}

impl fmt::Display for ValidationError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let field = self.field;
        match &self.violation {
            Violation::TooShort { min } => write!(f, "{field}: shorter than {min} characters"),
            Violation::TooLong { max } => write!(f, "{field}: longer than {max} characters"),
            Violation::Pattern(pattern) => write!(f, "{field}: does not match {pattern}"),
            Violation::OutOfRange { min, max } => write!(f, "{field}: not in {min}..={max}"),
            Violation::Format(format) => write!(f, "{field}: not a valid {format}"),
        }
    }
}

impl std::error::Error for ValidationError {}

/// A request body checked against the spec's constraints (the server's first step for every body).
pub trait Validate {
    /// The first constraint the value breaks, if any.
    fn validate(&self) -> Result<(), ValidationError>;
}

fn fail(field: &'static str, violation: Violation) -> Result<(), ValidationError> {
    Err(ValidationError { field, violation })
}

/// `value` has `min..=max` characters.
pub fn check_length(field: &'static str, value: &str, min: usize, max: usize) -> Result<(), ValidationError> {
    let length = value.chars().count();
    if length < min {
        return fail(field, Violation::TooShort { min });
    }
    if length > max {
        return fail(field, Violation::TooLong { max });
    }
    Ok(())
}

/// `value` is in `min..=max`.
pub fn check_range<T: Into<i64> + Copy>(field: &'static str, value: T, min: T, max: T) -> Result<(), ValidationError> {
    let (value, min, max) = (value.into(), min.into(), max.into());
    if (min..=max).contains(&value) {
        Ok(())
    } else {
        fail(field, Violation::OutOfRange { min, max })
    }
}

/// [`patterns::ID`]: 8 to 32 of `A-Z a-z 0-9 _ -`.
pub fn is_id(value: &str) -> bool {
    (limits::ID_MIN..=limits::ID_MAX).contains(&value.len())
        && value.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
}

/// [`patterns::SHA256`]: 64 lowercase hex digits.
pub fn is_sha256(value: &str) -> bool {
    value.len() == 64 && value.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
}

/// An account name: [`patterns::ACCOUNT_NAME`] and its length limits.
pub fn check_account_name(field: &'static str, value: &str) -> Result<(), ValidationError> {
    check_length(field, value, limits::ACCOUNT_NAME_MIN, limits::ACCOUNT_NAME_MAX)?;
    if value.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b' ' | b'.' | b'-')) {
        Ok(())
    } else {
        fail(field, Violation::Pattern(patterns::ACCOUNT_NAME))
    }
}

/// An account password's length limits.
pub fn check_password(field: &'static str, value: &str) -> Result<(), ValidationError> {
    check_length(field, value, limits::PASSWORD_MIN, limits::PASSWORD_MAX)
}

/// An email address, loosely (`format: email`): one `@` with text on both sides, a dot in the domain, no blanks or
/// control characters, at most [`limits::EMAIL_MAX`] characters. The mail itself is the real check.
pub fn check_email(field: &'static str, value: &str) -> Result<(), ValidationError> {
    check_length(field, value, 3, limits::EMAIL_MAX)?;
    let valid = match value.split_once('@') {
        Some((local, domain)) => {
            !local.is_empty()
                && !domain.is_empty()
                && !domain.contains('@')
                && domain.contains('.')
                && !domain.starts_with('.')
                && !domain.ends_with('.')
                && !value.chars().any(|c| c.is_whitespace() || c.is_control())
        }
        None => false,
    };
    if valid {
        Ok(())
    } else {
        fail(field, Violation::Format("email"))
    }
}

/// An optional string's longest length.
pub fn check_optional_max(field: &'static str, value: Option<&str>, max: usize) -> Result<(), ValidationError> {
    value.map_or(Ok(()), |value| check_length(field, value, 0, max))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lengths_count_characters() {
        assert_eq!(check_length("f", "abc", 3, 3), Ok(()));
        assert_eq!(check_length("f", "ééé", 3, 3), Ok(()), "three characters, six bytes");
        assert_eq!(check_length("f", "ab", 3, 5).unwrap_err().violation, Violation::TooShort { min: 3 });
        assert_eq!(check_length("f", "abcdef", 3, 5).unwrap_err().violation, Violation::TooLong { max: 5 });
    }

    #[test]
    fn ranges() {
        assert_eq!(check_range("n", 2u8, 2, 8), Ok(()));
        assert_eq!(check_range("n", 8u8, 2, 8), Ok(()));
        assert_eq!(check_range("n", 9u8, 2, 8).unwrap_err().violation, Violation::OutOfRange { min: 2, max: 8 });
        assert!(check_range("n", 1u8, 2, 8).is_err());
    }

    #[test]
    fn ids() {
        assert!(is_id("abcdEFGH"));
        assert!(is_id("a_b-c_d-0123456789"));
        assert!(is_id(&"x".repeat(32)));
        assert!(!is_id("short"));
        assert!(!is_id(&"x".repeat(33)));
        assert!(!is_id("has space"));
        assert!(!is_id("dots.are.not.ok"));
        assert!(!is_id("ünïcödé1"));
    }

    #[test]
    fn hashes() {
        assert!(is_sha256(&"0123456789abcdef".repeat(4)));
        assert!(!is_sha256(&"0123456789ABCDEF".repeat(4)), "lowercase only");
        assert!(!is_sha256(&"0".repeat(63)));
        assert!(!is_sha256(&"g".repeat(64)));
    }

    #[test]
    fn account_names() {
        assert_eq!(check_account_name("name", "Max_1 .-"), Ok(()));
        assert_eq!(check_account_name("name", "ab").unwrap_err().violation, Violation::TooShort { min: 3 });
        assert_eq!(check_account_name("name", &"a".repeat(17)).unwrap_err().violation, Violation::TooLong { max: 16 });
        assert_eq!(
            check_account_name("name", "max!").unwrap_err().violation,
            Violation::Pattern(patterns::ACCOUNT_NAME)
        );
        assert!(check_account_name("name", "naïve").is_err());
    }

    #[test]
    fn emails() {
        assert_eq!(check_email("email", "someone@example.org"), Ok(()));
        for bad in ["someone", "@example.org", "someone@", "a@b@c.org", "a@nodot", "a b@example.org", "a@.org"] {
            assert_eq!(check_email("email", bad).unwrap_err().violation, Violation::Format("email"), "{bad}");
        }
    }

    #[test]
    fn messages_name_the_field() {
        let error = check_password("newPassword", "short").unwrap_err();
        assert_eq!(error.to_string(), "newPassword: shorter than 8 characters");
    }
}
