// SPDX-FileCopyrightText: Cadasto B.V.
// SPDX-License-Identifier: BUSL-1.1

//! The console's own file: `[site]`, what the frame names, `[gateway]`, the
//! FerroFED gateway it is a client of, and `ferrohealth-session`'s `[oidc]`
//! and `[session]`.
//!
//! The file is the one `FERROFED_CONSOLE_CONFIG` names, with
//! `FERROFED_CONSOLE__<SECTION>__<KEY>` overrides and the `_file` rule for
//! every secret (`ferrohealth-config`). What Laravel for Rust owns (the
//! listener, `APP_KEY`, `APP_URL`, the log) is read from its own `APP_*`,
//! `SERVER_*` and `LOG_*` variables. No specification governs the shape:
//! our own design.
//!
//! ```toml
//! [site]
//! organisation = "Acme Federation"
//! profile_url = "https://smart.example.org/profile"
//! time_zone = "Europe/Amsterdam"
//! products = [{ id = "ferropix", url = "https://pix.example.org/" }]
//!
//! [gateway]
//! base_url = "https://fed.example.org/"
//! admin_url = "http://ferrofed-0.ferrofed-admin.internal:9464/"
//! timeout = "30s"
//!
//! [oidc]
//! issuer = "https://idp.example.org/realms/console"
//! client_id = "ferrofed-console"
//! client_secret_file = "/run/secrets/oidc-client"
//! redirect_uri = "https://console.example.org/auth/callback"
//!
//! [session]
//! store = "memory"
//! idle_timeout = "30min"
//! absolute_timeout = "12h"
//! ```

pub mod error;

use std::collections::BTreeMap;
use std::time::Duration;

use ferrohealth_config::loader::Loader;
use ferrohealth_config::units::Duration as Span;
use ferrohealth_server::client_address::TrustedProxy;
use ferrohealth_session::config::client::OidcSettings;
use ferrohealth_session::config::oidc::OidcSection;
use ferrohealth_session::config::session::{SessionSection, SessionSettings};
use serde::{Deserialize, Serialize};
use url::Url;

use crate::config::error::Error;

/// The prefix of the console's variables: `FERROFED_CONSOLE_CONFIG` names
/// the file and `FERROFED_CONSOLE__` overrides a key.
pub const PREFIX: &str = "FERROFED_CONSOLE";

/// The console's file as written.
#[derive(Debug, Clone, Default, Deserialize, Serialize)]
#[serde(default, deny_unknown_fields)]
pub struct Config {
    /// `[server]`: the proxies in front of the console.
    pub server: Server,
    /// `[site]`: the organisation, the operator's profile, the site's time
    /// zone and the products the site runs beside FerroFED.
    pub site: Site,
    /// `[gateway]`: the FerroFED gateway the console is a client of.
    pub gateway: Gateway,
    /// `[oidc]`: the OpenID Provider operators sign in at; without it the
    /// console offers no sign-in.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub oidc: Option<OidcSection>,
    /// `[session]`: the store and the lifetimes of an operator's session.
    pub session: SessionSection,
}

/// `[server]`, what the console knows of the proxy that ends its TLS.
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize, Serialize)]
#[serde(default, deny_unknown_fields)]
pub struct Server {
    /// The proxies whose `X-Forwarded-For` and `X-Forwarded-Proto` headers are
    /// believed, each an address or a CIDR block. Empty, the headers of every
    /// request are ignored. No other forwarded header is read.
    pub trusted_proxies: Vec<TrustedProxy>,
}

/// `[site]`, which every page's frame shows. It holds no secret and no
/// identity, so it reaches the browser as written.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
#[serde(default, deny_unknown_fields)]
pub struct Site {
    /// The organisation's name, under the product in the sidebar.
    pub organisation: String,
    /// The operator's profile page at FerroSMART, the user menu's Profile.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub profile_url: Option<String>,
    /// The IANA time zone dates are shown in for an operator who chose none.
    pub time_zone: String,
    /// The other FerroHEALTH products the site runs, for the switcher.
    pub products: Vec<Sibling>,
}

