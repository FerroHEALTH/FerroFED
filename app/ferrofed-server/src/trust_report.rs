// SPDX-FileCopyrightText: Cadasto B.V.
// SPDX-License-Identifier: BUSL-1.1

//! `GET {base}/operator/trust`: the gateway's trust material
//! ([`TrustReport`]).
//!
//! The report names the issuers of the gate in place, the keys
//! `{base}/.well-known/jwks.json` publishes ([`jwks::published`]), and each
//! certificate with its validity: the listeners' server certificates and
//! client anchors, read from their files when the report is asked for so a
//! renewed file shows, and the client identity of each member endpoint. It
//! holds public material only: no private key, no secret, no file path. A
//! certificate file that cannot be read answers `500` and is logged with
//! its cause. No specification governs the report: our own design.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use aws_lc_rs::digest::{SHA256, digest};
use axum::extract::State;
use axum::response::{IntoResponse, Response};
use axum::{Extension, Json};
use ferrofed_operator_api::trust::{
    CertificateReport, CertificateUse, IssuerKind, KeySetSource, PublishedKey, TrustReport,
    TrustedIssuer,
};
use ferrofed_registry::id::EndpointId;
use ferrohealth_server::tls_client::TlsClient;
use http::HeaderMap;
use jiff::Timestamp;
use rustls::pki_types::CertificateDer;
use rustls::pki_types::pem::PemObject;
use x509_cert::Certificate;
use x509_cert::der::Decode;
use x509_cert::der::oid::ObjectIdentifier;
use x509_cert::time::Time;

use crate::auth::trust::Trust;
use crate::config::auth::{IssuerSettings, Verification};
use crate::config::server::ListenerFiles;
use crate::error::{self, Code};
use crate::jwks;
use crate::request_id;
use crate::state::AppState;

