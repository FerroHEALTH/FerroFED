// SPDX-FileCopyrightText: Cadasto B.V.
// SPDX-License-Identifier: BUSL-1.1

//! The `MedicationRequest` search parameters the gateway evaluates on every
//! prescription it lists.
//!
//! They are the MyHealth@EU national contact point API's
//! (`myhealth.eu.fhir.ncp-api` 10.0.0-ci, `CapabilityStatementMyHealthEu`)
//! beside the patient: `authoredon` (`MedicationRequest-authoredon`, a date
//! with its prefix), `status` (`medications-status`) and `identifier`
//! (`clinical-identifier`), tokens, and `medication`
//! (`medications-medication`), a reference. Repeated parameters must all
//! match and the comma-separated values of one are alternatives (FHIR R4
//! search §3.1.1.4.2); a prescription that lacks the element a parameter
//! reads matches none of its values.

use fhir_search::date::DateValue;
use fhir_search::escape::split;
use fhir_search::token::Token;
use fhir_types::codec::Value;
use jiff::Timestamp;

use crate::list::criteria::{
    CriterionError, code_matches, dated, dates, items, names, point, tokens,
};

/// The implicit system of `MedicationRequest.status` (FHIR R4
/// `medicationrequest-status`).
const STATUS: &str = "http://hl7.org/fhir/CodeSystem/medicationrequest-status";

/// The resource type a `medication` reference names.
const MEDICATION: &str = "Medication/";

/// One parameter the gateway evaluates, with the values one occurrence ORs.
#[derive(Clone, PartialEq, Eq)]
enum Criterion {
    /// `authoredon`: `MedicationRequest.authoredOn`.
    AuthoredOn(Vec<DateValue>),
    /// `status`: `MedicationRequest.status`.
    Status(Vec<Token>),
    /// `identifier`: `MedicationRequest.identifier`.
    Identifier(Vec<Token>),
    /// `medication`: `MedicationRequest.medicationReference`, each value
    /// the `Medication` id it names.
    Medication(Vec<String>),
}

/// Every evaluated parameter a prescription search gives.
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
            "authoredon" => Criterion::AuthoredOn(dates(value, "authoredon")?),
            "status" => Criterion::Status(tokens(value, "status")?),
            "identifier" => Criterion::Identifier(tokens(value, "identifier")?),
            "medication" => Criterion::Medication(
                split(value, ',')
                    .iter()
                    .map(|reference| named_medication(reference).to_owned())
                    .collect(),
            ),
            _ => return Ok(false),
        };
        self.criteria.push(criterion);
        Ok(true)
    }

    /// Returns whether `prescription`, a `MedicationRequest` as JSON, meets
    /// every criterion, the instant `now` deciding an `ap` date.
    #[must_use]
    pub fn selects(&self, prescription: &Value, now: Timestamp) -> bool {
        self.criteria
            .iter()
            .all(|criterion| criterion.selects(prescription, now))
    }
}

impl Criterion {
    /// Whether `prescription` meets one of the values.
    fn selects(&self, prescription: &Value, now: Timestamp) -> bool {
        match self {
            Self::AuthoredOn(values) => prescription
                .get("authoredOn")
                .and_then(Value::as_str)
                .and_then(point)
                .is_some_and(|target| values.iter().any(|value| dated(value, target, now))),
            Self::Status(tokens) => prescription
                .get("status")
                .and_then(Value::as_str)
                .is_some_and(|status| {
                    tokens
                        .iter()
                        .any(|token| code_matches(token, STATUS, status, false))
                }),
            Self::Identifier(tokens) => items(prescription, "identifier").any(|identifier| {
                let system = identifier.get("system").and_then(Value::as_str);
                let value = identifier.get("value").and_then(Value::as_str);
                tokens.iter().any(|token| names(token, system, value))
            }),
            Self::Medication(ids) => prescription
                .get("medicationReference")
                .and_then(|reference| reference.get("reference"))
                .and_then(Value::as_str)
                .filter(|reference| !reference.starts_with('#'))
                .is_some_and(|reference| {
                    let held = named_medication(reference);
                    ids.iter().any(|id| id == held)
                }),
        }
    }
}

