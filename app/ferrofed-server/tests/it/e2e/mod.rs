// SPDX-FileCopyrightText: Cadasto B.V.
// SPDX-License-Identifier: BUSL-1.1

//! The first federated query end to end, behind the `FERROFED_E2E` gate: one
//! `RESULT_SET` over two FerroEHR nodes, each behind its capturing proxy,
//! and no node request carrying the patient identifier (§7, §9, §11; N1, N5,
//! N7, N16, N17, N33).
//!
//! The gateway resolves the patient through the development cross-reference
//! ([`crossref`]), FerroPIX, the family's PIX Manager ([`pixm`]), or SanteMPI, a
//! deployable PIX Manager each member feeds over ITI-93 ([`santempi`]). Both
//! nodes hold the patient's identifier on `EHR_STATUS.subject`, so a subject
//! predicate the gateway leaked would match there, and the journals show that
//! none reached either node.
//!
//! A commit routed to one node lands there byte-identical, its
//! `DV_IDENTIFIER` included, with the node's `Location` and `ETag` and the
//! acting endpoint's headers on the answer (§7a.3, N22, N31, track 10), and a
//! versioned write reaches only the node that controls its version (§12.4,
//! N23), in [`commit`].
//!
//! A directed query adds each node's ENDPOINT attributes to its rows and
//! sends the directive to no node (§9.4, N12), in [`attributes`].
//!
//! Track 10, the adversarial identifier-leakage suite, runs against the same
//! two nodes in [`track10`], and a plain client given only a prefixed base
//! URL reads and writes through the gateway in [`track9`] (N28, N29).
//!
//! Track 11, the integrity suite, seeds one `ehr_id` at both nodes and finds
//! every read, query and write of it refused, with no row served and no
//! write applied, and a write no earlier step routes refused unprobed
//! (§12.5, N41, N42), in [`track11`].
//!
//! `ferrofed conformance run` scores the two nodes as a configured
//! deployment, and its report reads what the harness scores and nothing
//! more, in [`conformance_run`].
//!
//! The admission check creates its test EHRs on node A and reads each back,
//! with only synthetic subjects on the wire (§12b.1, §12b.2, N42a), in
//! [`admission`].
//!
//! The production guide's Keycloak recipe, read from the book page and
//! applied to a pinned Keycloak, issues a user's and a service's token that
//! each get a federated answer, in [`keycloak`].
//!
//! A national contact point's connector, the testkit's harness national
//! connector, reads the summary, the document list and the prescriptions and
//! posts a dispensation on the FHIR face, and a restricting member leaves no
//! trace in its answers (Regulation (EU) 2025/327 Art 23, Art 8), in
//! [`national`].
//!
//! A person's query reaches a FerroEHR node with authentication on under
//! the token the node's authorization server exchanged the caller's token
//! for, and fails there under the gateway's own token, in [`onward_cdr`].
//!
//! A restriction of processing set at node A leaves the restricted
//! composition out of the federated answer, and a follow-up read of it
//! answers the node's `403`, in [`restriction`].
//!
//! The stored-query registry's PostgreSQL store runs its store suite over
//! FerroFED's own store, and two gateway instances sharing it race one new
//! version with exactly one stored (§12.7, N44), in [`stored_postgres`].
//! FerroFED's own store migrates once under two replicas booting together,
//! takes over a stored-query database of the earlier release, reports not
//! ready while its database is stopped, and sweeps its expired rows, in
//! [`store`]. The same store counts the emergency accesses a national
//! contact point relays for one professional, across replicas and restarts,
//! and denies one past the limit (eHDSI Section II Security Services 10.0.0
//! §2.5), in [`emergency`].
#![allow(
    clippy::panic_in_result_fn,
    reason = "test assertions in tests that return their setup errors"
)]

use std::collections::BTreeMap;
use std::error::Error;
use std::sync::Arc;
use std::time::Duration;

use axum::body::Body;
use ferrofed_server::config::Config;
use ferrofed_server::federation::Federation;
use ferrofed_server::state::AppState;
use ferrofed_testkit::containers::{self, ProxiedNode};
use ferrofed_testkit::leak::{Collides, Needles, Scope};
use ferrofed_testkit::proxy::Capture;
use ferrofed_testkit::seed::{CompositionSeed, DemoComposition, EhrSeed, PatientId, SeedPlan};
use http::{Request, header};
use serde::Deserialize;
use uuid::Uuid;

