// SPDX-FileCopyrightText: Cadasto B.V.
// SPDX-License-Identifier: BUSL-1.1

//! The PIXm resolver against a stub PIX Manager: one ITI-83 call per Manager
//! with a `targetSystem` per member, the member's `ehr_id` read from its
//! domain, the unknown patient as `Unknown` (N6), every failure as
//! `Unavailable` so the query fails closed (§11.3 covers only an answered
//! lookup; no specification governs this: our own design), and the patient
//! identifier carried to the Manager only (§5.2, §5.4.1, N3, N33, Annex A.1).
#![allow(
    clippy::expect_used,
    reason = "fixture builders fail the test they serve on an impossible value"
)]

use std::collections::BTreeMap;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, Instant};

use ferrofed_identity::ihe::pixm::{ManagerConfig, PixmConfigError, PixmResolver};
use ferrofed_identity::role::behalf::OnBehalfOf;
use ferrofed_identity::role::patient::{IdentifierNamespace, PatientRef};
use ferrofed_identity::role::resolver::{Resolution, Resolver, ResolverError};
use ferrofed_registry::id::NodeId;
use ferrofed_testkit::mock::Server;
use ferrohealth_secret::secret_url::SecretUrl;
use ferrohealth_smart::client::outbound::OutboundClient;
use ferrohealth_smart::config::ServerTls;
use ferrohealth_smart::config::credentials::OauthSection;
use ihe_iti::pixm::Invocation;
use secrecy::SecretString;
use wiremock::matchers::{body_string_contains, header, method, path, query_param};
use wiremock::{Mock, Request, Respond, ResponseTemplate};

use crate::support::registry;

/// The synthetic patient identifier, never to reach anything but the Manager.
const SENTINEL: &str = "SENTINEL-PIX-43";

/// The client's issuing namespace, and the PIX assigning authority it maps to.
const NAMESPACE: &str = "2.999.1";
const SOURCE_SYSTEM: &str = "urn:oid:2.999.1";

/// The `ehr_id` domains of node A and node B at the Manager.
const DOMAIN_A: &str = "urn:oid:2.999.10";
const DOMAIN_B: &str = "urn:oid:2.999.20";

/// The patient's `ehr_id` at node A and at node B.
const EHR_A: &str = "2222aaaa-2222-4222-8222-222222222222";
const EHR_B: &str = "1111bbbb-1111-4111-8111-111111111111";

const OPERATION: &str = "/fhir/Patient/$ihe-pix";
const FHIR_JSON: &str = "application/fhir+json";

fn node(id: &str) -> NodeId {
    NodeId::new(id).expect("a node id")
}

fn patient() -> PatientRef {
    PatientRef::new(
        IdentifierNamespace::new(NAMESPACE).expect("a namespace"),
        SecretString::from(SENTINEL),
    )
    .expect("a patient reference")
}

fn members(pairs: &[(&str, &str)]) -> BTreeMap<NodeId, String> {
    pairs
        .iter()
        .map(|(member, domain)| (node(member), (*domain).to_owned()))
        .collect()
}

fn namespaces() -> BTreeMap<IdentifierNamespace, String> {
    BTreeMap::from([(
        IdentifierNamespace::new(NAMESPACE).expect("a namespace"),
        SOURCE_SYSTEM.to_owned(),
    )])
}

/// How a test's gateway authenticates to the stub Manager.
enum Auth {
    /// The transport alone.
    None,
    /// HTTP Basic with this user and password.
    Basic(&'static str, &'static str),
    /// The client credentials grant of the token endpoint at this URL.
    Grant(String),
}

fn manager(server: &Server, auth: Auth, pairs: &[(&str, &str)]) -> ManagerConfig {
    let mut endpoint = ferrofed_testkit::outbound::endpoint(&format!("{}/fhir/", server.uri()));
    match auth {
        Auth::None => {}
        Auth::Basic(user, password) => {
            user.clone_into(&mut endpoint.credentials.user);
            endpoint.credentials.password = Some(SecretString::from(password));
        }
        Auth::Grant(token_endpoint) => {
            endpoint.credentials.oauth = Some(OauthSection {
                token_endpoint: SecretUrl::new(token_endpoint),
                client_id: "ferrofed".to_owned(),
                client_secret: Some(SecretString::from("synthetic-client-secret")),
                ..OauthSection::default()
            });
        }
    }
    ManagerConfig {
        client: OutboundClient::build(&endpoint, "pixm.manager.endpoint", &ServerTls)
            .expect("the outbound client builds"),
        members: members(pairs),
        invocation: Invocation::Get,
    }
}

