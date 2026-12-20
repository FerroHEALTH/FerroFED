// SPDX-FileCopyrightText: Cadasto B.V.
// SPDX-License-Identifier: BUSL-1.1

//! The Settings page's props: every deployment-wide setting of the running
//! configuration by its section, with the value the gateway runs, where it
//! comes from and whether a save of settings may change it.
//!
//! The settings are read from the running configuration on the admin
//! listener, and the revision a save is based on from its resources report.
//! A secret is never a value here: the page learns whether it is set and
//! the file it is read from. No specification governs these views: our own
//! design.

use ferrofed_operator_api::console::Resources;
use ferrofed_operator_api::resource::BindingSection;
use ferrofed_operator_api::revision::RevisionId;
use ferrofed_operator_api::running::{RunningConfig, Section, Setting, Source};
use serde::Serialize;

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

/// What a setting holds, which decides how the page draws it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum SettingKind {
    /// On or off.
    Flag,
    /// One value an operator types or chooses: a number, a duration or a
    /// word.
    Text,
    /// A list or a table, which an import of the whole configuration
    /// changes.
    Whole,
    /// A secret, never drawn.
    Secret,
}

/// Whether a secret is set, and the file it is read from.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct SecretState {
    /// Whether it is set, inline or by a file.
    pub set: bool,
    /// The file it is read from, when it is read from one.
    pub reference: Option<String>,
}

/// One setting as the page draws it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SettingView {
    /// The dotted key, such as `federation.per_node_timeout`.
    pub key: String,
    /// What it holds.
    pub kind: SettingKind,
    /// The value the gateway runs with as the configuration writes it, a
    /// string as the string it is; `None` for a secret and for a setting
    /// nothing sets.
    pub value: Option<String>,
    /// The value it takes when nothing sets it.
    pub default: Option<String>,
    /// The value the next start takes, when it differs from the running one.
    pub next: Option<String>,
    /// Where the value comes from.
    pub source: SettingSource,
    /// Whether a change waits for the next start.
    pub restart: bool,
    /// Whether a save of settings may change it.
    pub editable: bool,
    /// For a secret, whether it is set and where it is read from.
    pub secret: Option<SecretState>,
}

/// The text of `value` as an operator types it: a string as the string it
/// is, every other value as TOML writes it.
fn text(value: &toml::Value) -> String {
    match value {
        toml::Value::String(text) => text.clone(),
        other => other.to_string(),
    }
}

impl From<Setting> for SettingView {
    fn from(setting: Setting) -> Self {
        let shown = setting.value.as_ref().or(setting.default.as_ref());
        let kind = match (&setting.secret, shown) {
            (Some(_), _) => SettingKind::Secret,
            (None, Some(toml::Value::Boolean(_))) => SettingKind::Flag,
            (None, Some(toml::Value::Array(_) | toml::Value::Table(_))) => SettingKind::Whole,
            (None, _) => SettingKind::Text,
        };
        Self {
            key: setting.key,
            kind,
            value: setting.value.as_ref().map(text),
            default: setting.default.as_ref().map(text),
            next: setting.next.as_ref().map(text),
            source: SettingSource::from(setting.source),
            restart: setting.restart,
            editable: setting.editable && kind != SettingKind::Secret,
            secret: setting.secret.map(|secret| SecretState {
                set: secret.set,
                reference: secret.reference,
            }),
        }
    }
}

/// The settings of one section, in document order.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct SectionView {
    /// The section.
    pub section: Section,
    /// Whether a change of it takes a second operator's approval, as
    /// `config.approval` names it.
    pub approval: bool,
    /// Its settings.
    pub settings: Vec<SettingView>,
}

/// The Settings page: every section that lists a setting, in the order the
/// gateway shows them.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GatewaySettings {
    /// Whether the configuration is managed in the console, so a save of
    /// settings is open.
    pub managed: bool,
    /// The revision this replica runs.
    pub running: Option<u64>,
    /// The newest revision, which a save is based on.
    pub base: Option<u64>,
    /// The sections.
    pub sections: Vec<SectionView>,
}

/// The binding section whose approval rule covers the settings of `section`.
const fn binding(section: Section) -> Option<BindingSection> {
    match section {
        Section::Consent => Some(BindingSection::Consent),
        _ => None,
    }
}

