// SPDX-FileCopyrightText: Cadasto B.V.
// SPDX-License-Identifier: BUSL-1.1

//! The onward credentials each node client sends, and the transports it
//! sends them over.
//!
//! The credentials are basic credentials, `ferrohealth-smart`'s
//! client-credentials grant (§13.1, N25), under the FAPI 2.0 Security
//! Profile where its table says so, as the track of Annex B §B.4a does, with
//! the node's onward lane that exchanges each verified caller's token (RFC
//! 8693), the provider a binding's grant builds, such as the Nuts grant of
//! Annex B §B.4, and the `DPoP` key of a grant whose tokens are bound to one
//! (RFC 9449).
//!
//! A node whose `[credentials]` section names TLS material is reached over a
//! transport of its own, which presents the gateway's client certificate and
//! trusts the section's roots. A grant that uses mutual TLS presents the
//! same certificate to its token endpoint, so a token bound to it travels
//! only over connections that present it (RFC 8705 §3). Such a node is
//! reached over `https` alone.

use std::collections::BTreeMap;
use std::sync::Arc;

use ferrofed_engine::dispatch::SharedCredentials;
use ferrofed_engine::onward::grant::lane::Lane;
use ferrofed_engine::onward::grant::on_behalf::SharedOnBehalf;
use ferrofed_registry::id::EndpointId;
use ferrofed_registry::snapshot::{Endpoint, RegistrySnapshot};
use ferrohealth_smart::client::dpop::DpopKey;
use openehr_its::rest::client::Credentials;

use crate::binding::seam::ProvideError;
use crate::config::settings::{Scheme, Settings};
use ferrofed_engine::onward::upstream::UpstreamToken;
use ferrohealth_server::revocation::{Clearing, RevocationCheck};
use ferrohealth_server::tls_client::TlsClient;
use openehr_its::rest::client::{ReqwestTransport, Transport, TransportError};

/// Why the onward clients of the nodes cannot be built.
#[derive(Debug, thiserror::Error)]
#[non_exhaustive]
pub enum OnwardError {
    /// The HTTP client a node's `oauth` grant sends its token requests
    /// through could not be built.
    #[error("the HTTP client of the token endpoint of {section} could not be built")]
    TokenTransport {
        /// The credentials section.
        section: String,
        /// Why it could not be built; it names no secret.
        #[source]
        source: Box<ferrohealth_smart::client::TokenError>,
    },
    /// A node the gateway presents its TLS client certificate to is not
    /// reached over `https` (RFC 8705).
    #[error(
        "endpoint {endpoint} is not an https URL, and credentials.{endpoint} presents a TLS client certificate to it, which needs TLS under every profile"
    )]
    ClientCertificateOverHttp {
        /// The endpoint.
        endpoint: EndpointId,
    },
    /// The grant a binding added cannot provide its node client.
    #[error(transparent)]
    Provide(#[from] ProvideError),
    /// The HTTP client of a node reached with its own TLS material could
    /// not be built.
    #[error("the HTTP client of endpoint {endpoint} could not be built")]
    NodeTransport {
        /// The endpoint.
        endpoint: EndpointId,
        /// Why it could not be built; it carries no key.
        #[source]
        source: Box<dyn std::error::Error + Send + Sync>,
    },
}

/// The HTTP engine every request to a node and to its token endpoint is
/// sent through: the `reqwest` engine, bounded in what it reads of an answer.
///
/// Its error leaves without the address: a member's address is internal to
/// the federation and its path holds an `ehr_id`, while the causes of an error
/// reach the log and the caller's answer. No specification governs this: our
/// own design.
#[derive(Debug, Clone)]
pub struct NodeTransport(ReqwestTransport);

impl From<ReqwestTransport> for NodeTransport {
    fn from(engine: ReqwestTransport) -> Self {
        Self(engine)
    }
}

#[async_trait::async_trait]
impl Transport for NodeTransport {
    async fn send(
        &self,
        request: http::Request<axum::body::Bytes>,
    ) -> Result<http::Response<axum::body::Bytes>, TransportError> {
        self.0.send(request).await.map_err(unaddressed)
    }
}

/// `error` without the address its `reqwest` cause holds.
fn unaddressed(error: TransportError) -> TransportError {
    let strip = |source: Box<dyn std::error::Error + Send + Sync>| match source
        .downcast::<reqwest::Error>()
    {
        Ok(reported) => Box::new(reported.without_url()),
        Err(other) => other,
    };
    match error {
        TransportError::Timeout { source } => TransportError::Timeout {
            source: strip(source),
        },
        TransportError::Send { source } => TransportError::Send {
            source: strip(source),
        },
        whole @ TransportError::BodyTooLarge { .. } => whole,
    }
}

