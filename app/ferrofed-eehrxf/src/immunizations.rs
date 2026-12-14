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
//! own design: no specification governs them.

use fhir_search::date::DateValue;
use fhir_search::token::Token;
use fhir_types::codec::Value;
use jiff::Timestamp;

use crate::face::FHIR_JSON;
use crate::list::Subject;
use crate::list::criteria::{
    CriterionError, code_matches, coded, concepts, dated, dates, ids, items, point, tokens,
};

/// The resource type searched and read.
pub const RESOURCE: &str = "Immunization";

/// The implicit system of `Immunization.status` (FHIR R4
/// `immunization-status`, drawn from `event-status`).
const STATUS: &str = "http://hl7.org/fhir/event-status";

/// The `_format` values that ask for FHIR JSON.
const JSON_FORMATS: [&str; 3] = ["json", "application/json", FHIR_JSON];

/// One parameter the gateway evaluates, with the values one occurrence ORs.
#[derive(Clone, PartialEq, Eq)]
enum Criterion {
    /// `_id`: the immunisation's id on the face.
    Id(Vec<String>),
    /// `status`: `Immunization.status`.
    Status(Vec<Token>),
    /// `date`: `Immunization.occurrence` (FHIR R4 `clinical-date`).
    Date(Vec<DateValue>),
    /// `vaccine-code`: `Immunization.vaccineCode`.
    VaccineCode(Vec<Token>),
    /// `target-disease`: `Immunization.protocolApplied.targetDisease`.
    TargetDisease(Vec<Token>),
}

/// Every evaluated parameter an immunisation search gives.
#[derive(Clone, Default, PartialEq, Eq)]
pub struct Criteria {
    criteria: Vec<Criterion>,
}

impl std::fmt::Debug for Criteria {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Criteria")
            .field("criteria", &self.criteria.len())
            .finish()
    }
}

impl Criteria {
    /// Reads the parameter `name` with the value `value` into the criteria.
    ///
    /// Returns `Ok(false)` when `name` is no parameter the gateway
    /// evaluates, so the caller decides what it means.
    ///
    /// # Errors
    ///
    /// A [`CriterionError`] when a value is outside its parameter's grammar.
    pub fn read(&mut self, name: &str, value: &str) -> Result<bool, CriterionError> {
        let criterion = match name {
            "_id" => Criterion::Id(ids(value)?),
            "status" => Criterion::Status(tokens(value, "status")?),
            "date" => Criterion::Date(dates(value, "date")?),
            "vaccine-code" => Criterion::VaccineCode(tokens(value, "vaccine-code")?),
            "target-disease" => Criterion::TargetDisease(tokens(value, "target-disease")?),
            _ => return Ok(false),
        };
        self.criteria.push(criterion);
        Ok(true)
    }

    /// Returns whether `immunization`, an `Immunization` as JSON, meets
    /// every criterion, the instant `now` deciding an `ap` date.
    #[must_use]
    pub fn selects(&self, immunization: &Value, now: Timestamp) -> bool {
        self.criteria
            .iter()
            .all(|criterion| criterion.selects(immunization, now))
    }
}

impl Criterion {
    /// Whether `immunization` meets one of the values.
    fn selects(&self, immunization: &Value, now: Timestamp) -> bool {
        match self {
            Self::Id(ids) => immunization
                .get("id")
                .and_then(Value::as_str)
                .is_some_and(|id| ids.iter().any(|wanted| wanted == id)),
            Self::Status(tokens) => immunization
                .get("status")
                .and_then(Value::as_str)
                .is_some_and(|status| {
                    tokens
                        .iter()
                        .any(|token| code_matches(token, STATUS, status, false))
                }),
            // NOTE: FHIR R4 clinical-date reads Immunization.occurrence; an occurrenceString is no
            // date, so it matches no value.
            Self::Date(values) => immunization
                .get("occurrenceDateTime")
                .and_then(Value::as_str)
                .and_then(point)
                .is_some_and(|target| values.iter().any(|value| dated(value, target, now))),
            Self::VaccineCode(tokens) => concepts(immunization.get("vaccineCode").into_iter())
                .any(|coding| coded(tokens, coding)),
            Self::TargetDisease(tokens) => concepts(
                items(immunization, "protocolApplied")
                    .flat_map(|applied| items(applied, "targetDisease")),
            )
            .any(|coding| coded(tokens, coding)),
        }
    }
}

/// The patient an immunisation search names, and the parameters beside it.
#[derive(Clone, PartialEq, Eq)]
pub struct SearchRequest {
    subject: Subject,
    criteria: Criteria,
}

impl std::fmt::Debug for SearchRequest {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("SearchRequest")
            .field("subject", &self.subject)
            .field("criteria", &self.criteria)
            .finish()
    }
}

