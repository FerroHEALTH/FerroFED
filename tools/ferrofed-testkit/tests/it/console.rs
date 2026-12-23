// SPDX-FileCopyrightText: Cadasto B.V.
// SPDX-License-Identifier: BUSL-1.1

//! The operator console against a running gateway over a stub node: the
//! gateway listens on loopback, the console reaches it over HTTP as the
//! operator signed in at a test provider, and each page renders from the
//! gateway's own answers.
#![allow(
    clippy::panic_in_result_fn,
    reason = "test assertions in tests that return their setup errors"
)]

use std::collections::BTreeMap;
use std::error::Error;
use std::sync::Arc;
use std::time::Duration;

use ferrofed_registry::incident::{Detection, Incident};
use ferrofed_server::federation::Federation;
use ferrofed_server::state::AppState;
use ferrofed_testkit::console_sign_in::{Answer, Provider};
use ferrofed_testkit::issuer::{Claims, Issuer};
use ferrofed_testkit::mock::Server;
use ferrohealth_session::clock::Clock;
use ferrohealth_session::config::session::SessionSection;
use laravel::Application;
use laravel::testing::MakesHttpRequests as _;
use tokio::net::TcpListener;
use url::Url;

/// The issuer the gateway trusts and the operator's token comes from.
pub(crate) const ISSUER: &str = "https://issuer.example.test";

/// The audience the gateway is known by at [`ISSUER`].
pub(crate) const AUDIENCE: &str = "urn:example:ferrofed-under-test";

/// The scope the gateway admits operators with, its `[auth] product_scope`.
pub(crate) const OPERATOR_SCOPE: &str = "__ferrofed.operator";

/// A synthetic `ehr_id` an incident names.
const EHR_ID: &str = "7d44b88c-4199-4bad-97dc-d78268e01398";

/// The registry of one node at `node`, with one registered
/// `creating_system_id`.
fn registry(node: &str) -> String {
    format!(
        "[[organisation]]\nid = \"org-a\"\n\n\
         [[node]]\nid = \"node-a\"\norganisation = \"org-a\"\nsystem_id = \"cdr-a.example.org\"\n\n\
         [[endpoint]]\nid = \"node-a-pub\"\nnode = \"node-a\"\nurl = \"{node}/openehr\"\n\
         connection_type = \"openehr-rest-query\"\nmanaging_organisation = \"org-a\"\n\n\
         [[creating_system]]\ncreating_system_id = \"legacy-a.example.org\"\nendpoint = \"node-a-pub\"\n"
    )
}

/// The gateway's configuration over the registry `document`, trusting
/// `issuer` and admitting operators with [`OPERATOR_SCOPE`], signing with the
/// key in `key_file`.
fn gateway_configuration(
    document: &std::path::Path,
    issuer: &Issuer,
    key_file: &std::path::Path,
) -> Result<String, Box<dyn Error>> {
    let jwks = document.with_file_name("issuer-jwks.json");
    std::fs::write(&jwks, issuer.jwks_json()?)?;
    let jwks = toml::Value::String(jwks.display().to_string());
    let document = toml::Value::String(document.display().to_string());
    let key_file = toml::Value::String(key_file.display().to_string());
    Ok(format!(
        "profile = \"development\"\n\n[registry]\ndocument = {document}\n\n[federation]\nid = \"example-federation\"\nnode_selection = \"ask-all\"\n\n[signing]\nkey_file = {key_file}\njwks_uri = \"https://gw.example.org/.well-known/jwks.json\"\n\n[auth]\nproduct_scope = \"{OPERATOR_SCOPE}\"\n\n[auth.issuer.issuer_issuer]\nissuer = \"{ISSUER}\"\naudience = [\"{AUDIENCE}\"]\njwks_file = {jwks}\n"
    ))
}

/// The session cookie of the console, `Secure` off on loopback.
const SESSION_COOKIE: &str = "ferrofed_console_session";

/// A running gateway over one stub node and the console pointed at it, with
/// one operator signed in.
struct Running {
    /// The stub node, kept so it outlives the gateway.
    _node: Server,
    /// The temporary directory the registry and the signing key live in.
    _dir: tempfile::TempDir,
    /// The test provider the operator signed in at, kept for the session.
    _provider: Provider,
    /// The console.
    app: Application,
    /// The signed-in operator's session cookie.
    session: String,
}

