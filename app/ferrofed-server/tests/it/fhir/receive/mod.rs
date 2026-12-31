// SPDX-FileCopyrightText: Cadasto B.V.
// SPDX-License-Identifier: BUSL-1.1

//! A document received on the FHIR face, written as one composition to the
//! member the deployment declares for its category (Regulation (EU) 2025/327
//! Annex II 2.2 and 2.3; Federation Tier §2.3, §12.4, N23): the member's own
//! `ehr_id` and no patient identifier in the path, the query string or the
//! headers (§5.4.1, N33, CP-26), no other member asked, and every refusal
//! answered before anything reaches a member.

#[cfg(feature = "binding-ihe")]
mod audit;
mod bundles;
mod check;
mod contact_point_reports;
mod discharge;
mod discharge_received;
mod display;
mod golden;
mod imaging;
mod imaging_received;
pub(in crate::fhir) mod immunization;
mod inserted;
mod laboratory;
mod laboratory_grant;
mod refused;
mod report_grant;
mod representative;
mod start;
mod two_records;
pub(crate) mod vaccination;
mod write;

use std::collections::BTreeMap;
use std::error::Error;
use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use axum::Router;
use axum::body::Body;
use ferrofed_identity::role::patient::IdentifierNamespace;
use ferrofed_registry::id::EndpointId;
use ferrofed_server::config::Config;
use ferrofed_server::config::auth::PatientBinding;
use ferrofed_server::config::settings::ServerSettings;
use ferrofed_server::state::AppState;
use ferrofed_testkit::fhir_packages::FhirPackagesError;
use ferrofed_testkit::mock::Server;
use ferrofed_testkit::{eps, fhir_packages};
use http::{Request, header};
use serde_json::Value;
use wiremock::matchers::{method, path};
use wiremock::{Mock, ResponseTemplate};

use super::{FHIR, PUBLIC, UNREACHED_SUPPLIER, fhir_tables_with};
use crate::facade::{EHR_A, EHR_B, NAMESPACE, PATIENT, received, registry, settings_with_room};

/// The version node A creates for the composition.
pub(super) const VERSION_A: &str = "7c4e1d20-0000-4000-8000-0000000008a1::cdr-a.example.org::1";

/// A second synthetic patient, and its `ehr_id` at node A.
pub(super) const OTHER: &str = "SENTINEL-OTHER-71xw";
pub(super) const OTHER_A: &str = "4444dddd-4444-4444-8444-444444444444";

/// A second identifier system of the example OID arc, which names
/// [`OTHER`].
pub(super) const OTHER_NAMESPACE: &str = "urn:oid:2.999.2";

/// The identifier system of node A's `ehr_id`s at the cross-reference.
pub(super) const EHR_SYSTEM: &str = "urn:oid:2.999.9.1";

/// The synthetic substance the document records.
pub(super) const SUBSTANCE: &str = "Synthetic substance one";

/// The `[[testkit.crossref]]` rows, each `(namespace, value, member, ehr_id)`.
pub(super) fn rows(rows: &[(&str, &str, &str, &str)]) -> String {
    rows.iter()
        .fold(String::new(), |mut text, (namespace, value, member, ehr_id)| {
            // NOTE: writing to a String cannot fail, so the result is dropped.
            let _written: std::fmt::Result = write!(
                text,
                "\n[[testkit.crossref]]\nnamespace = \"{namespace}\"\nvalue = \"{value}\"\nmember = \"{member}\"\nehr_id = \"{ehr_id}\"\n"
            );
            text
        })
}

