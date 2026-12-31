// SPDX-FileCopyrightText: Cadasto B.V.
// SPDX-License-Identifier: BUSL-1.1

//! A member's own patient summary, read for what the face needs of it.
//!
//! That is: that it is a FHIR document `Bundle`, the system and value of
//! its `Bundle.identifier` (FHIR R4 `bdl-9`), its `Bundle.timestamp`
//! (`bdl-10`), which its list entry names as its creation, and the first
//! profile its `Bundle.meta.profile` claims, which its list entry names as
//! its format, and who its one `Patient` says it is of ([`Stated`]).
//!
//! The engine forwards the member's bytes unchanged and reads none of them;
//! this reader walks them as the `fhir-types` value tree by the element
//! names, so an element FHIR R4 does not define, or one the face does not
//! read, never refuses the document. An element it reads that holds the
//! wrong kind of JSON value refuses it, naming the element. A `null` reads
//! as absent (FHIR R4 `json.html`). No specification governs the reader:
//! our own design.

use fhir_types::codec::Value;

use crate::stated::Stated;

/// Why a member's success is no document; no variant's text names a value
/// the answer carries.
#[derive(Debug, thiserror::Error)]
#[non_exhaustive]
pub enum Unusable {
    /// The answer is no JSON.
    #[error("the answer is no FHIR resource in JSON")]
    Unreadable(#[source] serde_json::Error),
    /// An element the face reads holds another kind of JSON value than
    /// FHIR R4 gives it.
    #[error("the answer's {element} is of the wrong JSON kind")]
    Kind {
        /// The element, such as `Bundle.identifier`.
        element: &'static str,
    },
    /// The answer is a resource other than a `Bundle`.
    #[error("the answer is no Bundle")]
    NotBundle,
    /// The `Bundle` is of a type other than `document`.
    #[error("the Bundle is no document")]
    NotDocument,
    /// The document carries no identifier with a system and a value
    /// (FHIR R4 `bdl-9`).
    #[error("the document carries no identifier with a system and a value (bdl-9)")]
    NoIdentifier,
    /// The document carries no timestamp in the FHIR `instant` form (FHIR
    /// R4 `bdl-10`).
    #[error("the document carries no timestamp that is an instant (bdl-10)")]
    NoTimestamp,
}

/// What the face reads of a member's document.
#[derive(Clone, PartialEq, Eq)]
pub struct Heading {
    /// The system of its `Bundle.identifier`.
    pub system: String,
    /// The value of its `Bundle.identifier`.
    pub value: String,
    /// Its `Bundle.timestamp`, a FHIR `instant`.
    pub timestamp: String,
    /// The first canonical URL of its `Bundle.meta.profile`, `None` when it
    /// claims no profile.
    pub profile: Option<String>,
    /// Who its one `Patient` says it is of.
    pub stated: Stated,
}

impl std::fmt::Debug for Heading {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Heading")
            .field("system", &self.system)
            .finish_non_exhaustive()
    }
}

/// The [`Heading`] of `body`, a member's answer, once it reads as a FHIR
/// document `Bundle`.
///
/// # Errors
///
/// The [`Unusable`] that says why `body` is no FHIR document `Bundle` whose
/// identifier has a system and a value and whose timestamp is an instant,
/// which FHIR R4 `bdl-9` and `bdl-10` require of every document.
pub fn heading(body: &[u8]) -> Result<Heading, Unusable> {
    let resource: Value = serde_json::from_slice(body).map_err(Unusable::Unreadable)?;
    if resource.as_object().is_none() {
        return Err(Unusable::Kind { element: "Bundle" });
    }
    if text(&resource, "resourceType", "Bundle.resourceType")? != Some("Bundle") {
        return Err(Unusable::NotBundle);
    }
    if text(&resource, "type", "Bundle.type")? != Some("document") {
        return Err(Unusable::NotDocument);
    }
    let identifier = match resource.get("identifier") {
        None | Some(Value::Null) => return Err(Unusable::NoIdentifier),
        Some(identifier) if identifier.as_object().is_some() => identifier,
        Some(_) => {
            return Err(Unusable::Kind {
                element: "Bundle.identifier",
            });
        }
    };
    let system = text(identifier, "system", "Bundle.identifier.system")?;
    let value = text(identifier, "value", "Bundle.identifier.value")?;
    let (system, value) = match (system, value) {
        (Some(system), Some(value)) if !system.is_empty() && !value.is_empty() => {
            (system.to_owned(), value.to_owned())
        }
        _ => return Err(Unusable::NoIdentifier),
    };
    let timestamp = text(&resource, "timestamp", "Bundle.timestamp")?
        .filter(|stamped| stamped.parse::<jiff::Timestamp>().is_ok())
        .ok_or(Unusable::NoTimestamp)?;
    Ok(Heading {
        system,
        value,
        timestamp: timestamp.to_owned(),
        profile: profile(&resource)?,
        stated: Stated::by_document(&resource),
    })
}