/// The resolver over one stub Manager serving both members.
fn resolver(server: &Server) -> PixmResolver {
    PixmResolver::from_config(
        vec![manager(
            server,
            Auth::None,
            &[("node-a", DOMAIN_A), ("node-b", DOMAIN_B)],
        )],
        namespaces(),
        &registry(),
    )
    .expect("the resolver builds")
}

/// A `Parameters` answer with one `targetIdentifier` per `(domain, value)`.
fn parameters(identifiers: &[(&str, &str)]) -> String {
    let parameter: Vec<String> = identifiers
        .iter()
        .map(|(system, value)| {
            format!(
                r#"{{"name":"targetIdentifier","valueIdentifier":{{"system":"{system}","value":"{value}"}}}}"#
            )
        })
        .collect();
    format!(
        r#"{{"resourceType":"Parameters","parameter":[{}]}}"#,
        parameter.join(",")
    )
}

async fn stub(status: u16, body: impl Into<String>) -> Server {
    let server = Server::start().await;
    Mock::given(method("GET"))
        .and(path(OPERATION))
        .respond_with(
            ResponseTemplate::new(status).set_body_raw(body.into().into_bytes(), FHIR_JSON),
        )
        .mount(&server)
        .await;
    server
}

fn soon() -> Instant {
    Instant::now() + Duration::from_secs(5)
}

async fn resolve(resolver: &PixmResolver) -> BTreeMap<NodeId, Resolution> {
    resolver
        .resolve(
            &patient(),
            &[node("node-a"), node("node-b")],
            &OnBehalfOf::Gateway,
            soon(),
        )
        .await
}

fn resolved_at(resolutions: &BTreeMap<NodeId, Resolution>, member: &str) -> Option<String> {
    match resolutions.get(&node(member)) {
        Some(Resolution::Resolved(records)) => Some(records.current()?.as_str().to_owned()),
        _ => None,
    }
}

/// Every record `member` holds, with the current one when there is one.
fn records_at(
    resolutions: &BTreeMap<NodeId, Resolution>,
    member: &str,
) -> Option<(Vec<String>, Option<String>)> {
    match resolutions.get(&node(member)) {
        Some(Resolution::Resolved(records)) => Some((
            records.iter().map(|id| id.as_str().to_owned()).collect(),
            records.current().map(|id| id.as_str().to_owned()),
        )),
        _ => None,
    }
}

/// A second `ehr_id` of the patient at node-a.
const EHR_A2: &str = "3333cccc-3333-4333-8333-333333333333";

fn is_unknown(resolutions: &BTreeMap<NodeId, Resolution>, member: &str) -> bool {
    matches!(resolutions.get(&node(member)), Some(Resolution::Unknown))
}

fn is_unavailable(resolutions: &BTreeMap<NodeId, Resolution>, member: &str) -> bool {
    matches!(
        resolutions.get(&node(member)),
        Some(Resolution::Unavailable(_))
    )
}

/// Every error message in the chain of every outcome, joined.
fn rendered(resolutions: &BTreeMap<NodeId, Resolution>) -> String {
    let mut text = format!("{resolutions:?}");
    for resolution in resolutions.values() {
        if let Resolution::Unavailable(error) = resolution {
            let mut current: Option<&dyn std::error::Error> = Some(error);
            while let Some(error) = current {
                text.push_str(&error.to_string());
                current = error.source();
            }
        }
    }
    text
}

// conformance: CP-3
#[tokio::test]
async fn one_call_resolves_the_patient_at_every_member_by_its_domain() {
    let server = stub(200, parameters(&[(DOMAIN_A, EHR_A), (DOMAIN_B, EHR_B)])).await;

    let resolutions = resolve(&resolver(&server)).await;
    assert_eq!(Some(EHR_A.to_owned()), resolved_at(&resolutions, "node-a"));
    assert_eq!(Some(EHR_B.to_owned()), resolved_at(&resolutions, "node-b"));

    let requests = server.received_requests().await.expect("recording is on");
    assert_eq!(
        1,
        requests.len(),
        "one ITI-83 call per PIX Manager, with every member's domain"
    );
    let pairs: Vec<(String, String)> = requests
        .first()
        .expect("one request")
        .url
        .query_pairs()
        .into_owned()
        .collect();
    assert_eq!(
        vec![
            (
                "sourceIdentifier".to_owned(),
                format!("{SOURCE_SYSTEM}|{SENTINEL}")
            ),
            ("targetSystem".to_owned(), DOMAIN_A.to_owned()),
            ("targetSystem".to_owned(), DOMAIN_B.to_owned()),
        ],
        pairs,
        "the namespace maps to the PIX assigning authority, and each member's ehr_id domain is a targetSystem (Annex A.1)"
    );
}

