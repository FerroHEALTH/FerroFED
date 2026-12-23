// SPDX-FileCopyrightText: Cadasto B.V.
// SPDX-License-Identifier: BUSL-1.1

//! The change of an endpoint's onward credentials from its sheet.
//!
//! The sheet edits the section the console owns,
//! `[credentials."<endpoint id>"]`, as the newest revision holds it: the
//! method and the keys it draws are set, and every other key is written back
//! as it was. Its one secret is kept, set by a value the gateway writes to a
//! file of its own, read from a file the operator names, or cleared; the
//! value goes to the gateway once and is never read back. Choosing no method
//! removes the section. Each change is a configuration revision on the
//! newest one, applied on the Revisions page; a section the configuration
//! file provides is never changed here, and the gateway refuses one
//! (`resource-file-owned`). No specification governs the console: our own
//! design.

use ferrofed_operator_api::console::{Owner, Resources};
use ferrofed_operator_api::resource::{Resource, SecretChange, SectionRequest, SectionResource};
use ferrofed_operator_api::revision::RevisionId;
use ferrofed_registry::id::EndpointId;
use laravel::prelude::*;
use toml_edit::{InlineTable, Value};

use crate::gateway::config::Change;
use crate::gateway::{AccessToken, Gateway, GatewayError};
use crate::http::handlers::membership::{Changed, SAVED, Saved, is_base_url};
use crate::http::handlers::secrets::{Secret, Unsaveable, text};
use crate::http::middleware::handle_inertia_requests::ACTION_FAILURE;
use crate::views::credentials::{
    CLIENT_IDENTITY, CLIENT_SECRET, Credentials, Method, PASSWORD, table_of,
};
use crate::views::operator::Signed;

/// The sheet's form.
#[laravel::input]
#[serde(rename_all = "camelCase")]
#[derive(Clone)]
pub struct CredentialsForm {
    /// How the gateway signs in: `oauth`, `mutualTls` or `basic`.
    pub method: Option<String>,
    /// The authorization server's issuer, or its token endpoint where the
    /// section names that.
    pub server: Option<String>,
    /// The OAuth 2.0 client id.
    pub client_id: Option<String>,
    /// The `scope` the token is asked for, empty for none.
    pub scope: Option<String>,
    /// Whether the tokens are bound to the client certificate.
    #[serde(default)]
    pub certificate_bound: bool,
    /// The HTTP Basic user-id.
    pub user: Option<String>,
    /// What happens to the method's secret: `keep`, `value`, `file` or
    /// `clear`.
    pub secret: Option<String>,
    /// The secret's value, for `value`; the form's `Debug` leaves it out.
    pub secret_value: Option<String>,
    /// The absolute path of the file the gateway reads it from, for `file`.
    pub secret_file: Option<String>,
    /// Why it changes.
    pub reason: Option<String>,
}

impl std::fmt::Debug for CredentialsForm {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        // NOTE: no specification governs this: our own design; a secret is written
        // once and never read back, so the form shows its fields but no value.
        formatter
            .debug_struct("CredentialsForm")
            .field("method", &self.method)
            .field("secret", &self.secret)
            .field("secret_file", &self.secret_file)
            .finish_non_exhaustive()
    }
}

/// The removal of an endpoint's credentials.
#[laravel::input]
#[derive(Debug, Clone)]
pub struct RemovalForm {
    /// Why they go.
    pub reason: Option<String>,
}

/// The inline table at `key` of `table`, made when it holds none.
fn table_at<'a>(table: &'a mut InlineTable, key: &str) -> Result<&'a mut InlineTable, Unsaveable> {
    table
        .entry(key)
        .or_insert_with(|| Value::InlineTable(InlineTable::new()))
        .as_inline_table_mut()
        .ok_or(Unsaveable)
}

/// Sets `key` of `table` to `value`, or removes it when `value` is empty.
fn set_text(table: &mut InlineTable, key: &str, value: &str) {
    if value.is_empty() {
        table.remove(key);
    } else {
        table.insert(key, Value::from(value));
    }
}

impl CredentialsForm {
    /// The method the form names.
    fn method(&self) -> Result<Method, Unsaveable> {
        match text(self.method.as_ref()) {
            "oauth" => Ok(Method::Oauth),
            "mutualTls" => Ok(Method::MutualTls),
            "basic" => Ok(Method::Basic),
            _ => Err(Unsaveable),
        }
    }

