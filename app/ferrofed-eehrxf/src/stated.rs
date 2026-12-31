// SPDX-FileCopyrightText: Cadasto B.V.
// SPDX-License-Identifier: BUSL-1.1

//! Who a member says one of its records is of, compared between its records.
//!
//! A patient index can wrongly join two people, and a member then answers for
//! both as one patient. Where the member's own answer carries a FHIR R4
//! `Patient`, its names, birth date and gender are compared, and a difference
//! is said beside the answer, by element and never by value. Two records of
//! one person can differ too (a new name, a typing error), so it refuses
//! nothing. No specification governs this: our own design.

use std::collections::BTreeSet;
use std::fmt;

use fhir_types::codec::Value;

/// What one record's `Patient` states of the person.
///
/// `Debug` shows which elements it states, never a value.
#[derive(Clone, Default, PartialEq, Eq)]
pub struct Stated {
    /// Every `name.family`, in lower case.
    families: BTreeSet<String>,
    /// Every `name.given`, in lower case.
    given: BTreeSet<String>,
    /// `birthDate`, a FHIR `date` that may be a year or a month alone.
    birth_date: Option<String>,
    /// `gender`, when it is another code than `unknown`.
    gender: Option<String>,
}

impl fmt::Debug for Stated {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Stated")
            .field("families", &self.families.len())
            .field("given", &self.given.len())
            .field("birth_date", &self.birth_date.is_some())
            .field("gender", &self.gender.is_some())
            .finish()
    }
}

impl Stated {
    /// What the `Patient` resource `patient` states.
    ///
    /// An element that is absent, or of another JSON kind than FHIR R4 gives
    /// it, is not stated.
    #[must_use]
    pub fn by_patient(patient: &Value) -> Self {
        let names = || array(patient.get("name"));
        Self {
            families: names()
                .filter_map(|name| lower(name.get("family")))
                .collect(),
            given: names()
                .flat_map(|name| array(name.get("given")))
                .filter_map(|given| lower(Some(given)))
                .collect(),
            birth_date: lower(patient.get("birthDate")),
            gender: lower(patient.get("gender")).filter(|gender| gender != "unknown"),
        }
    }

    /// What the one `Patient` of the document `Bundle` `document` states:
    /// nothing when it holds none, or several.
    #[must_use]
    pub fn by_document(document: &Value) -> Self {
        let mut patients = array(document.get("entry"))
            .filter_map(|entry| entry.get("resource"))
            .filter(|held| held.get("resourceType").and_then(Value::as_str) == Some("Patient"));
        match (patients.next(), patients.next()) {
            (Some(patient), None) => Self::by_patient(patient),
            _ => Self::default(),
        }
    }
}

/// The items of `held`, none when it is no array.
fn array(held: Option<&Value>) -> impl Iterator<Item = &Value> {
    held.and_then(Value::as_array).into_iter().flatten()
}

/// The text `held` in lower case, `None` when it is no text or empty.
fn lower(held: Option<&Value>) -> Option<String> {
    let text = held?.as_str()?.trim().to_lowercase();
    (!text.is_empty()).then_some(text)
}

/// The elements two of `records` state differently, each once.
///
/// An element only one of them states is no difference, and neither is a
/// birth date that is the other's year or month, or a name they share.
#[must_use]
pub fn differing(records: &[&Stated]) -> Vec<&'static str> {
    type Apart = fn(&Stated, &Stated) -> bool;
    let elements: [(&'static str, Apart); 3] = [
        ("name", |one, other| {
            disjoint(&one.families, &other.families) || disjoint(&one.given, &other.given)
        }),
        ("birth date", |one, other| {
            matches!(
                (&one.birth_date, &other.birth_date),
                (Some(one), Some(other))
                    if !one.starts_with(other.as_str()) && !other.starts_with(one.as_str())
            )
        }),
        (
            "sex",
            |one, other| matches!((&one.gender, &other.gender), (Some(one), Some(other)) if one != other),
        ),
    ];
    elements
        .into_iter()
        .filter(|(_, apart)| {
            records
                .iter()
                .enumerate()
                .any(|(at, one)| records.iter().skip(at).any(|other| apart(one, other)))
        })
        .map(|(element, _)| element)
        .collect()
}