/// The first canonical URL of the `Bundle.meta.profile` of `resource`.
fn profile(resource: &Value) -> Result<Option<String>, Unusable> {
    let profiles = match resource.get("meta") {
        None | Some(Value::Null) => return Ok(None),
        Some(meta) if meta.as_object().is_some() => meta.get("profile"),
        Some(_) => {
            return Err(Unusable::Kind {
                element: "Bundle.meta",
            });
        }
    };
    let profiles = match profiles {
        None | Some(Value::Null) => return Ok(None),
        Some(profiles) => profiles.as_array().ok_or(Unusable::Kind {
            element: "Bundle.meta.profile",
        })?,
    };
    profiles
        .first()
        .map(|first| {
            first.as_str().map(str::to_owned).ok_or(Unusable::Kind {
                element: "Bundle.meta.profile",
            })
        })
        .transpose()
}

/// The string member `name` of `held`, `None` when it is absent or `null`.
fn text<'a>(
    held: &'a Value,
    name: &str,
    element: &'static str,
) -> Result<Option<&'a str>, Unusable> {
    match held.get(name) {
        None | Some(Value::Null) => Ok(None),
        Some(member) => member.as_str().map(Some).ok_or(Unusable::Kind { element }),
    }
}

#[cfg(test)]
mod tests {
    use super::{Heading, Stated, Unusable, heading};

    const IDENTIFIED: &str =
        "\"identifier\":{\"system\":\"urn:oid:2.999.4.3\",\"value\":\"synthetic-doc-x\"}";

    #[test]
    fn a_document_bundle_gives_its_heading_and_any_other_element_is_left_unread() {
        let body = format!(
            "{{\"resourceType\":\"Bundle\",\"type\":\"document\",{IDENTIFIED},\"timestamp\":\"2026-11-20T09:30:00+01:00\",\"entry\":[],\"unknownToR4\":{{\"a\":1}}}}"
        );
        let read = heading(body.as_bytes()).expect("a document");
        assert_eq!(
            Heading {
                system: "urn:oid:2.999.4.3".to_owned(),
                value: "synthetic-doc-x".to_owned(),
                timestamp: "2026-11-20T09:30:00+01:00".to_owned(),
                profile: None,
                stated: Stated::default(),
            },
            read
        );
    }

    #[test]
    fn the_first_profile_the_bundle_claims_is_its_format() {
        let body = format!(
            "{{\"resourceType\":\"Bundle\",\"meta\":{{\"profile\":[\"http://example.org/a\",\"http://example.org/b\"]}},\"type\":\"document\",{IDENTIFIED},\"timestamp\":\"2026-11-20T09:30:00+01:00\"}}"
        );
        let read = heading(body.as_bytes()).expect("a document");
        assert_eq!(read.profile.as_deref(), Some("http://example.org/a"));
        for (meta, named) in [
            ("[]", "Bundle.meta"),
            (
                "{\"profile\":\"http://example.org/a\"}",
                "Bundle.meta.profile",
            ),
            ("{\"profile\":[1]}", "Bundle.meta.profile"),
        ] {
            let body = format!(
                "{{\"resourceType\":\"Bundle\",\"meta\":{meta},\"type\":\"document\",{IDENTIFIED},\"timestamp\":\"2026-11-20T09:30:00+01:00\"}}"
            );
            assert!(
                matches!(heading(body.as_bytes()), Err(Unusable::Kind { element }) if element == named),
                "{body}"
            );
        }
    }