    /// What the form does with the method's secret.
    fn secret(&self) -> Secret<'_> {
        Secret {
            mode: text(self.secret.as_ref()),
            value: self.secret_value.as_deref().unwrap_or_default(),
            file: text(self.secret_file.as_ref()),
        }
    }

    /// The section the form makes of `held`, its settings and the secrets
    /// it changes, every key the sheet does not draw kept as it was.
    ///
    /// # Errors
    /// Returns [`Unsaveable`] for a form that names no method, a field the
    /// method needs left empty or wrong, or a secret the method needs left
    /// unset, and for held settings that are no table.
    pub fn section(
        &self,
        held: Option<&SectionResource>,
        reason: &str,
        base: Option<RevisionId>,
    ) -> Result<SectionRequest, Unsaveable> {
        let method = self.method()?;
        let set = |key: &str| {
            held.is_some_and(|section| section.secrets.iter().any(|slot| slot.key == key))
        };
        let mut table = match held.and_then(|section| section.settings.as_deref()) {
            Some(settings) => table_of(settings).ok_or(Unsaveable)?,
            None => InlineTable::new(),
        };
        // Only what differs from the sheet as it was drawn is written, so a key that
        // says what its absence says too, such as `certificate_bound = false`, stays.
        let drawn = held
            .and_then(Credentials::of)
            .and_then(|read| read.settings)
            .unwrap_or_default();
        let same = drawn.method == Some(method);
        let mut secrets = Vec::new();
        let (key, required) = match method {
            Method::Oauth => {
                let server = text(self.server.as_ref());
                let client_id = text(self.client_id.as_ref());
                if client_id.is_empty()
                    || !(drawn.server.as_deref() == Some(server) || is_base_url(server))
                {
                    return Err(Unsaveable);
                }
                let credentials = table_at(&mut table, "credentials")?;
                if !same {
                    credentials.remove("user");
                }
                let oauth = table_at(credentials, "oauth")?;
                let at = if oauth.contains_key("token_endpoint") && !oauth.contains_key("issuer") {
                    "token_endpoint"
                } else {
                    "issuer"
                };
                if drawn.server.as_deref() != Some(server) {
                    oauth.insert(at, Value::from(server));
                }
                if drawn.client_id.as_deref() != Some(client_id) {
                    oauth.insert("client_id", Value::from(client_id));
                }
                let scope = text(self.scope.as_ref());
                if drawn.scope.as_deref().unwrap_or_default() != scope {
                    set_text(oauth, "scope", scope);
                }
                if drawn.certificate_bound != self.certificate_bound {
                    oauth.insert("certificate_bound", Value::from(self.certificate_bound));
                }
                (CLIENT_SECRET, false)
            }
            Method::Basic => {
                let user = text(self.user.as_ref());
                if user.is_empty() {
                    return Err(Unsaveable);
                }
                let credentials = table_at(&mut table, "credentials")?;
                if !same {
                    credentials.remove("oauth");
                }
                if drawn.user.as_deref() != Some(user) {
                    credentials.insert("user", Value::from(user));
                }
                (PASSWORD, true)
            }
            Method::MutualTls | Method::Other => {
                if !same
                    && let Some(credentials) = table
                        .get_mut("credentials")
                        .and_then(Value::as_inline_table_mut)
                {
                    credentials.remove("oauth");
                    credentials.remove("user");
                    if credentials.is_empty() {
                        table.remove("credentials");
                    }
                }
                table_at(&mut table, "tls")?;
                (CLIENT_IDENTITY, true)
            }
        };
        // NOTE: no specification governs this: our own design; the gateway takes
        // one scheme per section, so the Basic password goes with the method left.
        if key != PASSWORD && set(PASSWORD) {
            secrets.push(SecretChange {
                key: PASSWORD.to_owned(),
                value: None,
                file: None,
                clear: true,
            });
        }
        secrets.extend(self.secret().change(key, set(key), required)?);
        Ok(SectionRequest {
            base,
            reason: reason.to_owned(),
            settings: Value::InlineTable(table).to_string(),
            secrets,
        })
    }
}

/// The endpoint the path names.
fn endpoint_of(request: &Request) -> laravel::Result<EndpointId> {
    // NOTE: a path that is no endpoint id names nothing the registry could hold,
    // so it is not found.
    request
        .route("endpoint")
        .and_then(|id| EndpointId::new(id.to_owned()).ok())
        .or_abort(404)
}

