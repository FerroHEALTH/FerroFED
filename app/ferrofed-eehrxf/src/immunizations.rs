// SPDX-FileCopyrightText: Cadasto B.V.
// SPDX-License-Identifier: BUSL-1.1

//! The `Immunization` search and read on the FHIR face (MyHealth@EU
//! `NCPeH` API 10.0.0-ci, `CapabilityStatementMyHealthEu`).
//!
//! The guide lists `Immunization` `search-type` and `read` with `patient`,
//! `patient.identifier`, `status` and `date` (SHALL), `vaccine-code`
//! (SHOULD) and `target-disease` (MAY). The gateway answers them from the
//! vaccination histories it writes ([`crate::vaccination`]): each
//! `Immunization` of each history, named by an id of the face's, its
//! `patient` the face's `Patient`. The parameters beside the patient are
//! evaluated by the gateway on every immunisation ([`Criteria`]), as for
//! documents and prescriptions. Taking the immunisations from the written
//! histories, and naming each by its history and its place in it, are our
//! own design: no specification governs them. The parameters are read by
//! [`Criteria::immunizations`].

use fhir_types::codec::Value;

use crate::list::criteria::Criteria;
use crate::prescriptions::{SearchRefusal, SearchRequest};

/// The resource type searched and read.
pub const RESOURCE: &str = "Immunization";

/// Reads an immunisation search from the query string `query` of a
/// `GET`: the patient, and `_id`, `status`, `date`, `vaccine-code` and
/// `target-disease`; it pages nothing.
///
/// # Errors
///
/// The [`SearchRefusal`] the search is answered with.
pub fn search(query: Option<&str>) -> Result<SearchRequest, SearchRefusal> {
    SearchRequest::over(query, (Criteria::immunizations(), false))
}

/// The search a read of the immunisation `id` runs.
///
/// # Errors
///
/// [`SearchRefusal::Value`] when `id` is no `_id` value.
pub fn read(id: &str) -> Result<SearchRequest, SearchRefusal> {
    SearchRequest::read(id, Criteria::immunizations())
}

/// Every `Immunization` of the vaccination history `bundle`, a document
/// `Bundle` as JSON, in its order, each its resource and its place among
/// them.
#[must_use]
pub fn of_history(bundle: &Value) -> Vec<(usize, Value)> {
    bundle
        .get("entry")
        .and_then(Value::as_array)
        .unwrap_or_default()
        .iter()
        .filter_map(|entry| entry.get("resource"))
        .filter(|resource| resource.get("resourceType").and_then(Value::as_str) == Some(RESOURCE))
        .cloned()
        .enumerate()
        .collect()
}

/// Names `immunization` on the face: its id `id`, and its `patient` the
/// face's `Patient/{patient}`, the history's own reference being one no
/// searchset resolves.
pub fn named(immunization: &mut Value, id: &str, patient: &str) {
    if let Value::Object(object) = immunization {
        object.insert("id".to_owned(), Value::String(id.to_owned()));
        let mut reference = fhir_types::codec::Object::new();
        reference.insert(
            "reference".to_owned(),
            Value::String(format!("Patient/{patient}")),
        );
        object.insert("patient".to_owned(), Value::Object(reference));
    }
}

#[cfg(test)]
mod tests {
    use super::{Criteria, SearchRefusal, named, of_history, search};
    use crate::list::Subject;
    use fhir_types::codec::Value;
    use jiff::Timestamp;