impl From<(RunningConfig, Resources)> for GatewaySettings {
    fn from((running, resources): (RunningConfig, Resources)) -> Self {
        let managed = running.ui == "managed";
        let revision = running.revision.map(RevisionId::get);
        let mut sections: Vec<SectionView> = Section::ALL
            .into_iter()
            .map(|section| SectionView {
                section,
                approval: binding(section)
                    .is_some_and(|binding| resources.approval.contains(&binding)),
                settings: Vec::new(),
            })
            .collect();
        for setting in running.settings {
            if let Some(held) = sections
                .iter_mut()
                .find(|view| view.section == setting.section)
            {
                held.settings.push(SettingView::from(setting));
            }
        }
        sections.retain(|view| !view.settings.is_empty());
        Self {
            managed,
            running: revision,
            base: resources.head.map(RevisionId::get),
            sections,
        }
    }
}

#[cfg(test)]
mod tests {
    use ferrofed_operator_api::console::Resources;
    use ferrofed_operator_api::resource::BindingSection;
    use ferrofed_operator_api::revision::RevisionId;
    use ferrofed_operator_api::running::{RunningConfig, SecretSetting, Section, Setting, Source};

    use super::{GatewaySettings, SettingKind, SettingSource};

    fn setting(key: &str, section: Section, value: Option<toml::Value>) -> Setting {
        Setting {
            key: key.to_owned(),
            section,
            value,
            source: Source::Revision,
            default: None,
            restart: false,
            next: None,
            secret: None,
            editable: true,
        }
    }

    fn running() -> RunningConfig {
        RunningConfig {
            ui: "managed".to_owned(),
            revision: RevisionId::new(3),
            settings: vec![
                setting(
                    "federation.per_node_timeout",
                    Section::Federation,
                    Some(toml::Value::String("10s".to_owned())),
                ),
                Setting {
                    next: Some(toml::Value::Integer(500)),
                    restart: true,
                    ..setting(
                        "federation.max_offset_window",
                        Section::FanOut,
                        Some(toml::Value::Integer(1000)),
                    )
                },
                Setting {
                    default: Some(toml::Value::Boolean(true)),
                    source: Source::Default,
                    ..setting("federation.consent.disclose", Section::Consent, None)
                },
                setting(
                    "access_log.templates",
                    Section::AccessLog,
                    Some(toml::Value::Table(toml::Table::new())),
                ),
                Setting {
                    secret: Some(SecretSetting {
                        set: true,
                        reference: Some("/run/secrets/fhir-id-key".to_owned()),
                    }),
                    editable: false,
                    source: Source::File,
                    ..setting("fhir.id_key", Section::Fhir, None)
                },
            ],
        }
    }

    #[test]
    fn the_settings_are_grouped_by_section_in_the_gateway_order() {
        let resources = Resources {
            head: RevisionId::new(4),
            approval: vec![BindingSection::Consent],
            ..Resources::default()
        };
        let page = GatewaySettings::from((running(), resources));
        assert!(page.managed, "the configuration is managed");
        assert_eq!((Some(3), Some(4)), (page.running, page.base));
        let order: Vec<Section> = page.sections.iter().map(|view| view.section).collect();
        assert_eq!(
            vec![
                Section::Federation,
                Section::FanOut,
                Section::Consent,
                Section::AccessLog,
                Section::Fhir
            ],
            order,
            "a section with no setting is left out"
        );
        let approval: Vec<bool> = page.sections.iter().map(|view| view.approval).collect();
        assert_eq!(vec![false, false, true, false, false], approval);
    }

    #[test]
    fn each_setting_is_drawn_by_what_it_holds() {
        let page = GatewaySettings::from((running(), Resources::default()));
        let settings: Vec<_> = page
            .sections
            .iter()
            .flat_map(|view| view.settings.iter())
            .collect();
        let [timeout, window, disclose, templates, key] = settings.as_slice() else {
            panic!("five settings, not {}", settings.len());
        };
        assert_eq!(
            (SettingKind::Text, Some("10s")),
            (timeout.kind, timeout.value.as_deref())
        );
        assert_eq!(SettingSource::Runtime, timeout.source);
        assert_eq!(
            (Some("1000"), Some("500")),
            (window.value.as_deref(), window.next.as_deref())
        );
        assert_eq!(
            (SettingKind::Flag, None, Some("true")),
            (
                disclose.kind,
                disclose.value.as_deref(),
                disclose.default.as_deref()
            )
        );
        assert_eq!(SettingKind::Whole, templates.kind);
        assert_eq!(SettingKind::Secret, key.kind);
        assert!(!key.editable, "a secret is never edited here");
        assert_eq!(None, key.value, "a secret has no value");
        assert_eq!(
            Some("/run/secrets/fhir-id-key"),
            key.secret
                .as_ref()
                .and_then(|secret| secret.reference.as_deref())
        );
    }
}