/// The section the console holds of `endpoint`, the revision a change is
/// saved on, and whether the file provides it.
async fn held_of(
    gateway: &Gateway,
    token: &AccessToken,
    endpoint: &EndpointId,
) -> Result<(Option<SectionResource>, Option<RevisionId>, bool), GatewayError> {
    let resources = gateway.admin_report::<Resources>(token).await?;
    let section = resources.sections.into_iter().find(
        |section| matches!(&section.resource, Resource::Credentials(id) if id == endpoint.as_str()),
    );
    let file = section
        .as_ref()
        .is_some_and(|section| section.owner == Owner::File);
    Ok((
        section.filter(|section| section.owner == Owner::Console),
        resources.head,
        file,
    ))
}

/// Where a change returns to, with the revision it saved or how it failed.
fn outcome(result: Result<RevisionId, GatewayError>, change: Changed) -> Redirect {
    let back = Redirect::back();
    match result {
        Ok(revision) => back.with(
            SAVED,
            Saved {
                revision: revision.get(),
                change,
            },
        ),
        Err(error) => {
            let failure = error.failure();
            tracing::warn!(action = "credentials", kind = ?failure.kind, status = ?failure.status, "an action on the gateway failed");
            back.with(ACTION_FAILURE, failure)
        }
    }
}

/// `PUT /endpoints/{endpoint}/credentials`: saves the endpoint's onward
/// credentials as the sheet sets them, and returns to the page it opened
/// on.
///
/// # Errors
/// Fails with `404` for a path that is no endpoint id, `409` for
/// credentials the configuration file provides, and `422` for a form that
/// does not say what to save or names no reason.
pub async fn update(
    gateway: Inject<Gateway>,
    Signed(token): Signed,
    request: Request,
) -> laravel::Result<Redirect> {
    let endpoint = endpoint_of(&request)?;
    let form: CredentialsForm = request.parse()?;
    let reason = text(form.reason.as_ref()).to_owned();
    laravel::abort_if(reason.is_empty(), 422)?;
    let (held, base, file) = match held_of(&gateway, &token, &endpoint).await {
        Ok(held) => held,
        Err(error) => return Ok(outcome(Err(error), Changed::Edited)),
    };
    laravel::abort_if(file, 409)?;
    let section = form
        .section(held.as_ref(), &reason, base)
        .map_err(|Unsaveable| laravel::abort(422))?;
    let change = if held.is_none() {
        Changed::Added
    } else {
        Changed::Edited
    };
    let saved = gateway
        .save_credentials(&token, &endpoint, &section)
        .await
        .map(|revision| revision.id);
    Ok(outcome(saved, change))
}

/// `DELETE /endpoints/{endpoint}/credentials`: saves a revision without the
/// console's credentials of the endpoint, and returns to the page it opened
/// on.
///
/// # Errors
/// Fails with `404` for a path that is no endpoint id, `409` for
/// credentials the configuration file provides, and `422` for a form that
/// names no reason.
pub async fn destroy(
    gateway: Inject<Gateway>,
    Signed(token): Signed,
    request: Request,
) -> laravel::Result<Redirect> {
    let endpoint = endpoint_of(&request)?;
    let form: RemovalForm = request.parse()?;
    let reason = text(form.reason.as_ref());
    laravel::abort_if(reason.is_empty(), 422)?;
    let result = match held_of(&gateway, &token, &endpoint).await {
        Ok((_, _, true)) => return Err(laravel::abort(409)),
        Ok((None, _, false)) => return Err(laravel::abort(404)),
        Ok((Some(_), base, false)) => gateway
            .remove_credentials(&token, &endpoint, Change { base, reason })
            .await
            .map(|revision| revision.id),
        Err(error) => Err(error),
    };
    Ok(outcome(result, Changed::Removed))
}

#[cfg(test)]
mod tests {
    use ferrofed_operator_api::console::{ConsoleState, Owner};
    use ferrofed_operator_api::resource::{Resource, SecretSlot, SectionResource};

    use super::{Credentials, CredentialsForm, Method, Unsaveable};

    /// The console's OAuth 2.0 section of `node-b-pub`, with keys the sheet
    /// does not draw.
    fn held() -> SectionResource {
        SectionResource {
            resource: Resource::Credentials(String::from("node-b-pub")),
            owner: Owner::Console,
            state: Some(ConsoleState::Running),
            settings: Some(String::from(
                r#"{ credentials = { oauth = { issuer = "https://***@auth.example.org/", client_id = "ferrofed", refresh_margin = "30s" } }, tls = { trust_roots_file = "/etc/ferrofed/roots.pem" } }"#,
            )),
            secrets: vec![SecretSlot {
                key: String::from("credentials.oauth.client_secret"),
                reference: String::from("/var/lib/ferrofed/secrets/synthetic"),
            }],
        }
    }