/// The `[fhir]` tables of a face that receives patient summaries at
/// `member`, resolving their patient in `namespaces`.
#[expect(
    clippy::expect_used,
    reason = "a test helper the suites call for a configuration text; a package that cannot be fetched fails the test"
)]
pub(super) fn receiving(member: &str, namespaces: &[&str]) -> String {
    let path = |value: &Path| toml::Value::String(value.display().to_string());
    let [model, context] = eps::mapping_files();
    let dependencies = fhir_packages::dependencies()
        .expect("the Patient Summary's package closure")
        .iter()
        .map(|dependency| path(dependency).to_string())
        .collect::<Vec<_>>()
        .join(", ");
    let namespaces = namespaces
        .iter()
        .map(|namespace| format!("\"{namespace}\""))
        .collect::<Vec<_>>()
        .join(", ");
    fhir_tables_with(
        UNREACHED_SUPPLIER,
        &format!("receive_namespaces = [{namespaces}]"),
        &format!(
            "\n[[fhir.receive]]\ncategory = \"Patient-Summaries\"\nmember = \"{member}\"\n\
             package = {}\ndependencies = [{dependencies}]\ntemplate = {}\n\
             files = [{}, {}]\ncontext = \"{}\"\nlanguage = \"en\"\nterritory = \"NL\"\n",
            path(&eps::profile::package()),
            path(&eps::opt()),
            path(&model),
            path(&context),
            eps::CONTEXT
        ),
    )
}

/// A category a face receives at node A over an ADL 2 template: the
/// vendored package with its dependency closure, the template with its
/// archetypes, and the mapping files and context that carry it, each read
/// from the testkit.
pub(super) struct Adl2Category {
    /// The `category` of the `[[fhir.receive]]` entry.
    category: &'static str,
    /// The directory, under the test's own, the mapping files are written to.
    mapping: &'static str,
    /// The package the received document is held to.
    package: fn() -> PathBuf,
    /// The package's dependency closure.
    dependencies: fn() -> Result<Vec<PathBuf>, FhirPackagesError>,
    /// The ADL 2 operational template.
    template: fn() -> PathBuf,
    /// The archetypes the template flattens.
    archetypes: fn() -> Vec<PathBuf>,
    /// Writes the category's mapping files into a directory.
    files: fn(&Path) -> std::io::Result<Vec<PathBuf>>,
    /// The mapping's context name.
    context: &'static str,
}

/// Imaging reports, over FerroBRIDGE's ADL 2 imaging report template.
pub(super) const IMAGING: Adl2Category = Adl2Category {
    category: "Medical-Imaging",
    mapping: "imaging",
    package: fhir_packages::imaging,
    dependencies: fhir_packages::imaging_dependencies,
    template: ferrofed_testkit::imaging::template_path,
    archetypes: ferrofed_testkit::imaging::archetype_paths,
    files: ferrofed_testkit::imaging::mapping_files,
    context: ferrofed_testkit::imaging::CONTEXT,
};

/// Discharge reports, over FerroBRIDGE's ADL 2 discharge report template.
pub(super) const DISCHARGE: Adl2Category = Adl2Category {
    category: "Discharge-Reports",
    mapping: "hdr",
    package: ferrofed_testkit::discharge::package,
    dependencies: fhir_packages::discharge_dependencies,
    template: ferrofed_testkit::discharge::template_path,
    archetypes: ferrofed_testkit::discharge::archetype_paths,
    files: ferrofed_testkit::discharge::mapping_files,
    context: ferrofed_testkit::discharge::CONTEXT,
};

/// The `[fhir]` tables of a face that receives `received` at node A, its
/// mapping written into `dir`, with the tables `beside` after its
/// `[[fhir.receive]]` entry.
pub(super) fn receiving_adl2(
    dir: &Path,
    received: &Adl2Category,
    beside: &str,
) -> Result<String, Box<dyn Error>> {
    let path = |value: &Path| toml::Value::String(value.display().to_string()).to_string();
    let joined = |paths: &[PathBuf]| {
        paths
            .iter()
            .map(|file| path(file))
            .collect::<Vec<_>>()
            .join(", ")
    };
    let mapping = dir.join(received.mapping);
    std::fs::create_dir_all(&mapping)?;
    Ok(fhir_tables_with(
        UNREACHED_SUPPLIER,
        &format!("receive_namespaces = [\"{NAMESPACE}\"]"),
        &format!(
            "\n[[fhir.receive]]\ncategory = \"{}\"\nmember = \"node-a\"\n\
             package = {}\ndependencies = [{}]\ntemplate = {}\n\
             archetypes = [{}]\nfiles = [{}]\ncontext = \"{}\"\n\
             language = \"en\"\nterritory = \"NL\"\n{beside}",
            received.category,
            path(&(received.package)()),
            joined(&(received.dependencies)()?),
            path(&(received.template)()),
            joined(&(received.archetypes)()),
            joined(&(received.files)(&mapping)?),
            received.context,
        ),
    ))
}