/// Why an immunisation search is refused, naming no value it carries.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[non_exhaustive]
pub enum SearchRefusal {
    /// The search names neither `patient.identifier` nor `patient`, nor
    /// one immunisation by `_id`.
    #[error(
        "the search names the patient by patient.identifier=system|value or patient=Patient/id, \
         or one immunisation by _id"
    )]
    NoPatient,
    /// The patient is named more than once, or several patients are.
    #[error("the search names one patient")]
    Several,
    /// The identifier has no system or no value.
    #[error("the identifier names its system and its value as system|value")]
    Unqualified,
    /// The search carries a parameter or a modifier the face does not take.
    #[error(
        "the search takes patient.identifier, patient, _id, status, date, vaccine-code, \
         target-disease and _format alone, with no modifier"
    )]
    Parameter,
    /// A value is outside its parameter's grammar.
    #[error(transparent)]
    Value(#[from] CriterionError),
    /// The `_format` asks for something other than FHIR JSON.
    #[error("the face answers application/fhir+json alone")]
    Format,
}

impl SearchRequest {
    /// Returns how the search names its patient.
    #[must_use]
    pub fn subject(&self) -> &Subject {
        &self.subject
    }

    /// Returns whether `immunization`, an `Immunization` as JSON, meets
    /// every parameter the search gives beside the patient.
    #[must_use]
    pub fn selects(&self, immunization: &Value, now: Timestamp) -> bool {
        self.criteria.selects(immunization, now)
    }

    /// Reads the search from the query string `query` of a `GET`.
    ///
    /// # Errors
    ///
    /// The [`SearchRefusal`] the search is answered with.
    pub fn from_query(query: Option<&str>) -> Result<Self, SearchRefusal> {
        let pairs = url::form_urlencoded::parse(query.unwrap_or_default().as_bytes());
        let mut subject = None;
        let mut criteria = Criteria::default();
        let mut named_ids = Vec::new();
        for (name, value) in pairs {
            match &*name {
                // NOTE: FHIR R4 search, several values; a comma separates the values a parameter
                // ORs, so a value holding one names several patients.
                "patient.identifier" | "patient" => {
                    if value.contains(',') {
                        return Err(SearchRefusal::Several);
                    }
                    let named = if name == "patient" {
                        Subject::Patient(value.into_owned())
                    } else {
                        identified(&value)?
                    };
                    if subject.replace(named).is_some() {
                        return Err(SearchRefusal::Several);
                    }
                }
                "_format" => {
                    if !JSON_FORMATS.contains(&&*value) {
                        return Err(SearchRefusal::Format);
                    }
                }
                other => {
                    if other == "_id" {
                        named_ids.push(value.clone().into_owned());
                    }
                    if !criteria.read(other, &value)? {
                        return Err(SearchRefusal::Parameter);
                    }
                }
            }
        }
        // NOTE: no specification governs this: our own design; one `_id` of one value names the
        // immunisation's patient through the record of the id, as a read by id does.
        let subject = match (subject, named_ids.as_slice()) {
            (Some(subject), _) => subject,
            (None, [id]) if !id.contains(',') => Subject::Document(id.clone()),
            (None, _) => return Err(SearchRefusal::NoPatient),
        };
        Ok(Self { subject, criteria })
    }

    /// The search a read of the immunisation `id` runs: its patient named by
    /// the id, and the immunisation the id names selected.
    ///
    /// # Errors
    ///
    /// [`SearchRefusal::Value`] when `id` is no `_id` value.
    pub fn read(id: &str) -> Result<Self, SearchRefusal> {
        let mut criteria = Criteria::default();
        criteria.read("_id", &fhir_search::escape::escape(id))?;
        Ok(Self {
            subject: Subject::Document(id.to_owned()),
            criteria,
        })
    }
}

/// The patient `identifier`, a `patient.identifier` value, names.
fn identified(identifier: &str) -> Result<Subject, SearchRefusal> {
    let (system, value) = identifier
        .split_once('|')
        .ok_or(SearchRefusal::Unqualified)?;
    if system.is_empty() || value.is_empty() {
        return Err(SearchRefusal::Unqualified);
    }
    Ok(Subject::Identifier {
        system: system.to_owned(),
        value: value.to_owned(),
    })
}

/// Every `Immunization` of the vaccination history `bundle`, a document
/// `Bundle` as JSON, in its order, each its resource and its place among
/// them.
#[must_use]
pub fn of_history(bundle: &Value) -> Vec<(usize, Value)> {
    items(bundle, "entry")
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
    use super::{Criteria, SearchRefusal, SearchRequest, Subject, named, of_history};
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
        let mut criteria = Criteria::default();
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
        let read = SearchRequest::from_query(Some(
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
        let alone = SearchRequest::from_query(Some("_id=imm-1")).unwrap();
        assert_eq!(alone.subject(), &Subject::Document("imm-1".to_owned()));
        for (query, refusal) in [
            ("", SearchRefusal::NoPatient),
            ("status=completed", SearchRefusal::NoPatient),
            ("patient.identifier=s-1", SearchRefusal::Unqualified),
            ("patient=a&patient=b", SearchRefusal::Several),
            ("patient=a&lot-number=1", SearchRefusal::Parameter),
            ("patient=a&status:not=completed", SearchRefusal::Parameter),
            ("patient=a&_format=xml", SearchRefusal::Format),
        ] {
            assert_eq!(
                SearchRequest::from_query(Some(query)),
                Err(refusal),
                "{query}"
            );
        }
        assert!(matches!(
            SearchRequest::from_query(Some("patient=a&date=2026-13")),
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
