// SPDX-FileCopyrightText: Cadasto B.V.
// SPDX-License-Identifier: BUSL-1.1

//! `GET {base}/operator/trust`: the issuers, the published keys and every
//! certificate with its validity, and nothing private.
#![allow(
    clippy::panic_in_result_fn,
    reason = "test assertions in tests that return their setup errors"
)]

use std::collections::BTreeMap;
use std::error::Error;
use std::path::Path;
use std::sync::Arc;

use axum::body::Body;
use ferrofed_operator_api::trust::{CertificateUse, KeyRole, RotationState, TrustReport};
use ferrofed_server::config::Config;
use ferrofed_server::state::AppState;
use ferrofed_testkit::listener::ListenerCertificates;
use http::{Request, StatusCode, header};

use crate::facade::settings_with_room;
use crate::support::caller::{ISSUER, bearer, operator_bearer};
use crate::support::send_as_is;

type TestResult = Result<(), Box<dyn Error>>;

/// The password node A's section sends, which the report never names.
const PASSWORD: &str = "Qz7synthetic-trust";

/// A registry of one node with one endpoint.
const REGISTRY: &str = r#"
[[organisation]]
id = "org-a"

[[node]]
id = "node-a"
organisation = "org-a"
system_id = "cdr-a.example.org"

[[endpoint]]
id = "node-a-pub"
node = "node-a"
url = "https://127.0.0.1:9/a"
connection_type = "openehr-rest-query"
managing_organisation = "org-a"
"#;

/// `path` as a TOML string.
fn quoted(path: &Path) -> toml::Value {
    toml::Value::String(path.display().to_string())
}

/// The status and body of `GET /operator/trust` as `authorization`, from a
/// gateway whose client listener serves `certificates` and whose node A
/// presents their client identity, the files written into `dir`.
async fn read(
    dir: &Path,
    certificates: &ListenerCertificates,
    authorization: &str,
) -> Result<(StatusCode, String), Box<dyn Error>> {
    let files = certificates.write(dir)?;
    let document = dir.join("registry.toml");
    std::fs::write(&document, REGISTRY)?;
    let text = format!(
        "profile = \"development\"\n\n[registry]\ndocument = {}\n\n[federation]\nid = \"example-federation\"\nnode_selection = \"ask-all\"\n\n[server.tls]\ncertificate_file = {}\nkey_file = {}\nclient_auth = \"optional\"\nclient_ca_file = {}\n\n[credentials.\"node-a-pub\"]\ncredentials.user = \"gateway\"\ncredentials.password = \"{PASSWORD}\"\ntls = {{ client_identity_file = {} }}\n",
        quoted(&document),
        quoted(&files.certificate),
        quoted(&files.key),
        quoted(&files.client_ca),
        quoted(&files.client_identity),
    );
    let settings =
        Config::from_sources(Some(&crate::support::signed(&text)), &BTreeMap::new())?.resolve()?;
    let app = ferrofed_server::router(Arc::new(AppState::build(&settings)?), &settings_with_room());
    let request = Request::get("/operator/trust")
        .header(header::AUTHORIZATION, authorization)
        .body(Body::empty())?;
    let response = send_as_is(app, request).await?;
    let status = response.status();
    let bytes = axum::body::to_bytes(response.into_body(), 256 * 1024).await?;
    Ok((status, String::from_utf8(bytes.to_vec())?))
}

#[tokio::test]
async fn the_report_names_the_issuers_the_keys_and_every_certificate() -> TestResult {
    let dir = tempfile::tempdir()?;
    let certificates = ListenerCertificates::generate()?;
    let (status, text) = read(dir.path(), &certificates, &operator_bearer()?).await?;
    assert_eq!(StatusCode::OK, status, "{text}");
    let report: TrustReport = serde_json::from_str(&text)?;
    assert!(
        report.issuers.iter().any(|issuer| issuer.issuer == ISSUER),
        "the operator's issuer is on the list: {report:?}"
    );
    assert!(
        report.keys.iter().any(|key| key.role
            == KeyRole::Signing {
                state: RotationState::Current
            }),
        "the current signing key is published: {report:?}"
    );
    let used: Vec<&CertificateUse> = report.certificates.iter().map(|c| &c.used).collect();
    assert_eq!(
        vec![
            &CertificateUse::ClientListener,
            &CertificateUse::ClientListenerAnchor,
            &CertificateUse::Onward {
                endpoint: "node-a-pub".to_owned()
            },
        ],
        used,
        "the listener, its client anchor and node A's identity: {report:?}"
    );
    let listener = report
        .certificates
        .first()
        .ok_or("the listener's certificate is named")?;
    assert!(
        listener.subject.contains("harness gateway listener"),
        "{listener:?}"
    );
    assert!(
        listener.issuer.contains("FerroFED harness listener CA"),
        "{listener:?}"
    );
    assert!(
        listener.not_before < listener.not_after,
        "a validity window: {listener:?}"
    );
    assert_eq!(
        95,
        listener.sha256.len(),
        "a SHA-256 fingerprint: {listener:?}"
    );
    Ok(())
}

#[tokio::test]
async fn no_private_key_or_secret_reaches_the_report() -> TestResult {
    let dir = tempfile::tempdir()?;
    let certificates = ListenerCertificates::generate()?;
    let (status, text) = read(dir.path(), &certificates, &operator_bearer()?).await?;
    assert_eq!(StatusCode::OK, status, "{text}");
    assert!(!text.contains("PRIVATE KEY"), "no private key: {text}");
    assert!(!text.contains(PASSWORD), "no password: {text}");
    assert!(
        !text.contains(&dir.path().display().to_string()),
        "no file path: {text}"
    );
    for pem in [certificates.key(), certificates.client_identity()] {
        for line in pem.lines().filter(|line| !line.starts_with("-----")) {
            assert!(!text.contains(line), "no line of a private key: {text}");
        }
    }
    let report: TrustReport = serde_json::from_str(&text)?;
    let members = serde_json::to_value(&report.keys)?;
    for private in [
        "\"d\"", "\"p\"", "\"q\"", "\"dp\"", "\"dq\"", "\"qi\"", "\"priv\"",
    ] {
        assert!(
            !members.to_string().contains(private),
            "no private JWK member {private}: {members}"
        );
    }
    Ok(())
}

#[tokio::test]
async fn a_caller_without_the_operator_scope_is_refused() -> TestResult {
    let dir = tempfile::tempdir()?;
    let certificates = ListenerCertificates::generate()?;
    let (status, text) = read(dir.path(), &certificates, &bearer()?).await?;
    assert_eq!(StatusCode::FORBIDDEN, status, "{text}");
    Ok(())
}
