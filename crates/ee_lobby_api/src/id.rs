//! The spec's validated strings: [`Id`] (every server-assigned id) and [`Sha256`] (a file's content address).

use std::borrow::Cow;
use std::fmt;
use std::str::FromStr;

use serde::{Deserialize, Serialize};
use utoipa::openapi::schema::{ObjectBuilder, Schema, Type};
use utoipa::openapi::RefOr;
use utoipa::{PartialSchema, ToSchema};

use crate::validate::{is_id, is_sha256, patterns, ValidationError, Violation};

/// An opaque, server-assigned id (accounts, rooms, games): 8 to 32 of `A-Z a-z 0-9 _ -`
/// ([`patterns::ID`]). Only a valid id can be made or deserialized.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct Id(String);

impl Id {
    /// The id as text.
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl TryFrom<String> for Id {
    type Error = ValidationError;

    fn try_from(value: String) -> Result<Self, Self::Error> {
        if is_id(&value) {
            Ok(Self(value))
        } else {
            Err(ValidationError { field: "id", violation: Violation::Pattern(patterns::ID) })
        }
    }
}

impl FromStr for Id {
    type Err = ValidationError;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        Self::try_from(value.to_owned())
    }
}

impl From<Id> for String {
    fn from(id: Id) -> Self {
        id.0
    }
}

impl AsRef<str> for Id {
    fn as_ref(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for Id {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl PartialSchema for Id {
    fn schema() -> RefOr<Schema> {
        ObjectBuilder::new()
            .schema_type(Type::String)
            .description(Some("An opaque, server-assigned id."))
            .pattern(Some(patterns::ID))
            .into()
    }
}

impl ToSchema for Id {
    fn name() -> Cow<'static, str> {
        Cow::Borrowed("Id")
    }
}

/// A file's SHA-256 as 64 lowercase hex digits ([`patterns::SHA256`]): the address of a scenario or saved game on
/// the server.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct Sha256(String);

impl Sha256 {
    /// The hash as text.
    pub fn as_str(&self) -> &str {
        &self.0
    }

    /// The hash of 32 digest bytes.
    pub fn from_digest(digest: [u8; 32]) -> Self {
        Self(digest.iter().map(|b| format!("{b:02x}")).collect())
    }
}

impl TryFrom<String> for Sha256 {
    type Error = ValidationError;

    fn try_from(value: String) -> Result<Self, Self::Error> {
        if is_sha256(&value) {
            Ok(Self(value))
        } else {
            Err(ValidationError { field: "sha256", violation: Violation::Pattern(patterns::SHA256) })
        }
    }
}

impl FromStr for Sha256 {
    type Err = ValidationError;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        Self::try_from(value.to_owned())
    }
}

impl From<Sha256> for String {
    fn from(hash: Sha256) -> Self {
        hash.0
    }
}

impl fmt::Display for Sha256 {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl PartialSchema for Sha256 {
    fn schema() -> RefOr<Schema> {
        ObjectBuilder::new()
            .schema_type(Type::String)
            .description(Some("A file's SHA-256, lowercase hex (its address on the server)."))
            .pattern(Some(patterns::SHA256))
            .into()
    }
}

impl ToSchema for Sha256 {
    fn name() -> Cow<'static, str> {
        Cow::Borrowed("Sha256")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ids_round_trip_as_json_strings() {
        let id: Id = "room_0001".parse().unwrap();
        assert_eq!(serde_json::to_string(&id).unwrap(), "\"room_0001\"");
        assert_eq!(serde_json::from_str::<Id>("\"room_0001\"").unwrap(), id);
        assert_eq!(id.to_string(), "room_0001");
    }

    #[test]
    fn invalid_ids_are_refused() {
        assert!("short".parse::<Id>().is_err());
        assert!(serde_json::from_str::<Id>("\"has space!\"").is_err());
        assert!(serde_json::from_str::<Id>("12345678").is_err(), "a number is not an id");
    }

    #[test]
    fn hashes() {
        let hash = Sha256::from_digest([0xab; 32]);
        assert_eq!(hash.as_str(), "ab".repeat(32));
        assert_eq!(serde_json::from_str::<Sha256>(&format!("\"{hash}\"")).unwrap(), hash);
        assert!(serde_json::from_str::<Sha256>(&format!("\"{}\"", "AB".repeat(32))).is_err());
    }
}
