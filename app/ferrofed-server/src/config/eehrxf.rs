// SPDX-FileCopyrightText: Cadasto B.V.
// SPDX-License-Identifier: BUSL-1.1

//! The `[eehrxf]` table: the interoperability component's own settings.
//!
//! `[eehrxf.terminology]` names the FHIR terminology server the component
//! asks for `$translate`, `$lookup` and `$validate-code`
//! (<https://hl7.org/fhir/R4/terminology-service.html>):
//!
//! ```toml
//! [eehrxf.terminology.endpoint]
//! url = "https://terminology.example.org/fhir/"
//! timeout = "2s"
//!
//! [eehrxf.terminology.endpoint.credentials]
//! user = "ferrofed"
//! password_file = "/run/secrets/terminology-password"
//! ```
//!
//! The endpoint is `ferrohealth-smart`'s outbound table: its `tls` gives
//! the mutual TLS the server asks for, its `credentials` HTTP Basic or a
//! client credentials grant, and its `retry` the tries of one call, once by
//! default, since the face that asks fails closed on the first refusal. The
//! server is sent the codes of the documents the face receives, which are
//! health data, so its URL is held to the protected-payload policy of
//! [`transport`]. Its `transcode = "myhealth-eu"` also translates the codes
//! of each summary and report into the systems the MyHealth@EU Core
//! required bindings take ([`Transcode`]); the default, `none`, translates
//! only a summary's codes, into the eHealth Network's preferred systems.
//! With `transcode = "myhealth-eu"`, `designations`, a BCP 47 language tag
//! such as `nl`, also gives each MyHealth@EU coding a summary or a report gains the
//! server's designation in that language where the server holds one
//! (`CodeSystem/$lookup`).
//! The table is optional: with none,
//! the component fails closed where it needs a server, refusing a received
//! coding that carries no display, and names every `required` binding no
//! vendored expansion decides as not evaluated. It serves the `[fhir]`
//! face, so it is refused without one. No specification governs the shape
//! of the table: our own design.

#![cfg_attr(
    feature = "schema",
    expect(
        clippy::disallowed_types,
        reason = "the `schema` feature's schemars derive expands to serde_json::Map"
    )
)]

use ferrohealth_config::units;
use ferrohealth_smart::config::endpoint::{EndpointSection, RetrySection};
use std::sync::Arc;

use eehrxf::terminology::Terminology;
use eehrxf::terminology::translation::MYHEALTH_EU_DISCHARGE;
use eehrxf::terminology::translation::{Binding, MYHEALTH_EU_CORE, MYHEALTH_EU_LABORATORY};
use ferrobridge_term::error::Error as TermError;
use ferrofed_eehrxf::report::Written;
use ferrofed_eehrxf::terminology::BridgeTerminology;
use serde::{Deserialize, Serialize};

use crate::config::Config;
use crate::config::error::Error;
use crate::config::transport::{self, Encryption, ProtectedSite};

/// The key of its endpoint table.
const ENDPOINT: &str = "eehrxf.terminology.endpoint";

/// The `[eehrxf]` table as written.
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(default, deny_unknown_fields)]
pub struct Eehrxf {
    /// The FHIR terminology server, when one is configured.
    pub terminology: Option<TerminologyServer>,
}

/// The `[eehrxf.terminology]` table as written.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(default, deny_unknown_fields)]
pub struct TerminologyServer {
    /// The server's FHIR base and how it is reached: `https`, `http` under
    /// development only.
    pub endpoint: EndpointSection,
    /// The codings each summary and report the face writes gains through
    /// the server beside the recorded ones.
    pub transcode: Transcode,
    /// The language, a BCP 47 tag, of the designations each MyHealth@EU
    /// coding a summary or a report gains is given, when one is set.
    pub designations: Option<String>,
}

/// The codings a summary or a report gains through the terminology
/// server, as `[eehrxf.terminology] transcode` names them.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize, Serialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "kebab-case")]
pub enum Transcode {
    /// Only the eHealth Network's preferred systems for a code recorded in
    /// none of them (eHN PS Art 10).
    #[default]
    None,
    /// Also the code systems the required bindings of each document's own
    /// MyHealth@EU guide take where a source's codes may not meet them, as
    /// the Master Value Sets Catalogue draws them, for a deployment that is
    /// a national contact point's infrastructure (Implementing Regulation
    /// (EU) 2026/2083 Art 3(4)).
    MyhealthEu,
}

