// SPDX-FileCopyrightText: Cadasto B.V.
// SPDX-License-Identifier: BUSL-1.1

//! The console a test drives: signed in at the testkit's OpenID Provider and
//! calling a `wiremock` gateway.

use std::collections::BTreeMap;
use std::error::Error;

use app::config::{Config, Gateway as GatewaySection, Server};
use app::gateway::Gateway;
use app::sign_in::sign_in;
use ferrofed_testkit::console_sign_in::{Answer, Provider};
use ferrohealth_secret::secret_url::SecretUrl;
use ferrohealth_session::clock::Clock;
use ferrohealth_session::config::oidc::OidcSection;
use ferrohealth_session::config::session::SessionSection;
use laravel::Application;
use laravel::testing::{MakesHttpRequests as _, TestResponse};
use url::Url;
use wiremock::matchers::{method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

use crate::served::{Listener, guard};

/// The synthetic access token every test operator signs in with.
pub(crate) const ACCESS: &str = "synthetic-operator-access-token";

/// The synthetic refresh token a test operator's sign-in leaves.
pub(crate) const REFRESH: &str = "synthetic-operator-refresh-token";

/// The session cookie of the console, `Secure` off on loopback.
pub(crate) const SESSION_COOKIE: &str = "ferrofed_console_session";

/// The cookie of Laravel's session, which carries a flashed outcome to the
/// next page.
pub(crate) const LARAVEL_SESSION_COOKIE: &str = "laravel_session";

/// The invented `ehr_id` the incidents fixture names, which no page shows.
pub(crate) const FIXTURE_EHR_ID: &str = "7d44b88c-4199-4bad-97dc-d78268e01398";

/// The id of the query `query.json` records, the newest of `queries.json`.
pub(crate) const FIXTURE_QUERY_ID: &str = "0b7e5c1a-2f4d-4c8e-9a61-3d5f7e9b1c20";

/// The gateway fixture `name`, as the stub gateway of the browser suite
/// serves it too.
pub(crate) fn fixture(name: &str) -> Result<String, Box<dyn Error>> {
    let file = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/gateway")
        .join(name);
    Ok(std::fs::read_to_string(file)?)
}

/// A console signed in at a test provider, over a `wiremock` gateway.
pub(crate) struct Console {
    /// The app.
    pub(crate) app: Application,
    /// The provider.
    pub(crate) provider: Provider,
    /// The gateway.
    pub(crate) gateway: MockServer,
}

impl Console {
    /// A console whose provider and gateway are fresh.
    pub(crate) async fn start() -> Result<Self, Box<dyn Error>> {
        let gateway = MockServer::start().await;
        let base = format!("{}/", gateway.uri());
        Self::over(gateway, base, None, Server::default()).await
    }

    /// A console whose provider and gateway are fresh, behind a proxy in
    /// `10.0.0.0/8`.
    pub(crate) async fn proxied() -> Result<Self, Box<dyn Error>> {
        let gateway = MockServer::start().await;
        let base = format!("{}/", gateway.uri());
        let server = Server {
            trusted_proxies: vec!["10.0.0.0/8".parse()?],
        };
        Self::over(gateway, base, None, server).await
    }

    /// A console whose provider and gateway are fresh, with `admin` as the
    /// gateway's admin listener.
    pub(crate) async fn with_admin(admin: &MockServer) -> Result<Self, Box<dyn Error>> {
        guard(admin, Listener::Admin).await;
        let gateway = MockServer::start().await;
        let base = format!("{}/", gateway.uri());
        Self::over(
            gateway,
            base,
            Some(format!("{}/", admin.uri())),
            Server::default(),
        )
        .await
    }

    /// A console whose gateway address answers nothing: a loopback port
    /// bound and released again.
    pub(crate) async fn unreachable() -> Result<Self, Box<dyn Error>> {
        let released = std::net::TcpListener::bind("127.0.0.1:0")?.local_addr()?;
        Self::over(
            MockServer::start().await,
            format!("http://{released}/"),
            None,
            Server::default(),
        )
        .await
    }

    /// A console whose calls go to `base` and its admin calls to `admin`,
    /// with `gateway` kept beside it, behind the proxies of `server`.
    async fn over(
        gateway: MockServer,
        base: String,
        admin: Option<String>,
        server: Server,
    ) -> Result<Self, Box<dyn Error>> {
        guard(&gateway, Listener::Client).await;
        let provider = Provider::start().await?;
        let config = Config {
            server,
            gateway: GatewaySection {
                base_url: base,
                admin_url: admin,
                ..GatewaySection::default()
            },
            oidc: Some(OidcSection {
                end_session_endpoint: Some(SecretUrl::new(format!("{}/logout", provider.uri()))),
                post_logout_redirect_uri: Some(SecretUrl::new("http://127.0.0.1:3000/signed-out")),
                ..provider.section()
            }),
            session: SessionSection {
                secure_cookie: false,
                ..SessionSection::default()
            },
            ..Config::default()
        };
        let settings = config.resolve()?;
        let sign_in = sign_in(&settings, Clock::system()).await?;
        let app = app::testing::configure(
            settings.server,
            settings.site,
            sign_in,
            Gateway::new(&settings.gateway)?,
        )
        .create();
        Ok(Self {
            app,
            provider,
            gateway,
        })
    }

    /// Mounts every fixture at its path on the gateway.
    pub(crate) async fn serve_fixtures(&self) -> Result<(), Box<dyn Error>> {
        for (verb, at, name) in [
            ("OPTIONS", "/", "options.json"),
            ("GET", "/operator/dependencies", "dependencies.json"),
            ("GET", "/operator/incidents", "incidents.json"),
            ("GET", "/operator/deployment", "deployment.json"),
            ("GET", "/operator/stored-queries", "stored-queries.json"),
            ("GET", "/operator/queries", "queries.json"),
            ("GET", "/operator/nodes", "nodes.json"),
            ("GET", "/operator/creating-systems", "creating-systems.json"),
            ("GET", "/operator/consent", "consent.json"),
            ("GET", "/operator/audit", "audit.json"),
            ("GET", "/operator/trust", "trust.json"),
            ("GET", "/operator/audit/AR-5591-0213", "audit-record.json"),
            (
                "GET",
                &format!("/operator/queries/{FIXTURE_QUERY_ID}"),
                "query.json",
            ),
        ] {
            Mock::given(method(verb))
                .and(path(at))
                .respond_with(
                    ResponseTemplate::new(200).set_body_raw(fixture(name)?, "application/json"),
                )
                .mount(&self.gateway)
                .await;
        }
        Ok(())
    }

    /// Signs an operator in and returns the session cookie's value, with
    /// every answer of the flow for a test that inspects them.
    pub(crate) async fn sign_in(&self) -> Result<(String, Vec<TestResponse>), Box<dyn Error>> {
        let begun = self.app.get("/login?return=%2F").await;
        let location = Url::parse(begun.header("location").ok_or("a redirect")?)?;
        let query: BTreeMap<String, String> = location.query_pairs().into_owned().collect();
        let nonce = query.get("nonce").ok_or("a nonce")?;
        let state = query.get("state").ok_or("a state")?;
        self.provider
            .answer_grant(
                nonce,
                Answer {
                    access_token: ACCESS,
                    name: Some("Synthetic Operator"),
                    expires_in: None,
                    refresh_token: Some(REFRESH),
                },
            )
            .await?;
        let back = self
            .app
            .get(format!("/auth/callback?code=synthetic-code&state={state}"))
            .with_cookies_from(&begun)
            .await;
        let session = back.cookie(SESSION_COOKIE).ok_or("a session cookie")?;
        Ok((session, vec![begun, back]))
    }
}

/// Everything `response` carries: its status, every header and its body.
pub(crate) fn carried(response: &TestResponse) -> String {
    let headers: Vec<String> = response
        .headers()
        .iter()
        .map(|(name, value)| format!("{name}: {}", String::from_utf8_lossy(value.as_bytes())))
        .collect();
    format!(
        "{}\n{}\n{}",
        response.status(),
        headers.join("\n"),
        response.text()
    )
}

/// The table of every code the gateway refuses with, which the gateway's own
/// tests hold to its codes.
const CODES: &str = include_str!("../../../../website/book/src/integrate/errors.md");

/// A refusal of the gateway: `status` with the RFC 9457 problem of `code`,
/// as `error::body` of the gateway writes it.
///
/// # Panics
/// Panics for a code the gateway does not answer with `status`, since a test
/// over an answer it never gives says nothing.
pub(crate) fn refusal(status: u16, code: &str) -> ResponseTemplate {
    let row = format!("| <a id=\"{code}\"></a>`{code}` | {status} |");
    assert!(
        CODES.contains(&row),
        "the gateway answers no {status} {code}"
    );
    ResponseTemplate::new(status).set_body_raw(
        format!(
            r#"{{"type":"https://ferrofed.eu/docs/integrate/errors.html#{code}","title":"Refused","status":{status},"detail":"refused","code":"{code}"}}"#
        ),
        "application/problem+json",
    )
}
