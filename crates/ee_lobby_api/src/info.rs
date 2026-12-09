//! `GET /v1/info`: what the server says about itself before anyone signs in.

use serde::{Deserialize, Serialize};
use time::OffsetDateTime;
use utoipa::ToSchema;

/// The server's name, MOTD, news, terms of use and the minimum client version.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct ServerInfo {
    pub name: String,
    #[schema(example = "1")]
    pub api_version: String,
    pub min_client_version: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schema(nullable = false)]
    pub motd: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub news: Vec<NewsItem>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schema(nullable = false)]
    pub terms_of_use: Option<String>,
    /// The terms' version; `CreateAccount.acceptTermsVersion` must name it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schema(nullable = false)]
    pub terms_version: Option<u32>,
}

/// One news item.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
pub struct NewsItem {
    pub title: String,
    pub body: String,
    #[serde(with = "time::serde::rfc3339")]
    pub published: OffsetDateTime,
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn minimal_and_full_round_trip() {
        let minimal = json!({"name": "Test", "apiVersion": "1", "minClientVersion": "0.1.0"});
        let info: ServerInfo = serde_json::from_value(minimal.clone()).unwrap();
        assert_eq!((info.motd.as_deref(), info.news.len(), info.terms_version), (None, 0, None));
        assert_eq!(serde_json::to_value(&info).unwrap(), minimal);

        let full = json!({"name": "Test", "apiVersion": "1", "minClientVersion": "0.1.0", "motd": "Hello",
            "news": [{"title": "Up", "body": "The server is up.", "published": "2026-12-09T10:00:00Z"}],
            "termsOfUse": "Be nice.", "termsVersion": 2});
        let info: ServerInfo = serde_json::from_value(full.clone()).unwrap();
        assert_eq!(info.news[0].published.year(), 2026);
        assert_eq!(serde_json::to_value(&info).unwrap(), full);
    }
}
