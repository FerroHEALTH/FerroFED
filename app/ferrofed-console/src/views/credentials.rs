// SPDX-FileCopyrightText: Cadasto B.V.
// SPDX-License-Identifier: BUSL-1.1

//! An endpoint's onward credentials, as its sheet draws them.
//!
//! Read from the sections of `GET /admin/config/resources`: one the console
//! owns comes with its settings less its secrets, as one TOML inline table,
//! which the sheet reads as `ferrohealth-smart`'s credentials table and the
//! gateway's TLS table beside it; one the configuration file provides comes
//! with its secrets alone and is read-only. A secret is named by its key
//! and whether it is set, never by its value or its file. No specification
//! governs the console's model: our own design.

use ferrofed_operator_api::console::{ConsoleState, Owner};
use ferrofed_operator_api::resource::{Resource, SectionResource};
use ferrohealth_smart::config::credentials::CredentialsSection;
use serde::{Deserialize as _, Serialize};
use toml_edit::{InlineTable, Value};

/// The secret of the OAuth 2.0 client credentials grant.
pub const CLIENT_SECRET: &str = "credentials.oauth.client_secret";

/// The password of HTTP Basic.
pub const PASSWORD: &str = "credentials.password";

/// The TLS client certificate and key the gateway presents.
pub const CLIENT_IDENTITY: &str = "tls.client_identity";

/// How the gateway signs in to an endpoint.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Method {
    /// The OAuth 2.0 client credentials grant (RFC 6749 §4.4).
    Oauth,
    /// A TLS client certificate alone (RFC 8446 §4.4.2).
    MutualTls,
    /// HTTP Basic (RFC 7617).
    Basic,
    /// A table that names none of the three, such as a Nuts grant alone.
    Other,
}

/// The settings of a console-owned section, as the sheet starts from them.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Settings {
    /// How the gateway signs in.
    pub method: Option<Method>,
    /// The authorization server's issuer or token endpoint, its userinfo
    /// and query redacted as the gateway shows them.
    pub server: Option<String>,
    /// The OAuth 2.0 client id.
    pub client_id: Option<String>,
    /// The `scope` the token is asked for.
    pub scope: Option<String>,
    /// Whether the tokens are bound to the client certificate (RFC 8705 §3).
    pub certificate_bound: bool,
    /// The HTTP Basic user-id.
    pub user: Option<String>,
}

/// The onward credentials of one endpoint.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Credentials {
    /// The `endpoint_id`.
    pub endpoint: String,
    /// Who provides them.
    pub owner: Owner,
    /// Where a section the console holds stands against the running
    /// configuration.
    pub state: Option<ConsoleState>,
    /// Its settings, for a section the console holds and the newest
    /// revision keeps; `None` for one the file provides.
    pub settings: Option<Settings>,
    /// The keys of its secrets that are set.
    pub secrets: Vec<String>,
}

/// The settings `text` holds, one TOML inline table, `None` for text that
/// is none.
#[must_use]
pub fn table_of(text: &str) -> Option<InlineTable> {
    match text.trim().parse::<Value>() {
        Ok(Value::InlineTable(table)) => Some(table),
        _ => None,
    }
}

/// The inline table at `key` of `table`, `None` where it holds none.
#[must_use]
pub fn inner<'a>(table: &'a InlineTable, key: &str) -> Option<&'a InlineTable> {
    table.get(key).and_then(Value::as_inline_table)
}

impl Settings {
    /// The settings of `table` with the secrets `secrets` names set.
    fn of(table: &InlineTable, secrets: &[String]) -> Self {
        // NOTE: no specification governs this: our own design; a credentials
        // table this version of the schema does not read is shown as another
        // method, and its keys are kept by any save.
        let read = inner(table, "credentials").map_or_else(
            || Some(CredentialsSection::default()),
            |credentials| {
                credentials
                    .to_string()
                    .trim()
                    .parse::<toml_edit::de::ValueDeserializer>()
                    .ok()
                    .and_then(|read| CredentialsSection::deserialize(read).ok())
            },
        );
        let Some(section) = read else {
            return Self {
                method: Some(Method::Other),
                ..Self::default()
            };
        };
        let set = |key: &str| secrets.iter().any(|secret| secret == key);
        let text = |value: &str| Some(value.to_owned()).filter(|value| !value.is_empty());
        let method = if section.oauth.is_some() {
            Method::Oauth
        } else if !section.user.is_empty() || set(PASSWORD) {
            Method::Basic
        } else if set(CLIENT_IDENTITY) {
            Method::MutualTls
        } else {
            Method::Other
        };
        let oauth = section.oauth.as_ref();
        Self {
            method: Some(method),
            server: oauth.and_then(|oauth| {
                let server = if oauth.issuer.is_empty() {
                    &oauth.token_endpoint
                } else {
                    &oauth.issuer
                };
                text(&server.redacted())
            }),
            client_id: oauth.and_then(|oauth| text(&oauth.client_id)),
            scope: oauth.and_then(|oauth| text(&oauth.scope)),
            certificate_bound: oauth.is_some_and(|oauth| oauth.certificate_bound),
            user: text(&section.user),
        }
    }
}