impl Transcode {
    /// The required bindings the codes of the patient summary are
    /// translated to meet: MyHealth@EU Core's.
    #[must_use]
    pub const fn summary(self) -> &'static [Binding] {
        match self {
            Self::None => &[],
            Self::MyhealthEu => &MYHEALTH_EU_CORE,
        }
    }

    /// The required bindings the codes of a `written` report are translated
    /// to meet: those of its own MyHealth@EU guide.
    ///
    /// The Laboratory 9.2.0 guide binds `Observation.code` and
    /// `ServiceRequest.code` to `eHDSILabCodeWithExceptions`, and the
    /// Hospital Discharge Report 9.2.0 guide's procedures bind `Procedure.code`
    /// to `eHDSIProcedureWithExceptions` (`MYHEALTH_EU_DISCHARGE`). The Imaging
    /// 9.1.1 and Vaccination 10.0.0-preview guides add no binding beyond
    /// MyHealth@EU Core's on an element the shipped mappings write, as the
    /// bindings of `eehrxf` record.
    #[must_use]
    pub const fn report(self, written: Written) -> &'static [Binding] {
        match (self, written) {
            (Self::None, _) => &[],
            (Self::MyhealthEu, Written::Laboratory) => &MYHEALTH_EU_LABORATORY,
            (Self::MyhealthEu, Written::Discharge) => &MYHEALTH_EU_DISCHARGE,
            (Self::MyhealthEu, Written::Imaging | Written::Vaccination) => &MYHEALTH_EU_CORE,
        }
    }
}

impl Default for TerminologyServer {
    fn default() -> Self {
        Self {
            // NOTE: no specification governs this: our own design; the face that asks
            // fails closed on the first refusal, so one call is tried once by default.
            endpoint: EndpointSection {
                timeout: units::Duration::from_secs(2),
                retry: RetrySection {
                    max_attempts: 1,
                    ..RetrySection::default()
                },
                ..EndpointSection::default()
            },
            transcode: Transcode::None,
            designations: None,
        }
    }
}

/// The terminology server, checked.
#[derive(Debug)]
pub struct TerminologySettings {
    /// How the server is reached, its URL known to parse and held to the
    /// protected-payload policy.
    pub endpoint: EndpointSection,
    /// The codings each summary and report gains through the server.
    pub transcode: Transcode,
    /// The language of the designations each MyHealth@EU coding a summary
    /// or a report gains, a BCP 47 tag, when one is set.
    pub designations: Option<String>,
}

/// Why the terminology server's client cannot be built.
#[derive(Debug, thiserror::Error)]
#[non_exhaustive]
pub enum TerminologyFault {
    /// `[eehrxf.terminology]` is set and `[fhir]` is not, so nothing asks it.
    #[error("[eehrxf.terminology] serves the [fhir] face, and no [fhir] is set")]
    Unused,
    /// The client cannot be built.
    #[error("the client of [eehrxf.terminology] cannot be built")]
    Client(#[source] Box<TermError>),
    /// A `[[fhir.serve]]` member names the code systems it records, which
    /// only `transcode = "myhealth-eu"` translates into.
    #[error(
        "[[fhir.serve]] names a member's code systems, which need [eehrxf.terminology] transcode = \"myhealth-eu\""
    )]
    Untranscoded,
    /// `designations` is set without `transcode = "myhealth-eu"`, whose
    /// codings it designates.
    #[error(
        "[eehrxf.terminology] designations names the language of MyHealth@EU codings, which need transcode = \"myhealth-eu\""
    )]
    Undesignated,
    /// `designations` is no BCP 47 language tag.
    #[error("[eehrxf.terminology] designations is no BCP 47 language tag, such as nl or pt-BR")]
    Language,
}

impl Config {
    /// Resolves `[eehrxf.terminology]`: an endpoint table
    /// `ferrohealth-smart` accepts, whose URL carries no userinfo and is
    /// `https` outside development.
    ///
    /// # Errors
    /// The errors of [`crate::config::endpoint::checked`],
    /// [`Error::Cleartext`] for the URL, [`TerminologyFault::Unused`] with
    /// no `[fhir]`, and [`TerminologyFault::Untranscoded`] for a member's
    /// code systems without `transcode = "myhealth-eu"`.
    pub(crate) fn resolve_terminology(&self) -> Result<Option<TerminologySettings>, Error> {
        let declares = self
            .fhir
            .as_ref()
            .is_some_and(crate::config::fhir::Fhir::declares_systems);
        let Some(table) = &self.eehrxf.terminology else {
            return if declares {
                Err(TerminologyFault::Untranscoded.into())
            } else {
                Ok(None)
            };
        };
        if self.fhir.is_none() {
            return Err(TerminologyFault::Unused.into());
        }
        if declares && table.transcode != Transcode::MyhealthEu {
            return Err(TerminologyFault::Untranscoded.into());
        }
        if let Some(language) = &table.designations {
            if table.transcode != Transcode::MyhealthEu {
                return Err(TerminologyFault::Undesignated.into());
            }
            if !language_tag(language) {
                return Err(TerminologyFault::Language.into());
            }
        }
        let url = crate::config::endpoint::checked(ENDPOINT, &table.endpoint)?;
        let url_key = format!("{ENDPOINT}.url");
        let section = format!("{ENDPOINT}.credentials");
        let payload = if crate::config::endpoint::credentialed(&table.endpoint) {
            format!("{section} and the codes of received documents")
        } else {
            String::from("the codes of received documents")
        };
        transport::protected_payload(
            self.profile,
            url.as_str(),
            ProtectedSite {
                url_key,
                payload,
                requires: Encryption::Https,
            },
        )?;
        Ok(Some(TerminologySettings {
            endpoint: table.endpoint.clone(),
            transcode: table.transcode,
            designations: table.designations.clone(),
        }))
    }
}

