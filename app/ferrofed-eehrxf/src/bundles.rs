// SPDX-FileCopyrightText: Cadasto B.V.
// SPDX-License-Identifier: BUSL-1.1

//! The `Bundle` search on the FHIR face (MyHealth@EU `NCPeH` API 10.0.0-ci,
//! `CapabilityStatementMyHealthEu`).
//!
//! The guide lists `Bundle` `search-type` with `identifier` and `patient`
//! and defines neither. `identifier` follows FHIR R4 `Bundle-identifier`,
//! `Bundle.identifier`. `patient` is FerroFED's own design: a document
//! `Bundle` whose first entry is a `Composition` with a `subject`, among the
//! documents the list names for the patient, after FHIR R4
//! `Bundle-composition` chained to the composition's subject. The search
//! names the patient as the other searches of the face do
//! ([`SearchRequest::over`]) and pages nothing.

use fhir_types::codec::Value;

use crate::list::criteria::Criteria;
use crate::prescriptions::{SearchRefusal, SearchRequest};

/// The resource type searched.
pub const RESOURCE: &str = "Bundle";

/// Reads a document search from the query string `query` of a `GET`: the
/// patient, and `identifier`.
///
/// # Errors
///
/// The [`SearchRefusal`] the search is answered with, among them
/// [`SearchRefusal::NoPatient`] for a search that names no patient, since
/// the gateway holds no document of its own to find one in.
pub fn search(query: Option<&str>) -> Result<SearchRequest, SearchRefusal> {
    SearchRequest::over(query, (Criteria::bundles(), false))
}

/// Whether `bundle` is a FHIR document whose first entry is a
/// `Composition` with a `subject` (FHIR R4 `bdl-11`, `Bundle-composition`).
#[must_use]
pub fn is_document(bundle: &Value) -> bool {
    let composition = bundle
        .get("entry")
        .and_then(Value::as_array)
        .and_then(|entries| entries.first())
        .and_then(|entry| entry.get("resource"));
    bundle.get("resourceType").and_then(Value::as_str) == Some(RESOURCE)
        && bundle.get("type").and_then(Value::as_str) == Some("document")
        && composition.is_some_and(|composition| {
            composition.get("resourceType").and_then(Value::as_str) == Some("Composition")
                && composition.get("subject").is_some()
        })
}

#[cfg(test)]
mod tests {
    use super::{is_document, search};
    use crate::list::Subject;
    use crate::prescriptions::SearchRefusal;
    use fhir_types::codec::Value;

    #[test]
    fn the_search_names_a_patient_and_takes_identifier_alone() {
        let read = search(Some("patient=Patient%2Fp-1&identifier=urn%3Auuid%3A1")).unwrap();
        assert_eq!(read.subject(), &Subject::Patient("Patient/p-1".to_owned()));
        for (query, refusal) in [
            ("identifier=urn%3Auuid%3A1", SearchRefusal::NoPatient),
            ("patient=a&type=document", SearchRefusal::Parameter),
            ("patient=a&_id=x", SearchRefusal::Parameter),
            ("patient=a&_count=1", SearchRefusal::Paging),
        ] {
            assert_eq!(search(Some(query)), Err(refusal), "{query}");
        }
    }

    #[test]
    #[expect(
        clippy::disallowed_types,
        reason = "the test's fixtures and wire assertions are JSON"
    )]
    fn a_document_opens_with_a_composition_that_names_its_subject() {
        let document = |entries: serde_json::Value, kind: &str| {
            Value::from_serde_json(
                serde_json::json!({"resourceType": "Bundle", "type": kind, "entry": entries}),
            )
        };
        let composition = serde_json::json!([{"resource": {"resourceType": "Composition", "subject": {"reference": "urn:uuid:p"}}}]);
        assert!(is_document(&document(composition.clone(), "document")));
        assert!(!is_document(&document(composition, "collection")));
        assert!(!is_document(&document(
            serde_json::json!([{"resource": {"resourceType": "Composition"}}]),
            "document"
        )));
        assert!(!is_document(&document(serde_json::json!([]), "document")));
    }
}