    fn form(method: &str, secret: &str) -> CredentialsForm {
        CredentialsForm {
            method: Some(method.to_owned()),
            server: Some(String::from("https://***@auth.example.org/")),
            client_id: Some(String::from("ferrofed-2")),
            scope: Some(String::from("system/*.read")),
            certificate_bound: true,
            user: Some(String::from("gateway")),
            secret: Some(secret.to_owned()),
            secret_value: Some(String::from("synthetic-secret-value-9")),
            secret_file: Some(String::from("/run/secrets/synthetic")),
            reason: Some(String::from("Rotate")),
        }
    }

    #[test]
    fn an_edit_sets_what_the_sheet_draws_and_keeps_every_other_key() {
        let section = form("oauth", "keep")
            .section(Some(&held()), "Rotate", None)
            .expect("a section");
        let settings = super::table_of(&section.settings).expect("one inline table");
        let oauth = settings
            .get("credentials")
            .and_then(toml_edit::Value::as_inline_table)
            .and_then(|credentials| credentials.get("oauth"))
            .and_then(toml_edit::Value::as_inline_table)
            .expect("the oauth table");
        assert_eq!(
            Some("https://***@auth.example.org/"),
            oauth.get("issuer").and_then(toml_edit::Value::as_str)
        );
        assert_eq!(
            Some("ferrofed-2"),
            oauth.get("client_id").and_then(toml_edit::Value::as_str)
        );
        assert_eq!(
            Some("30s"),
            oauth
                .get("refresh_margin")
                .and_then(toml_edit::Value::as_str),
            "a key the sheet does not draw is kept"
        );
        assert_eq!(
            Some(true),
            oauth
                .get("certificate_bound")
                .and_then(toml_edit::Value::as_bool)
        );
        assert!(
            section.settings.contains("trust_roots_file"),
            "a table the sheet does not draw is kept"
        );
        assert!(section.secrets.is_empty(), "a kept secret is not named");
    }

    #[test]
    fn a_new_secret_value_is_sent_once_and_never_shown_in_debug() {
        let section = form("oauth", "value")
            .section(Some(&held()), "Rotate", None)
            .expect("a section");
        let [change] = section.secrets.as_slice() else {
            panic!("one secret change");
        };
        assert_eq!("credentials.oauth.client_secret", change.key);
        assert_eq!(
            Some("synthetic-secret-value-9"),
            change
                .value
                .as_ref()
                .map(ferrohealth_secret::secret::WriteOnly::expose)
        );
        assert!(!format!("{section:?}").contains("synthetic-secret-value-9"));
        assert!(!format!("{:?}", form("oauth", "value")).contains("synthetic-secret-value-9"));
        assert!(!section.settings.contains("synthetic-secret-value-9"));
    }