impl Credentials {
    /// The credentials `section` holds, `None` for a binding section.
    #[must_use]
    pub fn of(section: &SectionResource) -> Option<Self> {
        let Resource::Credentials(endpoint) = &section.resource else {
            return None;
        };
        let secrets: Vec<String> = section
            .secrets
            .iter()
            .map(|slot| slot.key.clone())
            .collect();
        let settings = section.settings.as_deref().map(|text| {
            table_of(text).map_or_else(
                || Settings {
                    method: Some(Method::Other),
                    ..Settings::default()
                },
                |table| Settings::of(&table, &secrets),
            )
        });
        Some(Self {
            endpoint: endpoint.clone(),
            owner: section.owner,
            state: section.state,
            settings,
            secrets,
        })
    }
}

#[cfg(test)]
mod tests {
    use ferrofed_operator_api::console::{ConsoleState, Owner};
    use ferrofed_operator_api::resource::{Resource, SecretSlot, SectionResource};

    use super::{CLIENT_IDENTITY, CLIENT_SECRET, Credentials, Method, PASSWORD};

    fn section(settings: Option<&str>, secrets: &[&str]) -> SectionResource {
        SectionResource {
            resource: Resource::Credentials(String::from("node-b-pub")),
            owner: Owner::Console,
            state: Some(ConsoleState::Running),
            settings: settings.map(str::to_owned),
            secrets: secrets
                .iter()
                .map(|key| SecretSlot {
                    key: (*key).to_owned(),
                    reference: String::from("/run/secrets/synthetic-reference"),
                })
                .collect(),
        }
    }

    #[test]
    fn an_oauth_section_names_its_server_client_and_binding() {
        let read = Credentials::of(&section(
            Some(
                r#"{ credentials = { oauth = { issuer = "https://***@auth.example.org/", client_id = "ferrofed", scope = "system/*.read", certificate_bound = true } } }"#,
            ),
            &[CLIENT_SECRET],
        ))
        .expect("credentials");
        let settings = read.settings.expect("settings");
        assert_eq!(Some(Method::Oauth), settings.method);
        assert_eq!(
            Some("https://***@auth.example.org/"),
            settings.server.as_deref()
        );
        assert_eq!(Some("ferrofed"), settings.client_id.as_deref());
        assert_eq!(Some("system/*.read"), settings.scope.as_deref());
        assert!(settings.certificate_bound);
        assert_eq!(vec![CLIENT_SECRET.to_owned()], read.secrets);
    }

    #[test]
    fn basic_and_mutual_tls_are_told_apart_by_what_is_set() {
        let basic = Credentials::of(&section(
            Some(r#"{ credentials = { user = "gateway" } }"#),
            &[PASSWORD],
        ))
        .and_then(|read| read.settings);
        assert_eq!(Some(Method::Basic), basic.and_then(|read| read.method));
        let tls = Credentials::of(&section(Some("{ tls = { } }"), &[CLIENT_IDENTITY]))
            .and_then(|read| read.settings);
        assert_eq!(Some(Method::MutualTls), tls.and_then(|read| read.method));
        let other = Credentials::of(&section(Some("{ conveyance_ml_dsa = true }"), &[]))
            .and_then(|read| read.settings);
        assert_eq!(Some(Method::Other), other.and_then(|read| read.method));
    }

    #[test]
    fn a_table_the_schema_does_not_read_is_another_method() {
        let read = Credentials::of(&section(Some("{ credentials = { unknown_key = 1 } }"), &[]))
            .and_then(|read| read.settings);
        assert_eq!(Some(Method::Other), read.and_then(|read| read.method));
    }

    #[test]
    fn a_file_section_shows_its_secrets_and_no_settings() {
        let mut file = section(None, &[PASSWORD]);
        file.owner = Owner::File;
        file.state = None;
        let read = Credentials::of(&file).expect("credentials");
        assert_eq!(None, read.settings);
        assert_eq!(Owner::File, read.owner);
        assert!(!format!("{read:?}").contains("synthetic-reference"));
    }
}