/// The configuration text of a development gateway over node A at `a`,
/// node B at `b` and the further registry entries `members`, the
/// cross-reference `crossref` and the face `fhir`.
fn text(
    dir: &Path,
    (a, b, members): (&str, &str, &str),
    crossref: &str,
    fhir: &str,
) -> Result<String, Box<dyn Error>> {
    let document = dir.join("registry.toml");
    std::fs::write(&document, registry(a, b, members))?;
    let document = toml::Value::String(document.display().to_string());
    Ok(format!(
        "profile = \"development\"\n\n[gateway]\npublic_url = \"{PUBLIC}\"\n\n\
         [registry]\ndocument = {document}\n\n[federation]\nid = \"example-federation\"\n\
         node_selection = \"ask-all\"\nper_node_timeout = '2s'\noverall_timeout = '3s'\n\
         {crossref}{fhir}"
    ))
}

/// The gateway of [`text`] over node A and node B alone, driven with
/// `server`.
pub(super) fn gateway_with(
    dir: &Path,
    nodes: (&Server, &Server),
    (crossref, fhir): (&str, &str),
    server: &ServerSettings,
) -> Result<Router, Box<dyn Error>> {
    gateway_listing(dir, nodes, "", (crossref, fhir), server)
}

/// The gateway of [`text`] whose registry also lists `members`, driven
/// with `server`.
pub(super) fn gateway_listing(
    dir: &Path,
    (a, b): (&Server, &Server),
    members: &str,
    (crossref, fhir): (&str, &str),
    server: &ServerSettings,
) -> Result<Router, Box<dyn Error>> {
    let text = text(dir, (&a.uri(), &b.uri(), members), crossref, fhir)?;
    let settings =
        Config::from_sources(Some(&crate::support::signed(&text)), &BTreeMap::new())?.resolve()?;
    let state = Arc::new(AppState::build(&settings)?);
    Ok(ferrofed_server::router(state, server))
}

/// The gateway receiving patient summaries at node A, the patient known at
/// both nodes.
pub(super) fn gateway(dir: &Path, a: &Server, b: &Server) -> Result<Router, Box<dyn Error>> {
    let crossref = rows(&[
        (NAMESPACE, PATIENT, "node-a", EHR_A),
        (NAMESPACE, PATIENT, "node-b", EHR_B),
    ]);
    gateway_with(
        dir,
        (a, b),
        (&crossref, &receiving("node-a", &[NAMESPACE])),
        &settings_with_room(),
    )
}

/// A member that creates every composition as [`VERSION_A`].
pub(super) async fn creating() -> Server {
    let server = Server::start().await;
    Mock::given(method("POST"))
        .and(path(format!("/v1/ehr/{EHR_A}/composition")))
        .respond_with(
            ResponseTemplate::new(201)
                .insert_header("ETag", format!("\"{VERSION_A}\"").as_str())
                .insert_header(
                    "Location",
                    format!("https://cdr-a.example.org/v1/ehr/{EHR_A}/composition/{VERSION_A}")
                        .as_str(),
                ),
        )
        .mount(&server)
        .await;
    server
}

/// `POST {fhir-base}/Bundle` carrying `document`.
pub(super) fn post(document: &str) -> Result<Request<Body>, http::Error> {
    Request::post(format!("{FHIR}/Bundle"))
        .header(header::CONTENT_TYPE, "application/fhir+json")
        .body(Body::from(document.to_owned()))
}