/// Returns the engine over `builder`: redirects off, `timeout` per request,
/// which a call's deadline only shortens, and at most `limit` bytes read of
/// one answer.
///
/// An answer past `limit` ends the call in `ClientError::AnswerTooLarge`,
/// which the engine reads as the node's answer: `node-error` with its status
/// (§11.1). No specification governs the bound: our own design.
///
/// # Errors
///
/// Returns the `reqwest` error when the client cannot be built.
fn bounded(
    builder: reqwest::ClientBuilder,
    timeout: std::time::Duration,
    limit: usize,
) -> Result<NodeTransport, reqwest::Error> {
    let engine = ReqwestTransport::with_builder_timeout(builder, timeout)?;
    Ok(NodeTransport(engine.with_max_body(limit)))
}

/// Returns the engine over `builder` that `settings` bound: the overall
/// budget as its timeout and `max_node_answer_size` read of one answer.
///
/// # Errors
///
/// Returns the `reqwest` error when the client cannot be built.
pub(crate) fn node_transport(
    builder: reqwest::ClientBuilder,
    settings: &Settings,
) -> Result<NodeTransport, reqwest::Error> {
    bounded(
        builder,
        settings.federation.budget.overall(),
        settings.federation.max_node_answer_bytes.get(),
    )
}

/// What the node clients of one federation send each node to authenticate.
#[derive(Debug)]
pub(crate) struct Onward {
    /// The engine every node request and token request is sent through,
    /// unless its endpoint has one of its own.
    pub(crate) transport: NodeTransport,
    /// The engine of each endpoint whose section names TLS material, which
    /// its node requests and its token requests are sent through.
    pub(crate) transports: BTreeMap<EndpointId, NodeTransport>,
    /// The credentials of each endpoint that sends the same to every
    /// caller: a configured secret or a client-credentials grant.
    pub(crate) credentials: BTreeMap<EndpointId, SharedCredentials>,
    /// The credentials of each endpoint that exchanges each verified
    /// caller's token (RFC 8693).
    pub(crate) on_behalf: BTreeMap<EndpointId, SharedOnBehalf>,
    /// The key each endpoint whose grant binds its tokens with `DPoP`
    /// proves its node requests with (RFC 9449).
    pub(crate) dpop: BTreeMap<EndpointId, Arc<DpopKey>>,
    /// What keeps each node whose section names `trust_roots_file` cleared
    /// for revocation, for as long as its transport lives.
    pub(crate) clearings: Vec<Clearing>,
}

/// The onward credentials of each endpoint that has a `[credentials]`
/// section, as the node clients send them over `engine`.
///
/// Basic credentials are sent as configured. An `oauth` table becomes the
/// token `ferrohealth-smart` obtains with the client credentials grant, one
/// for every caller (§13.1, N25), and a node's `onward` table the lane that
/// gives each verified caller a token of its own (RFC 8693). A grant with a
/// `DPoP` key proves every request to its token endpoint, and its node's
/// client proves every request to the node with the same key.
///
/// An endpoint with TLS material of its own is reached over an engine built
/// with that material, its timeout the overall budget as `engine`'s is.
///
/// # Errors
///
/// Returns [`OnwardError::TokenTransport`] for a token endpoint client that
/// cannot be built, [`OnwardError::ClientCertificateOverHttp`] for a
/// node `registry` declares at an `http` URL that would be presented a client
/// certificate, and [`OnwardError::NodeTransport`] for TLS material no engine can be
/// built with.
pub(crate) fn onward(
    settings: &Settings,
    engine: NodeTransport,
    registry: &RegistrySnapshot,
) -> Result<Onward, OnwardError> {
    let mut credentials = BTreeMap::new();
    let mut on_behalf = BTreeMap::new();
    let mut dpop = BTreeMap::new();
    let (transports, clearings) = transports(settings, registry)?;
    for (endpoint, scheme) in &settings.credentials {
        match scheme {
            Scheme::Oauth { grant, onward, .. } => {
                if let Some(key) = grant.dpop_key() {
                    dpop.insert(endpoint.clone(), Arc::clone(key));
                }
                let shared: SharedCredentials = UpstreamToken::provider(
                    ferrohealth_smart::client::ClientCredentials::clone(grant),
                )
                .map_err(|source| OnwardError::TokenTransport {
                    section: format!("credentials.{endpoint}.credentials.oauth"),
                    source: Box::new(source),
                })?;
                // NOTE: §13.1 N25; under an onward lane the grant's own token carries the
                // gateway's own requests alone, and every caller's goes through the lane.
                if let Some(onward) = onward {
                    let lane: SharedOnBehalf = Arc::new(Lane::new(
                        endpoint.clone(),
                        (onward.lane.onward.clone(), onward.lane.target.clone()),
                        (onward.kind, onward.organisations),
                        Arc::clone(&shared),
                    ));
                    on_behalf.insert(endpoint.clone(), lane);
                }
                credentials.insert(endpoint.clone(), shared);
            }
            Scheme::Basic { user, password } => {
                let shared: SharedCredentials = Arc::new(Credentials::Basic {
                    user: user.clone(),
                    password: password.to_secret_string(),
                });
                credentials.insert(endpoint.clone(), shared);
            }
            Scheme::Binding(grant) => {
                let provided = crate::binding::provide(grant.as_ref(), endpoint, settings)?;
                if let Some(prover) = provided.dpop {
                    dpop.insert(endpoint.clone(), prover);
                }
                credentials.insert(endpoint.clone(), provided.credentials);
            }
        }
    }
    Ok(Onward {
        transport: engine,
        transports,
        credentials,
        on_behalf,
        dpop,
        clearings,
    })
}