// conformance: CP-3
#[tokio::test]
async fn a_member_whose_domain_holds_nothing_does_not_know_the_patient() {
    let server = stub(200, parameters(&[(DOMAIN_A, EHR_A)])).await;
    let resolutions = resolve(&resolver(&server)).await;
    assert_eq!(Some(EHR_A.to_owned()), resolved_at(&resolutions, "node-a"));
    assert!(
        is_unknown(&resolutions, "node-b"),
        "no identifier in the member's domain is an unknown patient there (N6): {resolutions:?}"
    );
}

// conformance: CP-3
#[tokio::test]
async fn an_unknown_patient_is_unknown_at_every_member() {
    let not_found =
        r#"{"resourceType":"OperationOutcome","issue":[{"severity":"error","code":"not-found"}]}"#;
    let server = stub(404, not_found).await;
    let resolutions = resolve(&resolver(&server)).await;
    assert!(
        is_unknown(&resolutions, "node-a") && is_unknown(&resolutions, "node-b"),
        "the profile's not-found answer is not an outage (§2:3.83.4.2.2.2, N6): {resolutions:?}"
    );
}

#[tokio::test]
async fn an_outage_is_unavailable_and_says_nothing_of_the_patient() {
    let server = stub(500, format!("internal error for {SENTINEL}")).await;
    let resolutions = resolve(&resolver(&server)).await;
    assert!(
        is_unavailable(&resolutions, "node-a") && is_unavailable(&resolutions, "node-b"),
        "a failed exchange fails closed, never reads as unknown (§11.3, N6): {resolutions:?}"
    );
    assert!(
        !rendered(&resolutions).contains(SENTINEL),
        "no outcome, error or source carries the identifier"
    );
}

#[tokio::test]
async fn a_manager_slower_than_the_deadline_is_unavailable() {
    let server = Server::start().await;
    Mock::given(method("GET"))
        .and(path(OPERATION))
        .respond_with(
            ResponseTemplate::new(200)
                .set_body_raw(parameters(&[]).into_bytes(), FHIR_JSON)
                .set_delay(Duration::from_secs(5)),
        )
        .mount(&server)
        .await;
    let resolutions = resolver(&server)
        .resolve(
            &patient(),
            &[node("node-a"), node("node-b")],
            &OnBehalfOf::Gateway,
            Instant::now() + Duration::from_millis(150),
        )
        .await;
    assert!(
        matches!(
            resolutions.get(&node("node-a")),
            Some(Resolution::Unavailable(ResolverError::DeadlineExceeded))
        ),
        "the resolution budget bounds the exchange: {resolutions:?}"
    );
}

/// A recorder that never accepts, as a spool whose disk stalled does not.
struct Stalled;

#[async_trait::async_trait]
impl ihe_atna::balp::AuditRecorder for Stalled {
    async fn record(
        &self,
        _exchange: ihe_atna::balp::Exchange,
    ) -> Result<(), ihe_atna::balp::AuditError> {
        std::future::pending().await
    }
}

#[tokio::test]
async fn an_answer_whose_record_is_not_stored_by_the_deadline_is_unavailable_in_time() {
    let server = stub(200, parameters(&[(DOMAIN_A, EHR_A), (DOMAIN_B, EHR_B)])).await;
    let recorder: Arc<dyn ihe_atna::balp::AuditRecorder> = Arc::new(Stalled);
    let budget = Duration::from_millis(300);
    let asked = Instant::now();
    let resolutions = resolver(&server)
        .audited(&recorder)
        .resolve(
            &patient(),
            &[node("node-a"), node("node-b")],
            &OnBehalfOf::Gateway,
            asked + budget,
        )
        .await;
    assert!(
        asked.elapsed() < budget + Duration::from_secs(3),
        "{:?}",
        asked.elapsed()
    );
    assert!(is_unavailable(&resolutions, "node-a"), "{resolutions:?}");
    assert!(is_unavailable(&resolutions, "node-b"), "{resolutions:?}");
    let text = rendered(&resolutions);
    assert!(text.contains("audit record was not stored"), "{text}");
    assert!(!text.contains(SENTINEL), "{text}");
}