impl Default for Site {
    fn default() -> Self {
        Self {
            organisation: String::new(),
            profile_url: None,
            time_zone: String::from("UTC"),
            products: Vec::new(),
        }
    }
}

/// A FerroHEALTH product beside FerroFED, named by its id alone.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Product {
    /// FerroBRIDGE.
    Ferrobridge,
    /// FerroEHR.
    Ferroehr,
    /// FerroPIX.
    Ferropix,
    /// FerroSMART.
    Ferrosmart,
    /// `FerroTASK`.
    Ferrotask,
    /// FerroTERM.
    Ferroterm,
}

/// A product the site runs, with its console's address.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Sibling {
    /// Which product it is.
    pub id: Product,
    /// Its console's address.
    pub url: String,
}

/// `[gateway]` as written.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
#[serde(default, deny_unknown_fields)]
pub struct Gateway {
    /// The gateway's `{base}`, under which it serves `OPTIONS {base}/` and
    /// the operator surface `{base}/operator/`.
    pub base_url: String,
    /// The root of the admin listener of the replica the console sends
    /// the operator's actions to, on an internal network; without it the
    /// console offers no action the admin listener runs.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub admin_url: Option<String>,
    /// How long one call to the gateway may take.
    pub timeout: Span,
}

impl Default for Gateway {
    fn default() -> Self {
        Self {
            base_url: String::from("http://127.0.0.1:8080/"),
            admin_url: None,
            timeout: Span::from_secs(30),
        }
    }
}

/// The checked settings the console runs on.
#[derive(Debug, Clone)]
pub struct Settings {
    /// The proxies in front of the console.
    pub server: Server,
    /// What the frame names.
    pub site: Site,
    /// The gateway.
    pub gateway: GatewaySettings,
    /// The session's store and lifetimes.
    pub session: SessionSettings,
    /// The provider, when one is configured.
    pub oidc: Option<OidcSettings>,
}

/// `[gateway]` checked.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GatewaySettings {
    /// The gateway's `{base}`, ending in `/`.
    pub base: Url,
    /// The root of the admin listener, ending in `/`, when one is set.
    pub admin: Option<Url>,
    /// How long one call may take.
    pub timeout: Duration,
}

impl Config {
    /// Reads the file `FERROFED_CONSOLE_CONFIG` names and the process
    /// environment; without the variable only the defaults and the
    /// environment stand.
    ///
    /// # Errors
    /// Returns [`Error::Load`] with every refusal of the loader.
    pub fn load() -> Result<Self, Error> {
        Ok(Loader::new(PREFIX)?.load::<Self>(None)?.into_parts().0)
    }

    /// Reads `text` as the file and `environment` over it, for a test that
    /// states both.
    ///
    /// # Errors
    /// Returns [`Error::Load`] with every refusal of the loader.
    pub fn from_sources(
        text: Option<&str>,
        environment: &BTreeMap<String, String>,
    ) -> Result<Self, Error> {
        Ok(Loader::new(PREFIX)?
            .load_sources::<Self>(text, None, environment)?
            .into_parts()
            .0)
    }