/// The engine of each endpoint whose section names TLS material, built with
/// it, refusing one that would present a client certificate to a node
/// `registry` declares at a URL other than `https`, with the clearing of
/// each node whose section names `trust_roots_file`.
fn transports(
    settings: &Settings,
    registry: &RegistrySnapshot,
) -> Result<(BTreeMap<EndpointId, NodeTransport>, Vec<Clearing>), OnwardError> {
    let mut transports = BTreeMap::new();
    let mut clearings = Vec::new();
    for (endpoint, tls) in &settings.onward_tls {
        // NOTE: no specification governs this: our own design; an endpoint the
        // registry lacks is legitimately absent here, and the client build refuses it.
        let declared = registry.endpoint(endpoint).map(Endpoint::url);
        if tls.has_identity()
            && let Some(url) = declared
            && !crate::config::transport::client_certificate(url.as_str())
        {
            return Err(OnwardError::ClientCertificateOverHttp {
                endpoint: endpoint.clone(),
            });
        }
        let (transport, check) = transport(settings, endpoint, tls)?;
        if let (Some(check), Some(url)) = (check, declared)
            && let Some(clearing) = crate::revocation::keep(&check, vec![url.clone()])
        {
            clearings.push(clearing);
        }
        transports.insert(endpoint.clone(), transport);
    }
    Ok((transports, clearings))
}

