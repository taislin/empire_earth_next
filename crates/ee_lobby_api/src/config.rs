//! The client's `config.yaml` keys (the `lobby` block):
//!
//! ```yaml
//! lobby:
//!   server: https://lobby.example.org     # the service; empty: no Internet play (LAN only)
//!   allow_insecure_loopback: false        # http:// only for 127.0.0.1/::1 (tests, local servers)
//!   ca_file: ""                           # an extra CA (a self-hosted server with a private CA)
//! ```
//!
//! [`LobbyConfig`] is the block as written; [`LobbyConfig::settings`] checks it into [`LobbySettings`], what the
//! client uses. TLS is always on, except `http://` to a loopback address when `allow_insecure_loopback` is set.

use std::fmt;
use std::net::IpAddr;
use std::path::PathBuf;

use serde::{Deserialize, Serialize};
use url::{Host, Url};

/// The `lobby` block of `config.yaml`, as written (every key optional).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct LobbyConfig {
    /// The lobby service's URL; empty: no Internet play (LAN only).
    pub server: String,
    /// Allow `http://` to 127.0.0.0/8 and ::1 (tests and local servers).
    pub allow_insecure_loopback: bool,
    /// An extra CA certificate (PEM) to trust, for a self-hosted server with a private CA; empty: none.
    pub ca_file: String,
}

/// The lobby settings the client uses.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LobbySettings {
    /// The service's base URL (`https://`, or `http://` to loopback when allowed); `None`: LAN only.
    pub server: Option<Url>,
    /// An extra CA certificate to trust.
    pub ca_file: Option<PathBuf>,
}

/// Why the `lobby` block is refused.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ConfigError {
    /// `server` is not a URL.
    NotAUrl(String),
    /// `server` uses a scheme other than https (or http to loopback).
    Scheme(String),
    /// `server` is `http://` to a host that is not a loopback address.
    InsecureNotLoopback(String),
    /// `server` is `http://` to loopback without `allow_insecure_loopback`.
    InsecureNotAllowed,
    /// `server` carries a user name or password (credentials never go in the configuration).
    Credentials,
    /// `server` has a query or a fragment.
    QueryOrFragment,
}

impl fmt::Display for ConfigError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NotAUrl(error) => write!(f, "lobby.server is not a URL: {error}"),
            Self::Scheme(scheme) => write!(f, "lobby.server must be https://, not {scheme}://"),
            Self::InsecureNotLoopback(host) => {
                write!(f, "lobby.server: http:// only to 127.0.0.1 or ::1, not {host}; use https://")
            }
            Self::InsecureNotAllowed => {
                write!(f, "lobby.server: http:// to loopback needs lobby.allow_insecure_loopback: true")
            }
            Self::Credentials => write!(f, "lobby.server must not contain a user name or password"),
            Self::QueryOrFragment => write!(f, "lobby.server must not have a query or a fragment"),
        }
    }
}

impl std::error::Error for ConfigError {}

/// Whether `host` is a loopback address (by address only: a name such as `localhost` is not trusted).
fn is_loopback(host: Host<&str>) -> bool {
    match host {
        Host::Ipv4(address) => address.is_loopback(),
        Host::Ipv6(address) => address.is_loopback(),
        Host::Domain(name) => name.parse::<IpAddr>().is_ok_and(|address| address.is_loopback()),
    }
}

impl LobbyConfig {
    /// The checked settings.
    pub fn settings(&self) -> Result<LobbySettings, ConfigError> {
        let ca_file = match self.ca_file.trim() {
            "" => None,
            path => Some(PathBuf::from(path)),
        };
        Ok(LobbySettings { server: self.server_url()?, ca_file })
    }