impl Running {
    /// Starts the stub node, the gateway and the console, and signs the
    /// operator in.
    async fn start() -> Result<Self, Box<dyn Error>> {
        let node = Server::start().await;
        let dir = tempfile::tempdir()?;
        let document = dir.path().join("registry.toml");
        std::fs::write(&document, registry(&node.uri()))?;
        let key_file = dir.path().join("signing-key.pem");
        std::fs::write(&key_file, ferrofed_testkit::oauth::Curve::P384.pem()?)?;
        let issuer = Issuer::new(ISSUER)?;
        let text = gateway_configuration(&document, &issuer, &key_file)?;
        // NOTE: no specification governs this: our own design; the settings live across the
        // awaits below, so they are boxed to keep the future small.
        let settings = Box::new(
            ferrofed_server::config::Config::from_sources(Some(&text), &BTreeMap::new())?
                .resolve()?,
        );
        let federation = Federation::load(&settings)?.ok_or("a registry is configured")?;
        let gateway = TcpListener::bind("127.0.0.1:0").await?;
        let gateway_address = gateway.local_addr()?;
        tokio::spawn(ferrohealth_server::serve::serve(
            gateway,
            ferrofed_server::router(
                Arc::new(AppState::with_federation(federation)),
                &settings.server,
            ),
            ferrohealth_health::lifecycle::Lifecycle::default(),
            std::future::pending(),
            Duration::ZERO,
            Duration::from_secs(1),
        ));

        let provider = Provider::start().await?;
        let config = app::config::Config {
            gateway: app::config::Gateway {
                base_url: format!("http://{gateway_address}/"),
                ..app::config::Gateway::default()
            },
            oidc: Some(provider.section()),
            session: SessionSection {
                secure_cookie: false,
                ..SessionSection::default()
            },
            ..app::config::Config::default()
        };
        let console_settings = config.resolve()?;
        let sign_in = app::sign_in::sign_in(&console_settings, Clock::system()).await?;
        let app = app::testing::configure(
            console_settings.server,
            console_settings.site,
            sign_in,
            app::gateway::Gateway::new(&console_settings.gateway)?,
        )
        .create();

        let mut claims = Claims::new(ISSUER, AUDIENCE);
        let scope = claims.scope.take().unwrap_or_default();
        claims.scope = Some(format!("{scope} {OPERATOR_SCOPE}"));
        let token = issuer.mint(&claims)?;
        let begun = app.get("/login?return=%2F").await;
        let location = Url::parse(begun.header("location").ok_or("a redirect")?)?;
        let query: BTreeMap<String, String> = location.query_pairs().into_owned().collect();
        provider
            .answer_grant(
                query.get("nonce").ok_or("a nonce")?,
                Answer {
                    access_token: &token,
                    name: None,
                    expires_in: None,
                    refresh_token: None,
                },
            )
            .await?;
        let state = query.get("state").ok_or("a state")?;
        let back = app
            .get(format!("/auth/callback?code=synthetic-code&state={state}"))
            .with_cookies_from(&begun)
            .await;
        let session = back.cookie(SESSION_COOKIE).ok_or("a session cookie")?;
        Ok(Self {
            _node: node,
            _dir: dir,
            _provider: provider,
            app,
            session,
        })
    }
}

#[tokio::test]
async fn the_overview_renders_from_the_running_gateway() -> Result<(), Box<dyn Error>> {
    let running = Running::start().await?;
    let page = running
        .app
        .get("/")
        .cookie(SESSION_COOKIE, &running.session)
        .await;
    page.assert_ok();
    page.assert_inertia()
        .component("Overview")
        .equals("overview.federation.state", "read")
        .equals("overview.federation.value.organisations.0.id", "org-a")
        .equals(
            "overview.federation.value.organisations.0.nodes.0.systemId",
            "cdr-a.example.org",
        )
        .equals("overview.deployment.state", "read")
        .equals("overview.storedQueries.state", "read")
        .equals("overview.incidents.state", "read");
    Ok(())
}

#[tokio::test]
async fn an_incident_reaches_the_overview_without_its_ehr_id() -> Result<(), Box<dyn Error>> {
    let running = Running::start().await?;
    Incident::EhrIdCollision {
        ehr_id: EHR_ID.parse()?,
        detection: Detection::Index,
        claimants: vec!["node-a-pub".parse()?],
    }
    .emit();
    let page = running
        .app
        .get("/")
        .cookie(SESSION_COOKIE, &running.session)
        .await;
    page.assert_ok();
    page.assert_inertia()
        .equals("overview.incidents.value.open.0.kind", "EhrIdCollision");
    page.assert_dont_see(EHR_ID);
    Ok(())
}
