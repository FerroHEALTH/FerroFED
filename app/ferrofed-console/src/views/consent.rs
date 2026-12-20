// SPDX-FileCopyrightText: Cadasto B.V.
// SPDX-License-Identifier: BUSL-1.1

//! The Consent page's props: the consent pre-filter's decisions of the last
//! day, and the settings that decide what callers learn.
//!
//! A decision is read from `GET {base}/operator/consent`, whose records keep
//! no patient identifier (§5.4.1, N33), and names the query, the caller and
//! the members by node id. The settings are read from the running
//! configuration on the admin listener (`federation.consent.disclose`,
//! `federation.consent.emergency` and `access_log.emergency_purpose`), each
//! with where its value comes from. No specification governs these views:
//! our own design.

use std::collections::BTreeMap;

use ferrofed_operator_api::consent::{ConsentDecisions, ConsentOutcome, ConsentRecord};
use ferrofed_operator_api::console::Resources;
use ferrofed_operator_api::resource::BindingSection;
use ferrofed_operator_api::revision::RevisionId;
use ferrofed_operator_api::running::{RunningConfig, Setting, Source};
use serde::Serialize;

/// The key of the setting that says whether an answer names an excluded
/// member.
const DISCLOSE: &str = "federation.consent.disclose";

/// The key of the setting that says what an emergency request does.
const EMERGENCY: &str = "federation.consent.emergency";

/// The key of the setting that names the emergency purposes of use.
const PURPOSES: &str = "access_log.emergency_purpose";

/// One decision as the page lists it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Decision {
    /// The gateway's id of the query, which its query record shares.
    pub query: String,
    /// When the pre-filter decided, RFC 3339.
    pub at: String,
    /// The client that asked.
    pub client: Option<String>,
    /// The purposes of use the client declared.
    pub purposes: Vec<String>,
    /// What the denials did to the request.
    pub outcome: ConsentOutcome,
    /// The members denied, or set aside for an emergency, by node id.
    pub nodes: Vec<String>,
    /// How many candidates the pre-filter was asked about.
    pub candidates: u64,
}

impl From<ConsentRecord> for Decision {
    fn from(record: ConsentRecord) -> Self {
        Self {
            query: record.query_id,
            at: record.at,
            client: record.client,
            purposes: record.purposes,
            outcome: record.outcome,
            nodes: record.nodes,
            candidates: record.candidates,
        }
    }
}

/// One page of the decisions with the figures of the last day.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Decisions {
    /// The page's rows, newest first.
    pub rows: Vec<Decision>,
    /// How many records the filter admits.
    pub total: u64,
    /// How many times the pre-filter was asked.
    pub asked: u64,
    /// How many decisions came to each outcome, every outcome named.
    pub outcomes: BTreeMap<ConsentOutcome, u64>,
    /// How many members were denied and never asked.
    pub nodes_excluded: u64,
    /// The replica that answered.
    pub replica: Option<String>,
}

impl From<ConsentDecisions> for Decisions {
    fn from(decisions: ConsentDecisions) -> Self {
        let outcomes = ConsentOutcome::ALL
            .into_iter()
            .map(|outcome| {
                let count = decisions
                    .summary
                    .outcomes
                    .get(&outcome)
                    .copied()
                    .unwrap_or(0);
                (outcome, count)
            })
            .collect();
        Self {
            rows: decisions
                .page
                .items
                .into_iter()
                .map(Decision::from)
                .collect(),
            total: decisions.page.total,
            asked: decisions.summary.decisions,
            outcomes,
            nodes_excluded: decisions.summary.nodes_excluded,
            replica: decisions.page.replica,
        }
    }
}

/// Where a setting's value comes from, in the words of the library's
/// source badge.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum SettingSource {
    /// The configuration file.
    File,
    /// A `FERROFED__` environment override.
    Environment,
    /// A `--set` argument.
    Set,
    /// A revision an operator saved in the console.
    Runtime,
    /// The gateway's default.
    Default,
}

impl From<Source> for SettingSource {
    fn from(source: Source) -> Self {
        match source {
            Source::File => Self::File,
            Source::Environment => Self::Environment,
            Source::Set => Self::Set,
            Source::Revision => Self::Runtime,
            // NOTE: no specification governs this: our own design; the default, and a source
            // the console does not know yet, are drawn as the default.
            _ => Self::Default,
        }
    }
}

/// A setting's value and where it comes from.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Valued<T> {
    /// The value the gateway runs with.
    pub value: T,
    /// Where it comes from.
    pub source: SettingSource,
}