use crate::support::settings;

mod admission;
mod aggregate;
mod anomaly;
mod attributes;
#[cfg(feature = "binding-ihe")]
mod budget;
mod commit;
mod conformance_run;
mod crossref;
mod differential;
#[cfg(feature = "binding-ihe")]
mod discard;
mod dpop_replay;
mod emergency;
#[cfg(feature = "binding-ihe")]
mod face_ids;
mod keycloak;
#[cfg(feature = "binding-ihe")]
mod loop_budget;
mod merged;
mod national;
mod onward_cdr;
mod pixm;
mod restriction;
mod revisions_postgres;
mod santempi;
mod scenario;
pub(crate) mod store;
mod store_queue;
mod stored_postgres;
mod track1;
mod track10;
mod track11;
mod track2;
mod track3;
mod track4;
mod track5;
mod track6;
mod track7;
mod track9;
mod track9_surface;
mod xcpd;

type TestResult = Result<(), Box<dyn Error>>;

/// The synthetic patient the gateway resolves, in the example arc.
pub(crate) const PATIENT: PatientId = PatientId::new(1, 38);

/// The patient's `ehr_id` on node A and on node B.
pub(crate) const EHR_A: Uuid = Uuid::from_u128(0x3333_3333_3333_4333_8333_3333_3333_3333);
pub(crate) const EHR_B: Uuid = Uuid::from_u128(0x4444_4444_4444_4444_8444_4444_4444_4444);

/// A seed of the patient's EHR, its subject naming [`PATIENT`], and one
/// composition in it.
pub(crate) fn plan(ehr_id: Uuid, composition: DemoComposition) -> SeedPlan {
    SeedPlan {
        ehrs: vec![EhrSeed {
            ehr_id,
            subject: Some(PATIENT),
        }],
        template: true,
        compositions: vec![CompositionSeed {
            ehr_id,
            composition,
        }],
    }
}

/// The gateway over node A and node B, resolving the patient at both through
/// the development cross-reference.
pub(crate) fn gateway(
    dir: &std::path::Path,
    a: &ProxiedNode,
    b: &ProxiedNode,
) -> Result<axum::Router, Box<dyn Error>> {
    gateway_resolving(dir, a, b, &fixed_resolver())
}

/// The development cross-reference resolving [`PATIENT`] to [`EHR_A`] at
/// node A and [`EHR_B`] at node B.
pub(crate) fn fixed_resolver() -> String {
    let (namespace, value) = (PATIENT.namespace(), PATIENT.value());
    format!(
        r#"profile = "development"

[[testkit.crossref]]
namespace = "{namespace}"
value = "{value}"
member = "node-a"
ehr_id = "{EHR_A}"

[[testkit.crossref]]
namespace = "{namespace}"
value = "{value}"
member = "node-b"
ehr_id = "{EHR_B}"
"#
    )
}

/// The gateway over node A and node B, with the resolver `resolver`
/// configures.
fn gateway_resolving(
    dir: &std::path::Path,
    a: &ProxiedNode,
    b: &ProxiedNode,
    resolver: &str,
) -> Result<axum::Router, Box<dyn Error>> {
    gateway_mounted(dir, (a, b), resolver, "/")
}

/// The gateway over node A and node B, with the resolver `resolver`
/// configures, mounted at `base` (N28).
pub(crate) fn gateway_mounted(
    dir: &std::path::Path,
    (a, b): (&ProxiedNode, &ProxiedNode),
    resolver: &str,
    base: &str,
) -> Result<axum::Router, Box<dyn Error>> {
    let federation = federation_resolving(dir, a, b, resolver)?;
    let mut server = settings();
    server.base_path = base.parse()?;
    server.request_timeout = Duration::from_secs(30);
    server.body_limit = 64 * 1024;
    Ok(ferrofed_server::router(
        Arc::new(AppState::with_federation(federation)),
        &server,
    ))
}

/// The federation over node A and node B, with the resolver `resolver`
/// configures.
pub(crate) fn federation_resolving(
    dir: &std::path::Path,
    a: &ProxiedNode,
    b: &ProxiedNode,
    resolver: &str,
) -> Result<Federation, Box<dyn Error>> {
    let registry = registry_document(a, b, "");
    let document = dir.join("registry.toml");
    std::fs::write(&document, registry)?;
    let document = toml::Value::String(document.display().to_string());
    let config = format!(
        "{resolver}\n\n[registry]\ndocument = {document}\n\n[federation]\nper_node_timeout = '20s'\noverall_timeout = '25s'\nnode_selection = \"ask-all\"\nid = \"example-federation\"\n"
    );
    let settings_ = Config::from_sources(Some(&crate::support::signed(&config)), &BTreeMap::new())?
        .resolve()?;
    Ok(Federation::load(&settings_)?.ok_or("a registry is configured")?)
}

