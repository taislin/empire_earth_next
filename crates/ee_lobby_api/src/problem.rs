//! Errors: RFC 9457 problem details with a stable [`ProblemCode`] the client maps to a translated message.

use serde::{Deserialize, Serialize};
use utoipa::openapi::response::{Response, ResponseBuilder};
use utoipa::openapi::{Content, Ref, RefOr};
use utoipa::{ToResponse, ToSchema};

/// The stable code of a refusal; the client maps it to a translated message (the lobby string tables).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum ProblemCode {
    BadCredentials,
    NameTaken,
    WeakPassword,
    TermsNotAccepted,
    ClientTooOld,
    Unauthorized,
    Forbidden,
    NotFound,
    WrongPassword,
    Banned,
    GameFull,
    GameStarted,
    IdentityMismatch,
    NotReady,
    FilesMissing,
    TooLarge,
    RateLimited,
    Invalid,
}

impl ProblemCode {
    /// Every code, in the spec's order.
    pub const ALL: [ProblemCode; 18] = [
        Self::BadCredentials,
        Self::NameTaken,
        Self::WeakPassword,
        Self::TermsNotAccepted,
        Self::ClientTooOld,
        Self::Unauthorized,
        Self::Forbidden,
        Self::NotFound,
        Self::WrongPassword,
        Self::Banned,
        Self::GameFull,
        Self::GameStarted,
        Self::IdentityMismatch,
        Self::NotReady,
        Self::FilesMissing,
        Self::TooLarge,
        Self::RateLimited,
        Self::Invalid,
    ];

    /// The HTTP status the server answers this code with.
    pub fn status(self) -> u16 {
        match self {
            Self::BadCredentials | Self::Unauthorized => 401,
            Self::Forbidden | Self::WrongPassword | Self::Banned | Self::IdentityMismatch => 403,
            Self::NotFound => 404,
            Self::NameTaken | Self::GameFull | Self::GameStarted | Self::NotReady | Self::FilesMissing => 409,
            Self::TooLarge => 413,
            Self::WeakPassword | Self::TermsNotAccepted | Self::Invalid => 422,
            Self::ClientTooOld => 426,
            Self::RateLimited => 429,
        }
    }

    /// The code as the JSON text (`bad_credentials`).
    pub fn as_str(self) -> &'static str {
        match self {
            Self::BadCredentials => "bad_credentials",
            Self::NameTaken => "name_taken",
            Self::WeakPassword => "weak_password",
            Self::TermsNotAccepted => "terms_not_accepted",
            Self::ClientTooOld => "client_too_old",
            Self::Unauthorized => "unauthorized",
            Self::Forbidden => "forbidden",
            Self::NotFound => "not_found",
            Self::WrongPassword => "wrong_password",
            Self::Banned => "banned",
            Self::GameFull => "game_full",
            Self::GameStarted => "game_started",
            Self::IdentityMismatch => "identity_mismatch",
            Self::NotReady => "not_ready",
            Self::FilesMissing => "files_missing",
            Self::TooLarge => "too_large",
            Self::RateLimited => "rate_limited",
            Self::Invalid => "invalid",
        }
    }

    /// A short English title (the problem's `title`; the client shows its own translated text).
    pub fn title(self) -> &'static str {
        match self {
            Self::BadCredentials => "Wrong name or password",
            Self::NameTaken => "The name is taken",
            Self::WeakPassword => "The password is too weak",
            Self::TermsNotAccepted => "The terms of use are not accepted",
            Self::ClientTooOld => "The game is too old for this server",
            Self::Unauthorized => "Not signed in",
            Self::Forbidden => "Not allowed",
            Self::NotFound => "Not found",
            Self::WrongPassword => "Wrong password",
            Self::Banned => "Banned",
            Self::GameFull => "The game is full",
            Self::GameStarted => "The game has started",
            Self::IdentityMismatch => "The build or the data differ from the host's",
            Self::NotReady => "Not every player is ready",
            Self::FilesMissing => "A player lacks the game's files",
            Self::TooLarge => "Too large",
            Self::RateLimited => "Too many requests",
            Self::Invalid => "Invalid request",
        }
    }
}

/// An error (RFC 9457 problem details, `application/problem+json`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
pub struct Problem {
    /// The problem type (RFC 9457 `type`); `about:blank` when the code says it all.
    #[serde(rename = "type")]
    #[schema(format = "uri-reference")]
    pub problem_type: String,
    pub title: String,
    #[schema(minimum = 400, maximum = 599)]
    pub status: u16,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schema(nullable = false)]
    pub detail: Option<String>,
    pub code: ProblemCode,
}

impl Problem {
    /// The problem for `code`, with its status and title.
    pub fn new(code: ProblemCode) -> Self {
        Self {
            problem_type: "about:blank".to_owned(),
            title: code.title().to_owned(),
            status: code.status(),
            detail: None,
            code,
        }
    }

    /// The same problem with a detail (never a password or a token).
    pub fn with_detail(mut self, detail: impl Into<String>) -> Self {
        self.detail = Some(detail.into());
        self
    }
}

/// The media type of a [`Problem`].
pub const PROBLEM_MEDIA_TYPE: &str = "application/problem+json";

/// The reusable `Problem` response (`#/components/responses/Problem`) every refusal uses.
impl<'r> ToResponse<'r> for Problem {
    fn response() -> (&'r str, RefOr<Response>) {
        let content = Content::new(Some(Ref::from_schema_name("Problem")));
        (
            "Problem",
            ResponseBuilder::new().description("An error (RFC 9457).").content(PROBLEM_MEDIA_TYPE, content).into(),
        )
    }
}

impl From<crate::ValidationError> for Problem {
    fn from(error: crate::ValidationError) -> Self {
        Self::new(ProblemCode::Invalid).with_detail(error.to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn codes_serialize_as_their_text() {
        for code in ProblemCode::ALL {
            assert_eq!(serde_json::to_value(code).unwrap(), code.as_str());
            assert_eq!(serde_json::from_value::<ProblemCode>(code.as_str().into()).unwrap(), code);
            assert!((400..600).contains(&code.status()), "{code:?}");
        }
    }

    #[test]
    fn problems_round_trip() {
        let problem = Problem::new(ProblemCode::GameFull).with_detail("8 of 8");
        let json = serde_json::to_value(&problem).unwrap();
        assert_eq!(
            json,
            serde_json::json!({"type": "about:blank", "title": "The game is full", "status": 409, "detail": "8 of 8",
                               "code": "game_full"})
        );
        assert_eq!(serde_json::from_value::<Problem>(json).unwrap(), problem);
    }

    #[test]
    fn validation_errors_become_invalid() {
        let error = crate::validate::check_password("password", "x").unwrap_err();
        let problem = Problem::from(error);
        assert_eq!((problem.code, problem.status), (ProblemCode::Invalid, 422));
        assert_eq!(problem.detail.as_deref(), Some("password: shorter than 8 characters"));
    }

    #[test]
    fn unknown_codes_are_refused() {
        assert!(serde_json::from_str::<ProblemCode>("\"teapot\"").is_err());
    }
}