/// A certificate the report cannot describe.
#[derive(Debug, thiserror::Error)]
#[non_exhaustive]
pub enum TrustReportError {
    /// A certificate file cannot be read as PEM.
    #[error("the certificate file {} cannot be read", path.display())]
    Read {
        /// The file.
        path: PathBuf,
        /// What reading it reported.
        #[source]
        source: rustls::pki_types::pem::Error,
    },
    /// A certificate file holds no certificate.
    #[error("the certificate file {} holds no certificate", path.display())]
    Empty {
        /// The file.
        path: PathBuf,
    },
    /// A certificate is no DER X.509 certificate.
    #[error("a certificate is not a DER X.509 certificate")]
    Decode(#[source] x509_cert::der::Error),
    /// A certificate's validity lies outside the instants a timestamp
    /// holds.
    #[error("a certificate's validity lies outside the instants a timestamp holds")]
    Validity(#[source] jiff::Error),
    /// A signing key's public JWK does not read.
    #[error("a signing key's public JWK does not read")]
    Key(#[source] serde_json::Error),
}

/// `GET {base}/operator/trust`: the issuers, the published keys and the
/// certificates; `500` when a certificate or a key cannot be read.
pub async fn report(
    State(state): State<Arc<AppState>>,
    Extension(trust): Extension<Arc<Trust>>,
    headers: HeaderMap,
) -> Response {
    let request_id = request_id::of(&headers).unwrap_or_default().to_owned();
    let issuers = trust.gate().issuers().iter().map(issuer).collect();
    let federation = state.federation();
    // NOTE: no specification governs this: our own design; a gateway with no
    // registry has no member endpoint, so it presents no client identity and no key.
    let onward = federation
        .as_ref()
        .map_or_default(|federation| federation.onward_tls().clone());
    let listeners = state.listeners().clone();
    let keys = federation
        .as_deref()
        .map(|federation| jwks::published(federation.signing(), federation.client_keys()))
        .transpose()
        .map_err(TrustReportError::Key)
        .map(Option::unwrap_or_default);
    let certificates = tokio::task::spawn_blocking(move || certificates(&listeners, &onward)).await;
    let answer = match (keys, certificates) {
        (Ok(keys), Ok(Ok(certificates))) => Ok(TrustReport {
            issuers,
            keys: keys
                .into_iter()
                .map(|(role, key)| PublishedKey {
                    kid: key.kid().map(str::to_owned),
                    alg: key.algorithm().map(|alg| alg.to_string()),
                    thumbprint: key.thumbprint(),
                    role,
                })
                .collect(),
            certificates,
            replica: state.replica().to_string(),
        }),
        (Err(refusal), _) | (_, Ok(Err(refusal))) => Err(crate::chain(&refusal)),
        (_, Err(failure)) => Err(crate::chain(&failure)),
    };
    match answer {
        Ok(report) => Json(report).into_response(),
        Err(cause) => {
            tracing::error!(error = cause, "the trust report could not be read");
            error::fixed(Code::Internal, &request_id)
        }
    }
}

/// The issuer `settings` describe, as the report names it.
fn issuer(settings: &IssuerSettings) -> TrustedIssuer {
    let (kind, verification) = match &settings.verification {
        Verification::KeySet(key_set) => (
            key_set.kind,
            ferrofed_operator_api::trust::Verification::KeySet {
                source: if key_set.jwks_file.is_some() {
                    KeySetSource::File
                } else {
                    KeySetSource::Fetched
                },
            },
        ),
        Verification::Introspection(introspection) => (
            introspection.kind,
            ferrofed_operator_api::trust::Verification::Introspection {
                endpoint: introspection
                    .endpoint
                    .as_ref()
                    .map(|endpoint| endpoint.as_str().to_owned()),
            },
        ),
    };
    TrustedIssuer {
        issuer: settings.issuer.clone(),
        kind: match kind {
            ferrohealth_smart::kind::IssuerKind::Smart => IssuerKind::Smart,
            ferrohealth_smart::kind::IssuerKind::Federation => IssuerKind::Federation,
        },
        verification,
        audience: settings.verification.audience().to_vec(),
        contact_point: settings.verification.is_contact_point(),
        patients: settings.patient.is_some(),
    }
}

/// Every certificate of `listeners` and of the client identities `onward`
/// presents, in that order.
fn certificates(
    listeners: &ListenerFiles,
    onward: &BTreeMap<EndpointId, Arc<TlsClient>>,
) -> Result<Vec<CertificateReport>, TrustReportError> {
    let mut reports = Vec::new();
    let sides = [
        (
            &listeners.client,
            CertificateUse::ClientListener,
            CertificateUse::ClientListenerAnchor,
        ),
        (
            &listeners.admin,
            CertificateUse::AdminListener,
            CertificateUse::AdminListenerAnchor,
        ),
    ];
    for (file, served, anchor) in sides {
        let Some(file) = file else { continue };
        let chain = read(&file.certificate)?;
        let leaf = chain.first().ok_or_else(|| TrustReportError::Empty {
            path: file.certificate.clone(),
        })?;
        reports.push(described(served, leaf)?);
        if let Some(client_ca) = &file.client_ca {
            for certificate in &read(client_ca)? {
                reports.push(described(anchor.clone(), certificate)?);
            }
        }
    }
    for (endpoint, tls) in onward {
        if let Some(certificate) = tls.certificate() {
            let used = CertificateUse::Onward {
                endpoint: endpoint.as_str().to_owned(),
            };
            reports.push(described(used, certificate)?);
        }
    }
    Ok(reports)
}

/// Every certificate of the PEM file at `path`.
fn read(path: &Path) -> Result<Vec<CertificateDer<'static>>, TrustReportError> {
    let refused = |source| TrustReportError::Read {
        path: path.to_owned(),
        source,
    };
    let chain = CertificateDer::pem_file_iter(path)
        .map_err(refused)?
        .collect::<Result<Vec<_>, _>>()
        .map_err(refused)?;
    if chain.is_empty() {
        return Err(TrustReportError::Empty {
            path: path.to_owned(),
        });
    }
    Ok(chain)
}

/// The public facts of the certificate `der`, used as `used`.
fn described(used: CertificateUse, der: &[u8]) -> Result<CertificateReport, TrustReportError> {
    let certificate = Certificate::from_der(der).map_err(TrustReportError::Decode)?;
    let tbs = certificate.tbs_certificate();
    let validity = tbs.validity();
    Ok(CertificateReport {
        used,
        subject: tbs.subject().to_string(),
        issuer: tbs.issuer().to_string(),
        not_before: instant(validity.not_before)?.to_string(),
        not_after: instant(validity.not_after)?.to_string(),
        key: key_algorithm(&tbs.subject_public_key_info().algorithm.oid),
        sha256: fingerprint(der),
    })
}

/// `time` as an instant.
fn instant(time: Time) -> Result<Timestamp, TrustReportError> {
    jiff::SignedDuration::try_from(time.to_unix_duration())
        .and_then(Timestamp::from_duration)
        .map_err(TrustReportError::Validity)
}

/// The name of the public key algorithm `oid` (RFC 3279 §2.3, RFC 8410 §3,
/// RFC 9881 §2), or the OID itself for another.
fn key_algorithm(oid: &ObjectIdentifier) -> String {
    let name = match oid.to_string().as_str() {
        "1.2.840.113549.1.1.1" => "RSA",
        "1.2.840.10045.2.1" => "EC",
        "1.3.101.112" => "Ed25519",
        "1.3.101.113" => "Ed448",
        "2.16.840.1.101.3.4.3.17" => "ML-DSA-44",
        "2.16.840.1.101.3.4.3.18" => "ML-DSA-65",
        "2.16.840.1.101.3.4.3.19" => "ML-DSA-87",
        other => return other.to_owned(),
    };
    name.to_owned()
}

/// The SHA-256 fingerprint of `der`, upper-case hex pairs joined by colons.
fn fingerprint(der: &[u8]) -> String {
    digest(&SHA256, der)
        .as_ref()
        .iter()
        .map(|byte| format!("{byte:02X}"))
        .collect::<Vec<_>>()
        .join(":")
}

#[cfg(test)]
mod tests {
    use super::{fingerprint, key_algorithm};
    use x509_cert::der::oid::ObjectIdentifier;

    #[test]
    fn a_fingerprint_is_colon_joined_upper_case_hex() {
        let written = fingerprint(b"");
        assert!(
            written.starts_with("E3:B0:C4:42:98:FC:1C:14"),
            "the SHA-256 of nothing: {written}"
        );
        assert_eq!(95, written.len(), "32 pairs and 31 colons: {written}");
    }

    #[test]
    fn a_known_key_algorithm_is_named_and_another_is_its_oid() {
        assert_eq!(
            "EC",
            key_algorithm(&ObjectIdentifier::new_unwrap("1.2.840.10045.2.1"))
        );
        assert_eq!(
            "1.2.3.4",
            key_algorithm(&ObjectIdentifier::new_unwrap("1.2.3.4"))
        );
    }
}