/// The patient summary of [`PATIENT`].
pub(super) fn document() -> String {
    eps::received_document(&[(NAMESPACE, PATIENT)], SUBSTANCE)
}

/// The issue type and the diagnostics of the first issue of the
/// `OperationOutcome` `text` holds.
pub(super) fn issue(text: &str) -> Result<(String, String), Box<dyn Error>> {
    let outcome: Value = serde_json::from_str(text)?;
    if outcome.get("resourceType") != Some(&Value::from("OperationOutcome")) {
        return Err(format!("no OperationOutcome: {text}").into());
    }
    let read = |pointer: &str| {
        outcome
            .pointer(pointer)
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_owned()
    };
    Ok((read("/issue/0/code"), read("/issue/0/diagnostics")))
}

/// Whether neither node received anything.
pub(super) async fn untouched(a: &Server, b: &Server) -> Result<bool, Box<dyn Error>> {
    Ok(received(a).await?.is_empty() && received(b).await?.is_empty())
}

/// The suite's server settings, its issuer's patient tokens and those of
/// the suite's patients' issuer bound to node A, whose `ehr_id`s the
/// cross-reference knows under [`EHR_SYSTEM`].
pub(super) fn bound() -> Result<ServerSettings, Box<dyn Error>> {
    let mut server = settings_with_room();
    let binding = PatientBinding {
        endpoint: EndpointId::new("node-a-pub")?,
        ehr_id_system: IdentifierNamespace::new(EHR_SYSTEM)?,
    };
    for issuer in &mut server.auth.issuers {
        issuer.patient = Some(binding.clone());
    }
    server
        .auth
        .issuers
        .push(crate::support::caller::patients_issuer(binding));
    Ok(server)
}

/// The elements a received report's `composition` declares beside its
/// original in `feeder_audit/feeder_system_audit/other_details`, each by
/// its `FHIRPath`, in order.
pub(super) fn declared_beside_original(composition: &Value) -> Result<Vec<String>, Box<dyn Error>> {
    use eehrxf::receive::openehr::{DECLARATION, NOT_CARRIED};
    let tree = composition
        .pointer("/feeder_audit/feeder_system_audit/other_details")
        .ok_or("the feeder audit declares the losses")?;
    assert_eq!(
        Some(DECLARATION),
        tree.pointer("/name/value").and_then(Value::as_str),
        "the declaration's name"
    );
    let mut declared = Vec::new();
    for item in tree["items"].as_array().into_iter().flatten() {
        assert_eq!(
            Some(NOT_CARRIED),
            item.pointer("/value/value").and_then(Value::as_str),
            "each declared element says the original keeps it"
        );
        declared.push(
            item.pointer("/name/value")
                .and_then(Value::as_str)
                .ok_or("a declared element names its path")?
                .to_owned(),
        );
    }
    Ok(declared)
}

/// The elements a received report's `composition` declares it does not
/// carry, as its reader sees them: the `FHIRPath`s of the comment in
/// `context/other_context` that opens with
/// [`COMMENT_LEAD`](eehrxf::receive::openehr::COMMENT_LEAD), which name
/// the same elements, in order, as [`declared_beside_original`].
pub(super) fn declared_losses(composition: &Value) -> Result<Vec<String>, Box<dyn Error>> {
    let comment = composition
        .pointer("/context/other_context/items")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|item| item.pointer("/value/value").and_then(Value::as_str))
        .find_map(|text| text.strip_prefix(eehrxf::receive::openehr::COMMENT_LEAD))
        .ok_or("no comment names a loss to the record's reader")?;
    let named: Vec<String> = comment.split("; ").map(str::to_owned).collect();
    assert_eq!(
        declared_beside_original(composition)?,
        named,
        "the comment names what the feeder audit declares"
    );
    Ok(named)
}