/// The `Medication` id a reference names: the part after its last
/// `Medication/`, or the reference itself when it names no type
/// (FHIR R4 search §3.1.1.4.11: `[id]`, `[type]/[id]` or an absolute URL).
// NOTE: no specification governs this: our own design; a member's absolute base is not the
// face's, so a reference is compared by the Medication id it ends in.
fn named_medication(reference: &str) -> &str {
    reference
        .rsplit_once(MEDICATION)
        .map_or(reference, |(_, id)| id)
}

#[cfg(test)]
mod tests {
    use super::Criteria;
    use fhir_types::codec::Value;
    use jiff::Timestamp;

    #[expect(
        clippy::disallowed_types,
        reason = "the test's fixtures and wire assertions are JSON"
    )]
    fn prescription() -> Value {
        Value::from_serde_json(serde_json::json!({
            "resourceType": "MedicationRequest",
            "status": "active",
            "authoredOn": "2026-10-21T08:00:00Z",
            "identifier": [{"system": "urn:oid:2.999.5", "value": "rx-1"}],
            "medicationReference": {"reference": "Medication/med-1"}
        }))
    }

    fn selects(query: &[(&str, &str)]) -> bool {
        let mut criteria = Criteria::default();
        for (name, value) in query {
            assert_eq!(criteria.read(name, value), Ok(true), "{name}");
        }
        criteria.selects(&prescription(), Timestamp::UNIX_EPOCH)
    }

    #[test]
    fn each_parameter_selects_the_prescription_it_describes() {
        for query in [
            [("authoredon", "2026-10-21")],
            [("authoredon", "ge2026-10")],
            [("status", "active")],
            [(
                "status",
                "http://hl7.org/fhir/CodeSystem/medicationrequest-status|active",
            )],
            [("status", "stopped,active")],
            [("identifier", "urn:oid:2.999.5|rx-1")],
            [("identifier", "rx-1")],
            [("medication", "Medication/med-1")],
            [("medication", "med-1")],
            [(
                "medication",
                "https://fhir.example.org/base/Medication/med-1",
            )],
        ] {
            assert!(selects(&query), "{query:?}");
        }
    }

    #[test]
    fn each_parameter_excludes_a_prescription_it_does_not_describe() {
        for query in [
            [("authoredon", "lt2026-10-21")],
            [("status", "completed")],
            [("status", "http://snomed.info/sct|active")],
            [("identifier", "urn:oid:2.999.6|rx-1")],
            [("medication", "Medication/med-2")],
        ] {
            assert!(!selects(&query), "{query:?}");
        }
    }

    #[test]
    #[expect(
        clippy::disallowed_types,
        reason = "the test's fixtures and wire assertions are JSON"
    )]
    fn a_contained_or_coded_medication_matches_no_reference() {
        for medication in [
            serde_json::json!({"medicationReference": {"reference": "#med-1"}}),
            serde_json::json!({"medicationCodeableConcept": {"coding": [{"code": "med-1"}]}}),
        ] {
            let mut criteria = Criteria::default();
            assert_eq!(criteria.read("medication", "med-1"), Ok(true));
            let held = Value::from_serde_json(medication);
            assert!(!criteria.selects(&held, Timestamp::UNIX_EPOCH));
        }
    }

    #[test]
    fn repetitions_are_anded_and_a_malformed_value_is_refused() {
        assert!(!selects(&[("status", "active"), ("authoredon", "2025")]));
        let mut criteria = Criteria::default();
        assert!(criteria.read("authoredon", "2026-13").is_err());
        assert!(criteria.read("status", "|").is_err());
        assert_eq!(criteria.read("intent", "order"), Ok(false));
    }
}