/// The settings that decide what callers learn of consent.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CallersLearn {
    /// The revision the replica runs, under `config.ui = "managed"`.
    pub revision: Option<u64>,
    /// Whether an answer names an excluded member.
    pub disclose: Option<Valued<bool>>,
    /// What an emergency request does: `apply` or `pass-to-node`.
    pub emergency: Option<Valued<String>>,
    /// The codes of the purposes of use that assert an emergency.
    pub purposes: Option<Valued<Vec<String>>>,
    /// Whether a change of the consent section takes a second operator's
    /// approval, as `config.approval` names it.
    pub approval: bool,
}

/// `setting`'s value read by `read`, with its source; `None` when the
/// value is absent or not of the form `read` takes.
fn valued<T>(setting: &Setting, read: impl FnOnce(&toml::Value) -> Option<T>) -> Option<Valued<T>> {
    // NOTE: no specification governs this: our own design; a value of another form than
    // the catalog's is drawn as unknown, so the page never shows a guess.
    let value = read(setting.value.as_ref()?)?;
    Some(Valued {
        value,
        source: SettingSource::from(setting.source),
    })
}

/// The code of each purpose of use `value` lists.
fn codes(value: &toml::Value) -> Option<Vec<String>> {
    value
        .as_array()?
        .iter()
        .map(|purpose| purpose.get("code")?.as_str().map(str::to_owned))
        .collect()
}

impl From<(RunningConfig, Resources)> for CallersLearn {
    fn from((running, resources): (RunningConfig, Resources)) -> Self {
        Self {
            approval: resources.approval.contains(&BindingSection::Consent),
            revision: running.revision.map(RevisionId::get),
            disclose: running
                .setting(DISCLOSE)
                .and_then(|setting| valued(setting, toml::Value::as_bool)),
            emergency: running
                .setting(EMERGENCY)
                .and_then(|setting| valued(setting, |value| value.as_str().map(str::to_owned))),
            purposes: running
                .setting(PURPOSES)
                .and_then(|setting| valued(setting, codes)),
        }
    }
}

#[cfg(test)]
mod tests {
    use ferrofed_operator_api::console::Resources;
    use ferrofed_operator_api::resource::BindingSection;
    use ferrofed_operator_api::revision::RevisionId;
    use ferrofed_operator_api::running::{RunningConfig, Section, Setting, Source};

    use super::{CallersLearn, SettingSource, Valued};

    fn setting(key: &str, value: toml::Value, source: Source) -> Setting {
        Setting {
            key: key.to_owned(),
            section: Section::Consent,
            value: Some(value),
            source,
            default: None,
            restart: false,
            next: None,
            secret: None,
            editable: true,
        }
    }

    #[test]
    fn the_settings_are_read_with_their_sources() {
        let purposes: toml::Value = toml::from_str::<toml::Table>(
            "p = [{ system = \"http://terminology.hl7.org/CodeSystem/v3-ActReason\", code = \"BTG\" }]",
        )
        .expect("a table")
        .remove("p")
        .expect("the purposes");
        let running = RunningConfig {
            ui: "managed".to_owned(),
            revision: RevisionId::new(42),
            settings: vec![
                setting(
                    "federation.consent.disclose",
                    toml::Value::Boolean(false),
                    Source::Revision,
                ),
                setting(
                    "federation.consent.emergency",
                    toml::Value::String("pass-to-node".to_owned()),
                    Source::File,
                ),
                setting("access_log.emergency_purpose", purposes, Source::Default),
            ],
        };
        let resources = Resources {
            approval: vec![BindingSection::Consent],
            ..Resources::default()
        };
        let learn = CallersLearn::from((running, resources));
        assert!(learn.approval, "the consent section takes approval");
        assert_eq!(Some(42), learn.revision);
        assert_eq!(
            Some(Valued {
                value: false,
                source: SettingSource::Runtime
            }),
            learn.disclose
        );
        assert_eq!(
            Some("pass-to-node"),
            learn
                .emergency
                .as_ref()
                .map(|emergency| emergency.value.as_str())
        );
        assert_eq!(
            Some(vec!["BTG".to_owned()]),
            learn.purposes.map(|purposes| purposes.value)
        );
    }

    #[test]
    fn a_value_of_another_form_is_unknown() {
        let running = RunningConfig {
            ui: "off".to_owned(),
            revision: None,
            settings: vec![setting(
                "federation.consent.disclose",
                toml::Value::String("maybe".to_owned()),
                Source::File,
            )],
        };
        let learn = CallersLearn::from((running, Resources::default()));
        assert!(!learn.approval, "no section takes approval");
        assert_eq!(None, learn.disclose);
        assert_eq!(None, learn.emergency);
    }
}