/// Whether `tag` is a BCP 47 language tag: a primary language subtag of two
/// or three letters, then subtags of one to eight letters or digits
/// (RFC 5646 §2.1).
fn language_tag(tag: &str) -> bool {
    let mut subtags = tag.split('-');
    let Some(primary) = subtags.next() else {
        return false;
    };
    (2..=3).contains(&primary.len())
        && primary.chars().all(|c| c.is_ascii_alphabetic())
        && subtags.all(|subtag| {
            (1..=8).contains(&subtag.len()) && subtag.chars().all(|c| c.is_ascii_alphanumeric())
        })
}

/// The terminology of [`terminology`]: the component's seam, the client the
/// validator of a received document asks, and the bindings the codes of
/// each summary and report are translated to meet.
pub type Built = (
    Terminology,
    Option<BridgeTerminology>,
    Transcode,
    Option<String>,
);

/// Builds the terminology `settings` describe.
///
/// None without a server, or the HTTP client of the server, as the
/// component's seam and as the client the validator of a received document
/// asks, with the bindings its `transcode` names.
///
/// # Errors
/// The [`TerminologyFault`] that keeps the client from being built.
pub fn terminology(settings: Option<&TerminologySettings>) -> Result<Built, TerminologyFault> {
    let Some(settings) = settings else {
        return Ok((Terminology::none(), None, Transcode::None, None));
    };
    let client = BridgeTerminology::from_endpoint(&settings.endpoint, ENDPOINT)
        .map_err(|error| TerminologyFault::Client(Box::new(error)))?;
    Ok((
        Terminology::server(Arc::new(client.clone())),
        Some(client),
        settings.transcode,
        settings.designations.clone(),
    ))
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use eehrxf::terminology::translation::MYHEALTH_EU_DISCHARGE;
    use eehrxf::terminology::translation::{MYHEALTH_EU_CORE, MYHEALTH_EU_LABORATORY};
    use ferrofed_eehrxf::report::Written;

    use super::{TerminologyFault, Transcode, language_tag};
    use crate::config::Config;
    use crate::config::error::Error;

    /// The `[eehrxf.terminology]` of `keys`, resolved.
    fn resolved(keys: &str) -> Result<Option<super::TerminologySettings>, Error> {
        let text = format!(
            "[fhir]\n\n[eehrxf.terminology]\n{keys}\n[eehrxf.terminology.endpoint]\nurl = \"https://terminology.example.org/fhir\"\n"
        );
        Config::from_sources(Some(&text), &BTreeMap::new())
            .expect("the configuration reads")
            .resolve_terminology()
    }

    /// RFC 5646 §2.1: a primary language subtag of two or three letters,
    /// then subtags of one to eight letters or digits.
    /// Each report is translated to meet the bindings of its own MyHealth@EU
    /// guide, and nothing is translated without `transcode = "myhealth-eu"`.
    #[test]
    fn each_report_is_transcoded_to_its_own_guides_bindings() {
        assert_eq!(
            Transcode::MyhealthEu.report(Written::Laboratory),
            &MYHEALTH_EU_LABORATORY
        );
        assert_eq!(
            Transcode::MyhealthEu.report(Written::Discharge),
            &MYHEALTH_EU_DISCHARGE
        );
        for written in [Written::Imaging, Written::Vaccination] {
            assert_eq!(Transcode::MyhealthEu.report(written), &MYHEALTH_EU_CORE);
        }
        for written in Written::ALL {
            assert_eq!(Transcode::None.report(written), &[]);
        }
        assert_eq!(Transcode::MyhealthEu.summary(), &MYHEALTH_EU_CORE);
        assert_eq!(Transcode::None.summary(), &[]);
    }

    #[test]
    fn a_language_tag_is_read_by_its_subtags() {
        for tag in ["nl", "pt-BR", "zh-Hant-TW", "gsw"] {
            assert!(language_tag(tag), "{tag}");
        }
        for tag in ["", "n", "dutch", "nl_NL", "nl-", "nl-123456789"] {
            assert!(!language_tag(tag), "{tag}");
        }
    }

    #[test]
    fn designations_need_the_myhealth_eu_transcoding_and_a_language_tag() {
        assert!(matches!(
            resolved("designations = \"nl\"\n"),
            Err(Error::Terminology(TerminologyFault::Undesignated))
        ));
        assert!(matches!(
            resolved("transcode = \"myhealth-eu\"\ndesignations = \"Dutch\"\n"),
            Err(Error::Terminology(TerminologyFault::Language))
        ));
        let settings = resolved("transcode = \"myhealth-eu\"\ndesignations = \"nl\"\n")
            .expect("the table resolves")
            .expect("the table is set");
        assert_eq!(Some("nl"), settings.designations.as_deref());
    }
}