    #[test]
    fn basic_replaces_the_grant_and_needs_a_password() {
        let section = form("basic", "file")
            .section(Some(&held()), "Basic", None)
            .expect("a section");
        assert!(!section.settings.contains("oauth"));
        assert!(section.settings.contains(r#"user = "gateway""#));
        assert_eq!(
            Some("/run/secrets/synthetic"),
            section
                .secrets
                .first()
                .and_then(|change| change.file.as_deref())
        );
        assert_eq!(
            Err(Unsaveable),
            form("basic", "keep").section(Some(&held()), "Basic", None),
            "no password is set to keep"
        );
    }

    #[test]
    fn mutual_tls_drops_the_schemes_and_clears_a_basic_password() {
        let mut basic = held();
        basic.settings = Some(String::from(r#"{ credentials = { user = "gateway" } }"#));
        basic.secrets = vec![SecretSlot {
            key: String::from("credentials.password"),
            reference: String::from("/run/secrets/synthetic"),
        }];
        let section = form("mutualTls", "file")
            .section(Some(&basic), "Certificate", None)
            .expect("a section");
        assert!(!section.settings.contains("credentials"));
        assert!(section.settings.contains("tls"));
        let keys: Vec<(&str, bool)> = section
            .secrets
            .iter()
            .map(|change| (change.key.as_str(), change.clear))
            .collect();
        assert_eq!(
            vec![
                ("credentials.password", true),
                ("tls.client_identity", false)
            ],
            keys
        );
    }

    #[test]
    fn a_form_that_does_not_say_what_to_save_is_refused() {
        let mut bad = form("oauth", "keep");
        bad.server = Some(String::from("https://user:secret@auth.example.org/"));
        assert_eq!(Err(Unsaveable), bad.section(Some(&held()), "x", None));
        let mut relative = form("oauth", "file");
        relative.secret_file = Some(String::from("secrets/client"));
        assert_eq!(Err(Unsaveable), relative.section(Some(&held()), "x", None));
        assert_eq!(
            Err(Unsaveable),
            form("nuts", "keep").section(Some(&held()), "x", None)
        );
        let mut empty = form("oauth", "value");
        empty.secret_value = None;
        assert_eq!(Err(Unsaveable), empty.section(Some(&held()), "x", None));
    }

    #[test]
    fn new_credentials_start_from_an_empty_table() {
        let mut fresh = form("oauth", "value");
        fresh.server = Some(String::from("https://auth.example.org/"));
        let section = fresh.section(None, "New", None).expect("a section");
        assert!(
            section
                .settings
                .contains(r#"issuer = "https://auth.example.org/""#)
        );
        assert_eq!(1, section.secrets.len());
    }

    /// The sheet of `held`, posted as it was drawn.
    fn untouched(held: &SectionResource) -> CredentialsForm {
        let drawn = Credentials::of(held)
            .and_then(|read| read.settings)
            .expect("the console holds it");
        CredentialsForm {
            method: drawn.method.map(|method| {
                String::from(match method {
                    Method::Oauth => "oauth",
                    Method::MutualTls => "mutualTls",
                    Method::Basic => "basic",
                    Method::Other => "other",
                })
            }),
            server: drawn.server,
            client_id: drawn.client_id,
            scope: drawn.scope,
            certificate_bound: drawn.certificate_bound,
            user: drawn.user,
            secret: Some(String::from("keep")),
            secret_value: None,
            secret_file: None,
            reason: Some(String::from("Untouched")),
        }
    }

    /// A section of `settings` with `secret` set.
    fn section(settings: &str, secret: &str) -> SectionResource {
        SectionResource {
            settings: Some(settings.to_owned()),
            secrets: vec![SecretSlot {
                key: secret.to_owned(),
                reference: String::from("/run/secrets/synthetic"),
            }],
            ..held()
        }
    }

    fn table(text: &str) -> toml::Table {
        toml::from_str(&format!("held = {text}")).expect("a table")
    }

    /// Sections of each method, with every key the sheet draws stated, some as
    /// their default, and keys it does not draw.
    fn sections() -> Vec<SectionResource> {
        vec![
            section(
                r#"{ credentials = { oauth = { issuer = "https://***@auth.example.org/", client_id = "ferrofed", scope = "", certificate_bound = false, refresh_margin = "30s" } }, tls = { trust_roots_file = "/etc/roots.pem" }, timeout = "5s" }"#,
                "credentials.oauth.client_secret",
            ),
            section(
                r#"{ credentials = { oauth = { token_endpoint = "https://auth.example.org/token", client_id = "ferrofed", scope = "system/*.read", certificate_bound = true } } }"#,
                "credentials.oauth.client_secret",
            ),
            section(
                r#"{ tls = { trust_roots_file = "/etc/roots.pem" }, credentials = { user = "gateway" } }"#,
                "credentials.password",
            ),
            section(
                r#"{ credentials = {  }, tls = { trust_roots_file = "/etc/roots.pem" } }"#,
                "tls.client_identity",
            ),
        ]
    }

    #[test]
    fn a_sheet_nobody_changed_saves_the_whole_section_as_it_was() {
        for held in sections() {
            let before = held.settings.clone().expect("settings");
            let saved = untouched(&held)
                .section(Some(&held), "Untouched", None)
                .expect("a section");
            assert_eq!(table(&before), table(&saved.settings));
            assert!(saved.secrets.is_empty(), "{before}");
        }
    }

    #[test]
    fn a_changed_client_id_changes_that_key_alone() {
        for held in sections().into_iter().take(2) {
            let before = held.settings.clone().expect("settings");
            let mut form = untouched(&held);
            form.client_id = Some(String::from("ferrofed-2"));
            let saved = form
                .section(Some(&held), "Another", None)
                .expect("a section");
            let expected =
                before.replace(r#"client_id = "ferrofed""#, r#"client_id = "ferrofed-2""#);
            assert_eq!(table(&expected), table(&saved.settings));
        }
    }
}