/// Whether `one` and `other` both hold names and share none.
fn disjoint(one: &BTreeSet<String>, other: &BTreeSet<String>) -> bool {
    !one.is_empty() && !other.is_empty() && one.is_disjoint(other)
}

/// The sentence that says the records the member `named` holds of the
/// patient state the elements `differing` differently, `None` for none.
#[must_use]
pub fn doubt(named: &str, differing: &[&'static str]) -> Option<String> {
    (!differing.is_empty()).then(|| {
        format!(
            "The records {named} holds of this patient state a different {}: they may be of two people, so check whose they are before using them.",
            differing.join(" and a different ")
        )
    })
}

#[cfg(test)]
mod tests {
    use super::{Stated, differing, doubt};

    /// What the `Patient` with the elements `elements` states.
    fn stated(elements: &str) -> Stated {
        let patient = format!("{{\"resourceType\":\"Patient\"{elements}}}");
        Stated::by_patient(&serde_json::from_str(&patient).expect("a resource"))
    }

    #[test]
    fn each_element_two_records_state_differently_is_named() {
        let one = stated(
            r#","name":[{"family":"Synthetic-One","given":["Ada"]}],"birthDate":"1970-01-01","gender":"female""#,
        );
        for (other, named) in [
            (r#","name":[{"family":"Synthetic-Two"}]"#, vec!["name"]),
            (
                r#","name":[{"family":"Synthetic-One","given":["Bea"]}]"#,
                vec!["name"],
            ),
            (r#","birthDate":"1970-01-02""#, vec!["birth date"]),
            (r#","gender":"male""#, vec!["sex"]),
            (
                r#","name":[{"family":"Other"}],"birthDate":"1971","gender":"male""#,
                vec!["name", "birth date", "sex"],
            ),
        ] {
            let other = stated(other);
            assert_eq!(named, differing(&[&one, &other]), "{other:?}");
            assert_eq!(named, differing(&[&other, &one]), "either way round");
        }
    }

    #[test]
    fn what_one_record_leaves_out_or_states_less_exactly_is_no_difference() {
        let one = stated(
            r#","name":[{"family":"Synthetic-One","given":["Ada","Bea"]}],"birthDate":"1970-01-01","gender":"female""#,
        );
        for other in [
            "",
            r#","name":[{"family":"New"},{"use":"old","family":"SYNTHETIC-ONE ","given":["bea"]}]"#,
            r#","birthDate":"1970-01""#,
            r#","gender":"unknown""#,
            r#","name":"no array","birthDate":1970,"gender":null"#,
        ] {
            let other = stated(other);
            assert!(differing(&[&one, &other]).is_empty(), "{other:?}");
        }
        assert!(differing(&[&one]).is_empty(), "one record");
        assert!(differing(&[]).is_empty(), "no record");
    }

    #[test]
    fn a_document_states_what_its_one_patient_does() {
        let patient = r#"{"resource":{"resourceType":"Patient","birthDate":"1970-01-01"}}"#;
        let of = |entries: &str| {
            let document = format!("{{\"resourceType\":\"Bundle\",\"entry\":[{entries}]}}");
            Stated::by_document(&serde_json::from_str(&document).expect("a resource"))
        };
        assert_eq!(stated(r#","birthDate":"1970-01-01""#), of(patient));
        assert_eq!(Stated::default(), of(""));
        assert_eq!(Stated::default(), of(&format!("{patient},{patient}")));
    }

    #[test]
    fn neither_the_sentence_nor_a_debug_rendering_quotes_a_value() {
        let one = stated(r#","name":[{"family":"Synthetic-One"}],"birthDate":"1970-01-01""#);
        let other = stated(r#","name":[{"family":"Synthetic-Two"}],"birthDate":"1980-01-01""#);
        let said = doubt("node-a-pub", &differing(&[&one, &other])).expect("a difference");
        assert!(
            said.contains("state a different name and a different birth date:"),
            "{said}"
        );
        for shown in [said, format!("{one:?}")] {
            assert!(
                !shown.to_lowercase().contains("synthetic") && !shown.contains("19"),
                "{shown}"
            );
        }
        assert_eq!(None, doubt("node-a-pub", &[]));
    }
}