#[tokio::test]
async fn two_ehr_ids_in_one_domain_are_two_records_and_neither_is_the_current_one() {
    let server = stub(
        200,
        parameters(&[(DOMAIN_A, EHR_A), (DOMAIN_A, EHR_A2), (DOMAIN_A, EHR_A)]),
    )
    .await;
    let resolutions = resolve(&resolver(&server)).await;
    assert_eq!(
        Some((vec![EHR_A.to_owned(), EHR_A2.to_owned()], None)),
        records_at(&resolutions, "node-a"),
        "each is read, a repeated one counts once, and no write may pick one: {resolutions:?}"
    );
}

// NOTE: FHIR R4 identifier-use: `old` is "no longer considered valid"; no specification says what
// a gateway does with it (#2602): our own design, the member is not read.
#[tokio::test]
async fn an_ehr_id_stated_as_old_leaves_the_member_unread_whatever_stands_beside_it() {
    let old = format!(
        r#"{{"name":"targetIdentifier","valueIdentifier":{{"use":"old","system":"{DOMAIN_A}","value":"{EHR_A}"}}}}"#
    );
    let current = format!(
        r#"{{"name":"targetIdentifier","valueIdentifier":{{"system":"{DOMAIN_A}","value":"{EHR_A2}"}}}}"#
    );
    for held in [
        old.clone(),
        format!("{old},{current}"),
        format!("{current},{old}"),
    ] {
        let body = format!(r#"{{"resourceType":"Parameters","parameter":[{held}]}}"#);
        let resolutions = resolve(&resolver(&stub(200, body).await)).await;
        assert!(
            matches!(resolutions.get(&node("node-a")), Some(Resolution::Former)),
            "{held}: {resolutions:?}"
        );
    }
}

#[tokio::test]
async fn an_ehr_id_stated_as_old_is_read_and_is_not_the_current_one() {
    let body = format!(
        r#"{{"resourceType":"Parameters","parameter":[
            {{"name":"targetIdentifier","valueIdentifier":{{"use":"old","system":"{DOMAIN_A}","value":"{EHR_A}"}}}},
            {{"name":"targetIdentifier","valueIdentifier":{{"system":"{DOMAIN_A}","value":"{EHR_A2}"}}}}]}}"#
    );
    let resolutions = resolve(&resolver(&stub(200, body).await)).await;
    assert_eq!(
        Some((
            vec![EHR_A2.to_owned(), EHR_A.to_owned()],
            Some(EHR_A2.to_owned())
        )),
        records_at(&resolutions, "node-a"),
        "both are read, the current one first: {resolutions:?}"
    );
}

#[tokio::test]
async fn one_identifier_repeated_in_a_domain_names_one_ehr_id() {
    let server = stub(
        200,
        parameters(&[(DOMAIN_A, EHR_A), (DOMAIN_B, EHR_B), (DOMAIN_A, EHR_A)]),
    )
    .await;
    let resolutions = resolve(&resolver(&server)).await;
    assert_eq!(
        Some(EHR_A.to_owned()),
        resolved_at(&resolutions, "node-a"),
        "a repeated (system, value) is one identifier (PIXm §2:3.83.4.2.2.1): {resolutions:?}"
    );
    assert_eq!(Some(EHR_B.to_owned()), resolved_at(&resolutions, "node-b"));
}

#[tokio::test]
async fn an_ehr_id_beside_a_value_that_is_none_leaves_the_member_unavailable() {
    let server = stub(
        200,
        parameters(&[(DOMAIN_A, EHR_A), (DOMAIN_A, "not an ehr id!")]),
    )
    .await;
    let resolutions = resolve(&resolver(&server)).await;
    assert!(
        is_unavailable(&resolutions, "node-a"),
        "a domain holding another kind of identifier is not trusted: {resolutions:?}"
    );
}

#[tokio::test]
async fn an_identifier_that_is_no_ehr_id_is_unavailable_and_not_echoed() {
    let server = stub(200, parameters(&[(DOMAIN_A, "not an ehr id!")])).await;
    let resolutions = resolve(&resolver(&server)).await;
    assert!(is_unavailable(&resolutions, "node-a"), "{resolutions:?}");
    assert!(
        !rendered(&resolutions).contains("not an ehr id!"),
        "the Manager's value is not repeated in an error"
    );
}