    /// Checks every section into the settings the console runs on.
    ///
    /// # Errors
    /// Returns [`Error::Url`] or [`Error::UrlShape`] for an address that is
    /// not an http or https root, [`Error::Zero`] for a zero timeout,
    /// [`Error::TimeZone`] for a zone the IANA database does not hold, and
    /// [`Error::Session`] for a refused `[oidc]` or `[session]`.
    pub fn resolve(&self) -> Result<Settings, Error> {
        let base = base_url("gateway.base_url", &self.gateway.base_url)?;
        let admin = self
            .gateway
            .admin_url
            .as_deref()
            .map(|admin| base_url("gateway.admin_url", admin))
            .transpose()?;
        let timeout = match self.gateway.timeout.as_millis() {
            0 => {
                return Err(Error::Zero {
                    key: "gateway.timeout",
                });
            }
            millis => Duration::from_millis(millis),
        };
        if let Some(profile) = &self.site.profile_url {
            base_url("site.profile_url", profile)?;
        }
        for sibling in &self.site.products {
            base_url("site.products.url", &sibling.url)?;
        }
        if jiff::tz::TimeZone::get(&self.site.time_zone).is_err() {
            return Err(Error::TimeZone);
        }
        let oidc = self
            .oidc
            .as_ref()
            .map(|oidc| {
                oidc.check_with_tls(&ferrohealth_smart::config::ServerTls)
                    .map_err(Error::from)
            })
            .transpose()?;
        Ok(Settings {
            server: self.server.clone(),
            site: self.site.clone(),
            gateway: GatewaySettings {
                base,
                admin,
                timeout,
            },
            session: self.session.check()?,
            oidc,
        })
    }
}

fn base_url(key: &'static str, text: &str) -> Result<Url, Error> {
    let mut url = Url::parse(text).map_err(|source| Error::Url { key, source })?;
    let shape = |reason| Error::UrlShape { key, reason };
    if !matches!(url.scheme(), "http" | "https") {
        return Err(shape("must be an http or https URL"));
    }
    if url.host().is_none() {
        return Err(shape("must name a host"));
    }
    if !url.username().is_empty() || url.password().is_some() {
        return Err(shape("must not carry userinfo"));
    }
    if url.query().is_some() || url.fragment().is_some() {
        return Err(shape("must not carry a query or a fragment"));
    }
    // NOTE: RFC 3986 §5.2.3: a reference merges with the base path up to its
    // last `/`, so the base ends in one or its last segment would be dropped.
    if !url.path().ends_with('/') {
        let path = format!("{}/", url.path());
        url.set_path(&path);
    }
    Ok(url)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn resolved(text: &str) -> Result<Settings, Error> {
        Config::from_sources(Some(text), &BTreeMap::new())?.resolve()
    }

    #[test]
    fn the_base_url_gains_its_closing_slash() {
        let settings = resolved("[gateway]\nbase_url = \"https://fed.example.org/api\"\n")
            .expect("the file is valid");
        assert_eq!(
            "https://fed.example.org/api/",
            settings.gateway.base.as_str()
        );
    }

    #[test]
    fn a_base_url_with_userinfo_is_refused() {
        let refused = resolved("[gateway]\nbase_url = \"https://a:b@fed.example.org/\"\n");
        assert!(
            matches!(
                refused,
                Err(Error::UrlShape {
                    key: "gateway.base_url",
                    ..
                })
            ),
            "{refused:?}"
        );
    }

    #[test]
    fn a_zero_timeout_is_refused() {
        let refused = resolved("[gateway]\ntimeout = \"0s\"\n");
        assert!(
            matches!(
                refused,
                Err(Error::Zero {
                    key: "gateway.timeout"
                })
            ),
            "{refused:?}"
        );
    }

    #[test]
    fn a_time_zone_the_database_does_not_hold_is_refused() {
        let refused = resolved("[site]\ntime_zone = \"Europe/Atlantis\"\n");
        assert!(matches!(refused, Err(Error::TimeZone)), "{refused:?}");
        let held = resolved("[site]\ntime_zone = \"Europe/Amsterdam\"\n");
        assert!(held.is_ok(), "{held:?}");
    }

    #[test]
    fn a_product_the_family_does_not_have_is_refused() {
        let refused = Config::from_sources(
            Some("[site]\nproducts = [{ id = \"ferrofed\", url = \"https://x.example.org/\" }]\n"),
            &BTreeMap::new(),
        );
        assert!(matches!(refused, Err(Error::Load(_))), "{refused:?}");
    }

    #[test]
    fn an_unknown_key_is_refused() {
        let refused = Config::from_sources(Some("[gateway]\nbase = \"x\"\n"), &BTreeMap::new());
        assert!(matches!(refused, Err(Error::Load(_))), "{refused:?}");
    }
}