    #[test]
    fn a_document_with_no_timestamp_that_is_an_instant_is_unusable() {
        for stamp in ["", ",\"timestamp\":null", ",\"timestamp\":\"2026-11-20\""] {
            let body = format!(
                "{{\"resourceType\":\"Bundle\",\"type\":\"document\",{IDENTIFIED}{stamp}}}"
            );
            assert!(
                matches!(heading(body.as_bytes()), Err(Unusable::NoTimestamp)),
                "{body}"
            );
        }
        let wrong = format!(
            "{{\"resourceType\":\"Bundle\",\"type\":\"document\",{IDENTIFIED},\"timestamp\":1}}"
        );
        assert!(matches!(
            heading(wrong.as_bytes()),
            Err(Unusable::Kind {
                element: "Bundle.timestamp"
            })
        ));
    }

    #[test]
    fn a_document_with_no_identifier_is_unusable() {
        for body in [
            "{\"resourceType\":\"Bundle\",\"type\":\"document\",\"entry\":[]}",
            "{\"resourceType\":\"Bundle\",\"type\":\"document\",\"identifier\":null}",
        ] {
            assert!(
                matches!(heading(body.as_bytes()), Err(Unusable::NoIdentifier)),
                "{body}"
            );
        }
    }

    #[test]
    fn a_document_whose_identifier_lacks_a_system_or_a_value_is_unusable() {
        for body in [
            "{\"resourceType\":\"Bundle\",\"type\":\"document\",\"identifier\":{\"value\":\"synthetic-doc-x\"}}",
            "{\"resourceType\":\"Bundle\",\"type\":\"document\",\"identifier\":{\"system\":\"urn:oid:2.999.4.3\"}}",
            "{\"resourceType\":\"Bundle\",\"type\":\"document\",\"identifier\":{\"system\":\"\",\"value\":\"synthetic-doc-x\"}}",
        ] {
            assert!(
                matches!(heading(body.as_bytes()), Err(Unusable::NoIdentifier)),
                "{body}"
            );
        }
    }

    #[test]
    fn an_answer_that_is_no_json_is_unreadable() {
        assert!(matches!(
            heading(b"synthetic text that is no FHIR resource"),
            Err(Unusable::Unreadable(_))
        ));
    }

    #[test]
    fn an_element_of_the_wrong_json_kind_is_refused_naming_it() {
        for (body, named) in [
            ("[]", "Bundle"),
            (
                "{\"resourceType\":\"Bundle\",\"type\":\"document\",\"identifier\":[]}",
                "Bundle.identifier",
            ),
            (
                "{\"resourceType\":7,\"type\":\"document\"}",
                "Bundle.resourceType",
            ),
            ("{\"resourceType\":\"Bundle\",\"type\":true}", "Bundle.type"),
            (
                "{\"resourceType\":\"Bundle\",\"type\":\"document\",\"identifier\":{\"system\":1,\"value\":\"v\"}}",
                "Bundle.identifier.system",
            ),
        ] {
            assert!(
                matches!(heading(body.as_bytes()), Err(Unusable::Kind { element }) if element == named),
                "{body}"
            );
        }
    }

    #[test]
    fn a_resource_other_than_a_document_bundle_is_unusable() {
        let patient = format!("{{\"resourceType\":\"Patient\",{IDENTIFIED}}}");
        assert!(matches!(
            heading(patient.as_bytes()),
            Err(Unusable::NotBundle)
        ));
        let collection =
            format!("{{\"resourceType\":\"Bundle\",\"type\":\"collection\",{IDENTIFIED}}}");
        assert!(matches!(
            heading(collection.as_bytes()),
            Err(Unusable::NotDocument)
        ));
    }

    #[test]
    fn no_refusal_names_a_value_the_answer_carries() {
        let body = "{\"resourceType\":\"Bundle\",\"type\":\"document\",\"identifier\":{\"system\":\"Qz7sys\",\"value\":7}}";
        let refused = heading(body.as_bytes()).expect_err("a value of the wrong kind");
        let shown = format!("{refused} {refused:?}");
        assert!(!shown.contains("Qz7sys"), "{shown}");
    }
}