#[tokio::test]
async fn a_namespace_with_no_pix_domain_asks_nobody() {
    let server = stub(200, parameters(&[(DOMAIN_A, EHR_A)])).await;
    let resolver = PixmResolver::from_config(
        vec![manager(
            &server,
            Auth::None,
            &[("node-a", DOMAIN_A), ("node-b", DOMAIN_B)],
        )],
        BTreeMap::new(),
        &registry(),
    )
    .expect("the resolver builds");
    let resolutions = resolve(&resolver).await;
    assert!(
        is_unavailable(&resolutions, "node-a") && is_unavailable(&resolutions, "node-b"),
        "an unmapped, non-URI namespace fails closed: {resolutions:?}"
    );
    assert!(
        server
            .received_requests()
            .await
            .expect("recording is on")
            .is_empty(),
        "nothing is sent for a namespace the Manager has no domain for"
    );
}

/// A token endpoint that issues `token-1`, `token-2`, … with the
/// client-credentials grant (RFC 6749 §4.4.3), one per request.
#[derive(Debug, Default)]
struct Issuing(AtomicUsize);

impl Respond for Issuing {
    #[expect(
        clippy::disallowed_types,
        reason = "the test's fixtures and wire assertions are JSON"
    )]
    fn respond(&self, _request: &Request) -> ResponseTemplate {
        let issued = self.0.fetch_add(1, Ordering::SeqCst) + 1;
        ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "access_token": format!("token-{issued}"),
            "token_type": "Bearer",
            "expires_in": 300,
        }))
    }
}

/// The token endpoint of [`Issuing`], and its URL.
async fn tokens() -> (Server, String) {
    let endpoint = Server::start().await;
    Mock::given(method("POST"))
        .and(path("/token"))
        .respond_with(Issuing::default())
        .mount(&endpoint)
        .await;
    let url = format!("{}/token", endpoint.uri());
    (endpoint, url)
}

/// How many tokens `endpoint` issued.
async fn issued(endpoint: &Server) -> usize {
    endpoint
        .received_requests()
        .await
        .expect("recording is on")
        .len()
}

#[tokio::test]
async fn a_grant_token_the_manager_refuses_is_replaced_once() {
    let server = Server::start().await;
    Mock::given(method("GET"))
        .and(path(OPERATION))
        .and(header("authorization", "Bearer token-2"))
        .respond_with(
            ResponseTemplate::new(200)
                .set_body_raw(parameters(&[(DOMAIN_A, EHR_A)]).into_bytes(), FHIR_JSON),
        )
        .with_priority(1)
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .and(path(OPERATION))
        .respond_with(ResponseTemplate::new(401))
        .with_priority(2)
        .mount(&server)
        .await;
    let (endpoint, source) = tokens().await;
    let resolver = PixmResolver::from_config(
        vec![manager(
            &server,
            Auth::Grant(source),
            &[("node-a", DOMAIN_A), ("node-b", DOMAIN_B)],
        )],
        namespaces(),
        &registry(),
    )
    .expect("the resolver builds");
    let resolutions = resolve(&resolver).await;
    assert_eq!(
        Some(EHR_A.to_owned()),
        resolved_at(&resolutions, "node-a"),
        "the refused token is replaced and the request sent once more (IUA ITI-72 §3.72.4.3): {resolutions:?}"
    );
    assert_eq!(
        2,
        issued(&endpoint).await,
        "the refused token is dropped and a new one obtained"
    );
}

#[tokio::test]
async fn a_grant_the_manager_keeps_refusing_leaves_the_member_unavailable() {
    let server = stub(401, "").await;
    let (endpoint, source) = tokens().await;
    let resolver = PixmResolver::from_config(
        vec![manager(
            &server,
            Auth::Grant(source),
            &[("node-a", DOMAIN_A), ("node-b", DOMAIN_B)],
        )],
        namespaces(),
        &registry(),
    )
    .expect("the resolver builds");
    let resolutions = resolve(&resolver).await;
    assert!(is_unavailable(&resolutions, "node-a"), "{resolutions:?}");
    assert!(is_unavailable(&resolutions, "node-b"), "{resolutions:?}");
    assert_eq!(
        2,
        server
            .received_requests()
            .await
            .expect("recording is on")
            .len(),
        "one ITI-83 call, sent at most twice"
    );
    assert_eq!(
        2,
        issued(&endpoint).await,
        "the refused token is replaced once, and the second refusal ends it"
    );
}