    /// The checked server URL; `None` when no server is configured.
    pub fn server_url(&self) -> Result<Option<Url>, ConfigError> {
        let text = self.server.trim();
        if text.is_empty() {
            return Ok(None);
        }
        let url = Url::parse(text).map_err(|error| ConfigError::NotAUrl(error.to_string()))?;
        if !url.username().is_empty() || url.password().is_some() {
            return Err(ConfigError::Credentials);
        }
        if url.query().is_some() || url.fragment().is_some() {
            return Err(ConfigError::QueryOrFragment);
        }
        match url.scheme() {
            "https" => {}
            "http" => {
                let host = url.host().ok_or_else(|| ConfigError::NotAUrl("no host".to_owned()))?;
                if !is_loopback(host.clone()) {
                    return Err(ConfigError::InsecureNotLoopback(host.to_string()));
                }
                if !self.allow_insecure_loopback {
                    return Err(ConfigError::InsecureNotAllowed);
                }
            }
            other => return Err(ConfigError::Scheme(other.to_owned())),
        }
        Ok(Some(url))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn server(server: &str, allow_insecure_loopback: bool) -> Result<Option<Url>, ConfigError> {
        LobbyConfig { server: server.to_owned(), allow_insecure_loopback, ca_file: String::new() }.server_url()
    }

    #[test]
    fn defaults_are_lan_only() {
        let settings = LobbyConfig::default().settings().unwrap();
        assert_eq!(settings, LobbySettings { server: None, ca_file: None });
        assert_eq!(server("   ", false), Ok(None));
    }

    #[test]
    fn https_is_accepted() {
        let url = server("https://lobby.example.org", false).unwrap().unwrap();
        assert_eq!(url.as_str(), "https://lobby.example.org/");
        assert!(server("https://lobby.example.org:8443/ee/", false).unwrap().is_some());
        assert!(server("https://127.0.0.1:8443", false).unwrap().is_some());
    }

    #[test]
    fn http_only_to_loopback_when_allowed() {
        for url in ["http://127.0.0.1:8080", "http://127.1.2.3", "http://[::1]:8080/"] {
            assert!(server(url, true).unwrap().is_some(), "{url}");
            assert_eq!(server(url, false), Err(ConfigError::InsecureNotAllowed), "{url}");
        }
        for url in ["http://lobby.example.org", "http://localhost:8080", "http://10.0.0.1", "http://[::2]"] {
            assert!(matches!(server(url, true), Err(ConfigError::InsecureNotLoopback(_))), "{url}");
        }
    }

    #[test]
    fn other_urls_are_refused() {
        assert!(matches!(server("lobby.example.org", false), Err(ConfigError::NotAUrl(_))));
        assert_eq!(server("ftp://lobby.example.org", false), Err(ConfigError::Scheme("ftp".into())));
        assert_eq!(server("wss://lobby.example.org", false), Err(ConfigError::Scheme("wss".into())));
        assert_eq!(server("https://me:pw@lobby.example.org", false), Err(ConfigError::Credentials));
        assert_eq!(server("https://lobby.example.org/?x=1", false), Err(ConfigError::QueryOrFragment));
        assert_eq!(server("https://lobby.example.org/#top", false), Err(ConfigError::QueryOrFragment));
    }

    #[test]
    fn errors_name_the_key() {
        let error = server("http://10.0.0.1", true).unwrap_err();
        assert!(error.to_string().starts_with("lobby.server"), "{error}");
    }

    #[test]
    fn ca_file() {
        let config = LobbyConfig { ca_file: " certs/ca.pem ".into(), ..Default::default() };
        assert_eq!(config.settings().unwrap().ca_file, Some(PathBuf::from("certs/ca.pem")));
    }

    #[test]
    fn reads_the_config_yaml_block() {
        #[derive(Deserialize)]
        struct ConfigYaml {
            lobby: LobbyConfig,
        }
        let text = "lobby:\n  server: https://lobby.example.org\n  allow_insecure_loopback: false\n  ca_file: \"\"\n";
        let config: ConfigYaml = serde_saphyr::from_str(text).unwrap();
        assert_eq!(config.lobby.settings().unwrap().server.unwrap().host_str(), Some("lobby.example.org"));

        // every key may be left out
        let partial: ConfigYaml = serde_saphyr::from_str("lobby:\n  allow_insecure_loopback: true\n").unwrap();
        assert_eq!(partial.lobby, LobbyConfig { allow_insecure_loopback: true, ..Default::default() });

        // a misspelt key is an error, not a silent default
        assert!(serde_saphyr::from_str::<ConfigYaml>("lobby:\n  sever: https://x.org\n").is_err());
    }
}
