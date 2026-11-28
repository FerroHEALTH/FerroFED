// SPDX-FileCopyrightText: Cadasto B.V.
// SPDX-License-Identifier: BUSL-1.1

//! A person named by demographics as the input of an ITI-119 Patient
//! Demographics Match (§2:3.119.4.1.2): the input Patient holds "the
//! demographic information for which the Patient Demographics Consumer
//! desires a match", and `onlyCertainMatches` is set, so the Supplier
//! returns a match only when it is certain of it (Cases 3 to 5 of
//! §2:3.119.4.1.3).

use crate::role::person::{Gender, Person};
use ihe_iti::pdqm::error::InvalidInput;
use ihe_iti::pdqm::input::{self, MatchInput};

/// The ITI-119 input that asks the Supplier for the one person `person`
/// names, with `onlyCertainMatches` set.
///
/// # Errors
/// The [`InvalidInput`] of a value the input refuses: a birth date that is
/// no FHIR `date`, a country that is no ISO 3166-1 code, an identifier
/// system that is no absolute URI, or a person named by nothing.
pub(super) fn input(person: &Person) -> Result<MatchInput, InvalidInput> {
    let mut identifiers = person.identifiers.iter();
    let (mut built, date_set) = if person.family.is_some() || !person.given.is_empty() {
        (
            MatchInput::named(person.family.as_ref(), &person.given)?,
            false,
        )
    } else if let Some(date) = &person.birth_date {
        (MatchInput::born(date)?, true)
    } else if let Some((system, value)) = identifiers.next() {
        (MatchInput::new(system, value)?, false)
    } else {
        return Err(InvalidInput::EmptyName);
    };
    for (system, value) in identifiers {
        built = built.identifier(system, value)?;
    }
    if !date_set && let Some(date) = &person.birth_date {
        built = built.birth_date(date)?;
    }
    if let Some(gender) = person.gender {
        built = built.gender(match gender {
            Gender::Male => input::Gender::Male,
            Gender::Female => input::Gender::Female,
            Gender::Other => input::Gender::Other,
            Gender::Unknown => input::Gender::Unknown,
        });
    }
    if let Some(place) = &person.birth_place {
        built = built.birth_place(input::BirthPlace::new(
            place.locality.as_ref(),
            place.region.as_ref(),
            place.country.as_deref(),
        )?);
    }
    for country in &person.nationalities {
        built = built.nationality(country)?;
    }
    Ok(built.only_certain_matches(true))
}

#[cfg(test)]
mod tests {
    use secrecy::SecretString;

    use super::input;
    use crate::role::person::{BirthPlace, Gender, Person};

    #[test]
    fn every_pid_attribute_reaches_the_input() {
        let person = Person {
            family: Some(SecretString::from("Synthetic")),
            given: vec![SecretString::from("Bea")],
            birth_date: Some(SecretString::from("1970-01-01")),
            gender: Some(Gender::Female),
            birth_place: Some(BirthPlace {
                locality: Some(SecretString::from("Synthetic-town")),
                region: None,
                country: Some(String::from("NL")),
            }),
            nationalities: vec![String::from("NL")],
            ..Person::default()
        };
        assert!(input(&person).is_ok());
    }

    #[test]
    fn a_person_named_by_a_date_or_an_identifier_alone_is_asked() {
        let born = Person {
            birth_date: Some(SecretString::from("1970-01-01")),
            ..Person::default()
        };
        assert!(input(&born).is_ok());
        let identified = Person {
            identifiers: vec![(String::from("urn:oid:2.999.1"), SecretString::from("1"))],
            ..Person::default()
        };
        assert!(input(&identified).is_ok());
    }

    #[test]
    fn a_value_the_input_refuses_is_refused() {
        for person in [
            Person::default(),
            Person {
                family: Some(SecretString::from("Synthetic")),
                birth_date: Some(SecretString::from("01-01-1970")),
                ..Person::default()
            },
            Person {
                family: Some(SecretString::from("Synthetic")),
                nationalities: vec![String::from("Dutch")],
                ..Person::default()
            },
        ] {
            assert!(input(&person).is_err(), "{person:?}");
        }
    }
}