#[tokio::test]
async fn the_basic_credential_travels_to_the_manager() {
    let server = Server::start().await;
    Mock::given(method("GET"))
        .and(path(OPERATION))
        // NOTE: RFC 7617 §2, the base64 of `ferrofed:synthetic-pix-token`.
        .and(header(
            "authorization",
            "Basic ZmVycm9mZWQ6c3ludGhldGljLXBpeC10b2tlbg==",
        ))
        .and(query_param("targetSystem", DOMAIN_A))
        .respond_with(
            ResponseTemplate::new(200)
                .set_body_raw(parameters(&[(DOMAIN_A, EHR_A)]).into_bytes(), FHIR_JSON),
        )
        .mount(&server)
        .await;
    let resolver = PixmResolver::from_config(
        vec![manager(
            &server,
            Auth::Basic("ferrofed", "synthetic-pix-token"),
            &[("node-a", DOMAIN_A), ("node-b", DOMAIN_B)],
        )],
        namespaces(),
        &registry(),
    )
    .expect("the resolver builds");
    let resolutions = resolve(&resolver).await;
    assert_eq!(
        Some(EHR_A.to_owned()),
        resolved_at(&resolutions, "node-a"),
        "the stub answers only an authorised request: {resolutions:?}"
    );
    assert!(
        !format!("{resolver:?}").contains("synthetic-pix-token"),
        "the resolver's Debug shows no credential"
    );
}

#[tokio::test]
async fn a_manager_configured_to_post_is_asked_in_the_body_and_never_in_the_url() {
    let server = Server::start().await;
    Mock::given(method("POST"))
        .and(path(OPERATION))
        .and(header("content-type", FHIR_JSON))
        .and(body_string_contains(format!("{SOURCE_SYSTEM}|{SENTINEL}")))
        .and(body_string_contains(DOMAIN_A))
        .and(body_string_contains(DOMAIN_B))
        .respond_with(ResponseTemplate::new(200).set_body_raw(
            parameters(&[(DOMAIN_A, EHR_A), (DOMAIN_B, EHR_B)]).into_bytes(),
            FHIR_JSON,
        ))
        .mount(&server)
        .await;
    let mut config = manager(
        &server,
        Auth::None,
        &[("node-a", DOMAIN_A), ("node-b", DOMAIN_B)],
    );
    config.invocation = Invocation::Post;
    let resolver = PixmResolver::from_config(vec![config], namespaces(), &registry())
        .expect("the resolver builds");
    let resolutions = resolve(&resolver).await;
    assert_eq!(
        (Some(EHR_A.to_owned()), Some(EHR_B.to_owned())),
        (
            resolved_at(&resolutions, "node-a"),
            resolved_at(&resolutions, "node-b")
        ),
        "the stub answers only a posted query: {resolutions:?}"
    );
    let requests = server.received_requests().await.expect("recording is on");
    assert_eq!(1, requests.len(), "one ITI-83 call for both members");
    for request in &requests {
        assert!(
            !request.url.as_str().contains(SENTINEL),
            "the identifier is in the request URL: {}",
            request.url
        );
    }
}

#[test]
fn every_member_must_have_exactly_one_domain() {
    let server_uri = "http://127.0.0.1:9";
    let config = |pairs: &[(&str, &str)]| ManagerConfig {
        client: ferrofed_testkit::outbound::client(&format!("{server_uri}/fhir/"))
            .expect("the outbound client builds"),
        members: members(pairs),
        invocation: Invocation::Get,
    };
    let built = |managers| PixmResolver::from_config(managers, namespaces(), &registry());
    assert!(matches!(
        built(vec![config(&[("node-a", DOMAIN_A)])]),
        Err(PixmConfigError::UnresolvedMember(_))
    ));
    assert!(matches!(
        built(vec![config(&[
            ("node-a", DOMAIN_A),
            ("node-b", DOMAIN_B),
            ("node-c", DOMAIN_B)
        ])]),
        Err(PixmConfigError::UnknownMember(_))
    ));
    assert!(matches!(
        built(vec![
            config(&[("node-a", DOMAIN_A), ("node-b", DOMAIN_B)]),
            config(&[("node-b", DOMAIN_B)])
        ]),
        Err(PixmConfigError::DuplicateMember(_))
    ));
    assert!(matches!(
        built(vec![config(&[
            ("node-a", "not a uri"),
            ("node-b", DOMAIN_B)
        ])]),
        Err(PixmConfigError::Domain { .. })
    ));
    assert!(matches!(built(Vec::new()), Err(PixmConfigError::NoManager)));
}