    #[expect(
        clippy::disallowed_types,
        reason = "the test's fixtures and wire assertions are JSON"
    )]
    fn immunization() -> Value {
        Value::from_serde_json(serde_json::json!({
            "resourceType": "Immunization",
            "id": "imm-1",
            "status": "completed",
            "occurrenceDateTime": "2026-03-04",
            "vaccineCode": {"coding": [{"system": "http://snomed.info/sct", "code": "1119349007"}]},
            "protocolApplied": [{"targetDisease": [{"coding": [{"system": "http://snomed.info/sct", "code": "840539006"}]}], "doseNumberPositiveInt": 1}]
        }))
    }

    fn selects(query: &[(&str, &str)]) -> bool {
        let mut criteria = Criteria::immunizations();
        for (name, value) in query {
            assert_eq!(criteria.read(name, value), Ok(true), "{name}");
        }
        criteria.selects(&immunization(), Timestamp::UNIX_EPOCH)
    }

    #[test]
    fn each_parameter_selects_the_immunisation_it_describes() {
        for query in [
            [("status", "completed")],
            [("status", "http://hl7.org/fhir/event-status|completed")],
            [("date", "2026-03")],
            [("date", "ge2026-03-04")],
            [("vaccine-code", "http://snomed.info/sct|1119349007")],
            [("target-disease", "840539006")],
            [("_id", "imm-1")],
        ] {
            assert!(selects(&query), "{query:?}");
        }
    }

    #[test]
    fn each_parameter_excludes_an_immunisation_it_does_not_describe() {
        for query in [
            [("status", "not-done")],
            [("date", "2025")],
            [("vaccine-code", "http://loinc.org|1119349007")],
            [("target-disease", "1")],
            [("_id", "imm-2")],
        ] {
            assert!(!selects(&query), "{query:?}");
        }
    }

    #[test]
    fn the_search_reads_its_patient_and_refuses_every_other_form() {
        let read = search(Some(
            "patient.identifier=urn%3Aoid%3A2.999.1%7Cs-1&status=completed",
        ))
        .unwrap();
        assert_eq!(
            read.subject(),
            &Subject::Identifier {
                system: "urn:oid:2.999.1".to_owned(),
                value: "s-1".to_owned()
            }
        );
        let alone = search(Some("_id=imm-1")).unwrap();
        assert_eq!(alone.subject(), &Subject::Document("imm-1".to_owned()));
        for (query, refusal) in [
            ("", SearchRefusal::NoPatient),
            ("status=completed", SearchRefusal::NoPatient),
            ("patient.identifier=s-1", SearchRefusal::Unqualified),
            ("patient=a&patient=b", SearchRefusal::Several),
            ("patient=a&lot-number=1", SearchRefusal::Parameter),
            ("patient=a&status:not=completed", SearchRefusal::Parameter),
            ("patient=a&_format=xml", SearchRefusal::Format),
            ("patient=a&_count=2", SearchRefusal::Paging),
        ] {
            assert_eq!(search(Some(query)), Err(refusal), "{query}");
        }
        assert!(matches!(
            search(Some("patient=a&date=2026-13")),
            Err(SearchRefusal::Value(_))
        ));
    }

    #[test]
    #[expect(
        clippy::disallowed_types,
        reason = "the test's fixtures and wire assertions are JSON"
    )]
    fn the_immunisations_of_a_history_are_named_on_the_face() {
        let bundle = Value::from_serde_json(serde_json::json!({
            "resourceType": "Bundle",
            "type": "document",
            "entry": [
                {"resource": {"resourceType": "Composition"}},
                {"resource": {"resourceType": "Immunization", "id": "a", "patient": {"reference": "urn:uuid:p"}}},
                {"resource": {"resourceType": "Patient"}},
                {"resource": {"resourceType": "Immunization", "id": "b"}}
            ]
        }));
        let found = of_history(&bundle);
        assert_eq!(found.len(), 2);
        let (place, mut first) = found.into_iter().next().unwrap();
        assert_eq!(place, 0);
        named(&mut first, "face-1", "patient-1");
        assert_eq!(first.get("id").and_then(Value::as_str), Some("face-1"));
        assert_eq!(
            first
                .get("patient")
                .and_then(|patient| patient.get("reference"))
                .and_then(Value::as_str),
            Some("Patient/patient-1")
        );
    }
}