/// The registry document of node A and node B, with `b_extra` appended to
/// node B's endpoint entry.
pub(crate) fn registry_document(a: &ProxiedNode, b: &ProxiedNode, b_extra: &str) -> String {
    format!(
        r#"
[[organisation]]
id = "org-a"

[[organisation]]
id = "org-b"

[[node]]
id = "node-a"
organisation = "org-a"
system_id = "{}"

[[node]]
id = "node-b"
organisation = "org-b"
system_id = "{}"

[[endpoint]]
id = "node-a-pub"
node = "node-a"
url = "{}"
connection_type = "openehr-rest-query"
managing_organisation = "org-a"

[[endpoint]]
id = "node-b-pub"
node = "node-b"
url = "{}"
connection_type = "openehr-rest-query"
managing_organisation = "org-b"
{}"#,
        a.node.system_id(),
        b.node.system_id(),
        a.api_root(),
        b.api_root(),
        b_extra
    )
}

/// Whether the raw body of `capture` holds `needle`'s bytes.
fn body_holds(capture: &Capture, needle: &str) -> bool {
    let needle = needle.as_bytes();
    needle.is_empty()
        || capture
            .body
            .windows(needle.len())
            .any(|window| window == needle)
}

/// `POST /v1/query/aql` with `aql`.
pub(crate) fn query(aql: &str) -> Result<Request<Body>, Box<dyn Error>> {
    #[derive(serde::Serialize)]
    struct Adhoc<'a> {
        q: &'a str,
    }
    Ok(Request::post("/v1/query/aql")
        .header(header::CONTENT_TYPE, "application/json")
        .body(Body::from(serde_json::to_string(&Adhoc { q: aql })?))?)
}

/// The members of the answer the test reads.
#[derive(Debug, Deserialize)]
struct Answer {
    rows: Vec<Vec<String>>,
    meta: Meta,
}

#[derive(Debug, Deserialize)]
struct Meta {
    federation: FederationMeta,
}

#[derive(Debug, Deserialize)]
struct FederationMeta {
    complete: bool,
    endpoints: Vec<Endpoint>,
}

#[derive(Debug, Deserialize)]
struct Endpoint {
    id: String,
    status: String,
    row_count: Option<u64>,
}

/// The patient query for [`PATIENT`], through `external_ref`.
fn patient_query() -> String {
    format!(
        "SELECT c/uid/value FROM EHR e CONTAINS COMPOSITION c \
         WHERE e/ehr_status/subject/external_ref/id/value = '{}' \
         AND e/ehr_status/subject/external_ref/namespace = '{}'",
        PATIENT.value(),
        PATIENT.namespace()
    )
}

/// Asserts that, since the journals were last cleared, neither node saw
/// [`PATIENT`]'s identifier, its namespace or a fragment of it in any
/// carrier (N33).
///
/// # Errors
///
/// Returns [`Collides`] when [`PATIENT`] is spelled like a UUID.
pub(crate) fn assert_no_patient_identifier_on_the_wire(
    nodes: &containers::TwoNodes,
) -> Result<(), Collides> {
    let needles = Needles::of(PATIENT)?;
    for node in [&nodes.a, &nodes.b] {
        needles.assert_absent(
            &node.proxy.journal(),
            Scope::WholeRequest,
            &format!(
                "{} saw the patient identifier or its namespace (N33)",
                node.node.system_id()
            ),
        );
    }
    Ok(())
}

/// The vendored hospital composition with `patient`'s own identifier added
/// to its composer as a `DV_IDENTIFIER`, the content track 10's converse
/// check commits.
pub(crate) fn composition_carrying(patient: PatientId) -> Result<String, Box<dyn Error>> {
    let vendored = std::fs::read_to_string(DemoComposition::FirstHospital.path())?;
    Ok(ferrofed_server::conformance::fixture::composition_carrying(
        &vendored,
        &scenario::synthetic(patient)?,
    )?)
}