/// The engine of `endpoint`, presenting and trusting `tls`, with the
/// overall budget as its timeout, as the shared engine has, and the
/// revocation check of the roots of its `trust_roots_file`.
fn transport(
    settings: &Settings,
    endpoint: &EndpointId,
    tls: &TlsClient,
) -> Result<(NodeTransport, Option<RevocationCheck>), OnwardError> {
    let failed = |source: Box<dyn std::error::Error + Send + Sync>| OnwardError::NodeTransport {
        endpoint: endpoint.clone(),
        source,
    };
    let platform = tls
        .platform_config()
        .map_err(|source| failed(Box::new(source)))?;
    // NOTE: no specification governs this: our own design; a node request carries the
    // patient's ehr_id and the credential, so it follows no redirect anywhere the registry does not name.
    let builder =
        platform.apply(reqwest::Client::builder().redirect(reqwest::redirect::Policy::none()));
    let transport = node_transport(builder, settings).map_err(|source| failed(Box::new(source)))?;
    Ok((transport, platform.check().cloned()))
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use std::collections::BTreeMap;

    use super::{NodeTransport, bounded, node_transport, transport};
    use crate::config::Config;
    use crate::config::settings::Settings;
    use ferrofed_registry::id::EndpointId;
    use ferrofed_testkit::kx::{FAMILY_OFFER, KxPeer};
    use ferrohealth_config::tls::TlsClientSection;
    use ferrohealth_server::tls_client::TlsClient;
    use http::StatusCode;
    use openehr_its::rest::client::{Transport, TransportError};
    use rustls::NamedGroup;
    use rustls::crypto::aws_lc_rs::kx_group;
    use tokio::io::{AsyncReadExt as _, AsyncWriteExt as _};

    type TestResult = Result<(), Box<dyn std::error::Error>>;

    /// A server that answers one request `200` with a chunked body that
    /// never ends, and returns its address.
    async fn endless() -> Result<std::net::SocketAddr, Box<dyn std::error::Error>> {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await?;
        let address = listener.local_addr()?;
        tokio::spawn(async move {
            let Ok((mut stream, _)) = listener.accept().await else {
                return;
            };
            let mut request = [0_u8; 4096];
            let _read = stream.read(&mut request).await;
            let head = "HTTP/1.1 200 OK\r\ncontent-type: application/json\r\ntransfer-encoding: chunked\r\n\r\n";
            if stream.write_all(head.as_bytes()).await.is_err() {
                return;
            }
            let chunk = format!("{:x}\r\n{}\r\n", 4096, " ".repeat(4096));
            while stream.write_all(chunk.as_bytes()).await.is_ok() {}
        });
        Ok(address)
    }

    #[tokio::test]
    #[expect(
        clippy::panic_in_result_fn,
        reason = "a test asserts, and returns its setup errors"
    )]
    async fn an_answer_without_end_is_dropped_at_the_bound() -> TestResult {
        let address = endless().await?;
        let transport = bounded(
            reqwest::Client::builder(),
            Duration::from_secs(10),
            64 * 1024,
        )?;
        let request =
            http::Request::get(format!("http://{address}/v1/ehr")).body(axum::body::Bytes::new())?;
        let started = std::time::Instant::now();
        let Err(error) = transport.send(request).await else {
            return Err("an endless answer was read whole".into());
        };
        let TransportError::BodyTooLarge { status, limit } = error else {
            return Err(format!("the read ended before the bound: {error}").into());
        };
        assert_eq!((StatusCode::OK, 64 * 1024), (status, limit));
        assert!(
            started.elapsed() < Duration::from_secs(5),
            "the read stopped at the bound, not at the engine's timeout"
        );
        Ok(())
    }

    /// The settings of a development gateway.
    fn settings() -> Result<Settings, Box<dyn std::error::Error>> {
        let text = "profile = \"development\"\n\n[audit]\ndestination = \"log\"\n";
        Ok(Config::from_sources(Some(text), &BTreeMap::new())?.resolve()?)
    }

    /// Sends one `GET` through `transport` to `https://localhost` at the
    /// port of `peer`, and returns the answer's status, `None` when the
    /// call failed, with the group the peer recorded.
    async fn agreed_by(
        transport: &NodeTransport,
        peer: &KxPeer,
    ) -> Result<(Option<StatusCode>, Option<NamedGroup>), Box<dyn std::error::Error>> {
        let url = format!("https://localhost:{}/v1/ehr", peer.address().port());
        let status = transport
            .send(http::Request::get(url).body(axum::body::Bytes::new())?)
            .await
            .ok()
            .map(|answer| answer.status());
        let group = peer
            .agreed(0)
            .map_err(|seen| format!("the peer recorded {seen} connections"))?;
        Ok((status, group))
    }

    /// The shared node engine over the process default `command::run`
    /// installs, which trusts no root the peer's certificate
    /// chains to, so each call ends after the key exchange.
    async fn agreed_by_the_shared_engine(
        peer: &KxPeer,
    ) -> Result<(Option<StatusCode>, Option<NamedGroup>), Box<dyn std::error::Error>> {
        crate::command::install_family_provider();
        let engine = node_transport(reqwest::Client::builder(), &settings()?)?;
        agreed_by(&engine, peer).await
    }

    /// The engine of an endpoint whose TLS table trusts the peer's
    /// certificate, which publishes no revocation service.
    async fn agreed_by_an_endpoint_engine(
        peer: &KxPeer,
    ) -> Result<(Option<StatusCode>, Option<NamedGroup>), Box<dyn std::error::Error>> {
        let dir = tempfile::tempdir()?;
        let roots = dir.path().join("roots.pem");
        std::fs::write(&roots, peer.certificate())?;
        let section = TlsClientSection {
            trust_roots_without_revocation_file: Some(roots),
            ..TlsClientSection::default()
        };
        let tls = TlsClient::read("registry.endpoint.node-a.tls", &section)?;
        let (engine, _check) = transport(&settings()?, &EndpointId::new("node-a")?, &tls)?;
        agreed_by(&engine, peer).await
    }

    #[tokio::test]
    #[expect(
        clippy::panic_in_result_fn,
        reason = "a test asserts, and returns its setup errors"
    )]
    async fn the_shared_node_engine_prefers_x25519mlkem768() -> TestResult {
        let peer = KxPeer::start(vec![kx_group::X25519, kx_group::X25519MLKEM768])?;
        assert_eq!(
            (None, Some(NamedGroup::X25519MLKEM768)),
            agreed_by_the_shared_engine(&peer).await?
        );
        assert_eq!(Ok(FAMILY_OFFER.to_vec()), peer.offered(0));
        Ok(())
    }

    #[tokio::test]
    #[expect(
        clippy::panic_in_result_fn,
        reason = "a test asserts, and returns its setup errors"
    )]
    async fn the_shared_node_engine_agrees_on_x25519_with_a_classical_only_peer() -> TestResult {
        let peer = KxPeer::start(vec![kx_group::X25519])?;
        assert_eq!(
            (None, Some(NamedGroup::X25519)),
            agreed_by_the_shared_engine(&peer).await?
        );
        Ok(())
    }

    #[tokio::test]
    #[expect(
        clippy::panic_in_result_fn,
        reason = "a test asserts, and returns its setup errors"
    )]
    async fn an_endpoint_engine_prefers_x25519mlkem768() -> TestResult {
        let peer = KxPeer::start(vec![kx_group::X25519, kx_group::X25519MLKEM768])?;
        assert_eq!(
            (
                Some(StatusCode::NO_CONTENT),
                Some(NamedGroup::X25519MLKEM768)
            ),
            agreed_by_an_endpoint_engine(&peer).await?
        );
        assert_eq!(Ok(FAMILY_OFFER.to_vec()), peer.offered(0));
        Ok(())
    }

    #[tokio::test]
    #[expect(
        clippy::panic_in_result_fn,
        reason = "a test asserts, and returns its setup errors"
    )]
    async fn an_endpoint_engine_connects_to_a_classical_only_peer() -> TestResult {
        let peer = KxPeer::start(vec![kx_group::X25519])?;
        assert_eq!(
            (Some(StatusCode::NO_CONTENT), Some(NamedGroup::X25519)),
            agreed_by_an_endpoint_engine(&peer).await?
        );
        Ok(())
    }

    #[tokio::test]
    #[expect(
        clippy::panic_in_result_fn,
        reason = "a test asserts, and returns its setup errors"
    )]
    async fn an_endpoint_engine_verifies_an_ml_dsa_chain_to_its_trust_roots() -> TestResult {
        let peer = KxPeer::start_ml_dsa(vec![kx_group::X25519MLKEM768])?;
        assert_eq!(
            (
                Some(StatusCode::NO_CONTENT),
                Some(NamedGroup::X25519MLKEM768)
            ),
            agreed_by_an_endpoint_engine(&peer).await?
        );
        Ok(())
    }

    /// The variable the child of the platform-root case reads the ML-DSA
    /// peer's port from.
    #[cfg(target_os = "linux")]
    const PLATFORM_PEER: &str = "FERROFED_TEST_PLATFORM_PEER";

    /// The child of the platform-root case: the engine of a table that names
    /// no root, so the platform's verifier decides, calls the peer once.
    #[cfg(target_os = "linux")]
    #[tokio::test]
    #[ignore = "run in a child process whose SSL_CERT_FILE names the peer's root, by the case below"]
    #[expect(
        clippy::panic_in_result_fn,
        reason = "a test asserts, and returns its setup errors"
    )]
    #[expect(
        clippy::disallowed_methods,
        reason = "the parent test names the peer's port through the child process's environment"
    )]
    async fn the_platform_root_child() -> TestResult {
        let port = std::env::var(PLATFORM_PEER)?;
        let tls = TlsClient::read("registry.endpoint.node-a.tls", &TlsClientSection::default())?;
        let (engine, check) = transport(&settings()?, &EndpointId::new("node-a")?, &tls)?;
        assert!(
            check.is_none(),
            "a table with no trust_roots_file has no check"
        );
        let url = format!("https://localhost:{port}/v1/ehr");
        let answer = engine
            .send(http::Request::get(url).body(axum::body::Bytes::new())?)
            .await?;
        assert_eq!(StatusCode::NO_CONTENT, answer.status());
        Ok(())
    }

    /// Runs [`the_platform_root_child`] in a child process whose platform
    /// store is the PEM `roots`, against `peer`, and returns whether it
    /// passed with the child's output.
    #[cfg(target_os = "linux")]
    async fn platform_child(
        peer: &KxPeer,
        roots: &str,
    ) -> Result<(bool, String), Box<dyn std::error::Error>> {
        let dir = tempfile::tempdir()?;
        let file = dir.path().join("platform-roots.pem");
        std::fs::write(&file, roots)?;
        let child = module_path!()
            .split_once("::")
            .map(|(_, path)| format!("{path}::the_platform_root_child"))
            .ok_or("the module path names the crate")?;
        let output = tokio::process::Command::new(std::env::current_exe()?)
            .args([
                child.as_str(),
                "--exact",
                "--ignored",
                "--nocapture",
                "--test-threads=1",
            ])
            .env("SSL_CERT_FILE", &file)
            .env_remove("SSL_CERT_DIR")
            .env(PLATFORM_PEER, peer.address().port().to_string())
            .output()
            .await?;
        let stdout = String::from_utf8_lossy(&output.stdout).into_owned();
        let passed = output.status.success() && stdout.contains("1 passed");
        Ok((
            passed,
            format!("{stdout}{}", String::from_utf8_lossy(&output.stderr)),
        ))
    }

    /// RFC 9881, draft-ietf-tls-mldsa-06: on Linux the platform verifier
    /// is webpki over the provider's algorithms, so an engine whose table
    /// names no root verifies a chain whose every key is ML-DSA-65 to a
    /// platform root. The root reaches the platform store through
    /// `SSL_CERT_FILE` in a child process, since the verifier reads the
    /// store once per process; a child whose store holds another ML-DSA
    /// root is refused, so the root came from that store.
    #[cfg(target_os = "linux")]
    #[tokio::test]
    #[expect(
        clippy::panic_in_result_fn,
        reason = "a test asserts, and returns its setup errors"
    )]
    async fn an_engine_with_no_configured_root_verifies_an_ml_dsa_chain_to_a_platform_root()
    -> TestResult {
        let peer = KxPeer::start_ml_dsa(vec![kx_group::X25519MLKEM768])?;
        let (passed, output) = platform_child(&peer, peer.certificate()).await?;
        assert!(passed, "{output}");
        assert_eq!(Ok(Some(NamedGroup::X25519MLKEM768)), peer.agreed(0));
        assert_eq!(1, peer.served());

        let other = KxPeer::start_ml_dsa(vec![kx_group::X25519MLKEM768])?;
        let refused = KxPeer::start_ml_dsa(vec![kx_group::X25519MLKEM768])?;
        let (passed, output) = platform_child(&refused, other.certificate()).await?;
        assert!(
            !passed,
            "a root the store does not hold is refused: {output}"
        );
        assert_eq!(Ok(Some(NamedGroup::X25519MLKEM768)), refused.agreed(0));
        assert_eq!(0, refused.served());
        Ok(())
    }

    /// Asks a member at `base` for an EHR and returns the failure, which holds
    /// neither the member's address nor the `ehr_id`.
    async fn failure_without_its_address(base: &str, timeout: Duration) -> TransportError {
        let engine = bounded(reqwest::Client::builder(), timeout, 1024).expect("an engine");
        let request = http::Request::get(format!("{base}/member-path/ehr/EHR-ID-IN-ADDRESS"))
            .body(axum::body::Bytes::new())
            .expect("a request");
        let failure = engine.send(request).await.expect_err("the call fails");
        let told = format!("{failure:?} {}", crate::chain(&failure));
        assert!(!told.contains("EHR-ID-IN-ADDRESS"), "{told}");
        assert!(!told.contains("member-path"), "{told}");
        failure
    }

    #[tokio::test]
    async fn a_member_out_of_reach_is_told_without_its_address() {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
            .await
            .expect("a port");
        let base = format!("http://{}", listener.local_addr().expect("an address"));
        drop(listener);
        let failure = failure_without_its_address(&base, Duration::from_secs(30)).await;
        assert!(
            matches!(failure, TransportError::Send { .. }),
            "{failure:?}"
        );
    }

    #[tokio::test]
    async fn a_member_that_is_too_slow_is_told_without_its_address() {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
            .await
            .expect("a port that accepts and never answers");
        let base = format!("http://{}", listener.local_addr().expect("an address"));
        let failure = failure_without_its_address(&base, Duration::from_millis(50)).await;
        assert!(
            matches!(failure, TransportError::Timeout { .. }),
            "{failure:?}"
        );
    }
}
