// SPDX-FileCopyrightText: Cadasto B.V.
// SPDX-License-Identifier: BUSL-1.1

//! A person named by demographics or by a wallet's identification data.
//!
//! A demographics service identifies the person (Implementing Regulation
//! (EU) 2026/2099 Art 4(1) and (2)) from what the professional or the EU
//! digital identity wallet gives.
//!
//! The attributes are those the EUDI PID Rulebook §2.2 lists that identify a
//! person: the family and given names, the birth date, the place of birth
//! and the nationalities, with the administrative gender and any identifier
//! a presentation carries beside them. Every value is directly identifying:
//! `Debug` counts or flags each one and never shows it, and the type has no
//! `Display`.

use std::fmt;

use secrecy::SecretString;

/// The administrative gender of a person (FHIR R4 `administrative-gender`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Gender {
    /// `male`.
    Male,
    /// `female`.
    Female,
    /// `other`.
    Other,
    /// `unknown`.
    Unknown,
}

impl Gender {
    /// The gender the FHIR R4 `administrative-gender` code `code` names.
    #[must_use]
    pub fn from_code(code: &str) -> Option<Self> {
        match code {
            "male" => Some(Self::Male),
            "female" => Some(Self::Female),
            "other" => Some(Self::Other),
            "unknown" => Some(Self::Unknown),
            _ => None,
        }
    }
}

/// Where a person was born: a locality, a region and an ISO 3166-1
/// country code, as the EUDI PID `place_of_birth` names them.
#[derive(Default)]
pub struct BirthPlace {
    /// The locality.
    pub locality: Option<SecretString>,
    /// The region.
    pub region: Option<SecretString>,
    /// The ISO 3166-1 country code.
    pub country: Option<String>,
}

impl fmt::Debug for BirthPlace {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("BirthPlace")
            .field("locality", &self.locality.is_some())
            .field("region", &self.region.is_some())
            .field("country", &self.country.is_some())
            .finish()
    }
}

/// The demographics a demographics service is asked to identify one person
/// by.
#[derive(Default)]
pub struct Person {
    /// Each identifier of the person, its system and its value.
    pub identifiers: Vec<(String, SecretString)>,
    /// The family name.
    pub family: Option<SecretString>,
    /// The given names, in order.
    pub given: Vec<SecretString>,
    /// The birth date, a FHIR `date`.
    pub birth_date: Option<SecretString>,
    /// The administrative gender.
    pub gender: Option<Gender>,
    /// The place of birth.
    pub birth_place: Option<BirthPlace>,
    /// Each nationality, an ISO 3166-1 country code.
    pub nationalities: Vec<String>,
}

impl Person {
    /// Whether the person is named by anything a service can match on.
    #[must_use]
    pub fn names_anything(&self) -> bool {
        !self.identifiers.is_empty()
            || self.family.is_some()
            || !self.given.is_empty()
            || self.birth_date.is_some()
            || self.gender.is_some()
            || self.birth_place.is_some()
            || !self.nationalities.is_empty()
    }
}

impl fmt::Debug for Person {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Person")
            .field("identifiers", &self.identifiers.len())
            .field("family", &self.family.is_some())
            .field("given", &self.given.len())
            .field("birth_date", &self.birth_date.is_some())
            .field("gender", &self.gender.is_some())
            .field("birth_place", &self.birth_place)
            .field("nationalities", &self.nationalities.len())
            .finish()
    }
}

#[cfg(test)]
mod tests {
    use secrecy::SecretString;

    use super::{BirthPlace, Gender, Person};

    #[test]
    fn no_debug_shows_a_value() {
        let person = Person {
            identifiers: vec![(
                String::from("urn:oid:2.999.1"),
                SecretString::from("synthetic-id-7q"),
            )],
            family: Some(SecretString::from("Synthetic-family-3k")),
            given: vec![SecretString::from("Synthetic-given-9m")],
            birth_date: Some(SecretString::from("1970-01-01")),
            gender: Some(Gender::Female),
            birth_place: Some(BirthPlace {
                locality: Some(SecretString::from("Synthetic-town-2p")),
                region: None,
                country: Some(String::from("NL")),
            }),
            nationalities: vec![String::from("NL")],
        };
        let shown = format!("{person:?}");
        for value in ["7q", "3k", "9m", "1970", "2p"] {
            assert!(!shown.contains(value), "{shown}");
        }
        assert!(person.names_anything());
        assert!(!Person::default().names_anything());
    }

    #[test]
    fn a_gender_is_read_from_its_code() {
        assert_eq!(Some(Gender::Female), Gender::from_code("female"));
        assert_eq!(None, Gender::from_code("F"));
    }
}
