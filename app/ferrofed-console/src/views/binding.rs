// SPDX-FileCopyrightText: Cadasto B.V.
// SPDX-License-Identifier: BUSL-1.1

//! A binding section the console holds, as its edit form starts from it, and
//! the settings the form makes of it.
//!
//! The section's TOML is drawn as one row per setting, named by its dotted
//! key: text as it is, every other value as TOML writes it. A row left as it
//! was drawn keeps its value and its type, a row that is gone takes its key
//! with it, and an array whose tables hold a secret cannot change here,
//! since its secrets are named by their place in it. No specification
//! governs the console's forms: our own design.

use std::collections::BTreeMap;

use ferrofed_operator_api::console::{ConsoleState, Owner};
use ferrofed_operator_api::resource::{BindingSection, SECRETS, SecretSlot, SectionResource};
use serde::Serialize;
use toml_edit::{InlineTable, Key, Value};

use crate::http::handlers::secrets::text;
use crate::views::credentials::table_of;

/// One setting of the form.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Setting {
    /// Its key inside the section, dotted.
    pub key: String,
    /// Its value: text as it is, every other value as TOML writes it.
    pub value: String,
    /// Whether it cannot change here, for the secrets it holds.
    pub fixed: bool,
}

/// A binding section as its page draws it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Binding {
    /// The section, as its route names it.
    pub section: BindingSection,
    /// Its configuration path, such as `federation.consent`.
    pub path: String,
    /// Who provides it, none when nobody does.
    pub owner: Option<Owner>,
    /// Where one the console holds stands against the running revision.
    pub state: Option<ConsoleState>,
    /// Its settings, for one the console holds.
    pub settings: Vec<Setting>,
    /// The keys of its secrets that are set.
    pub secrets: Vec<String>,
    /// The revision the form is drawn from, which its save is based on.
    pub base: Option<u64>,
    /// Whether a change takes a second operator's approval.
    pub approval: bool,
}

/// One setting as the form posts it.
#[laravel::input]
#[derive(Debug, Clone, Default)]
pub struct SettingForm {
    /// Its dotted key.
    pub key: Option<String>,
    /// Its value, none for an empty one.
    pub value: Option<String>,
}

/// The rows the form got wrong, each `settings.<position>.<field>` with the
/// message key the page draws.
pub type Problems = BTreeMap<String, &'static str>;

/// `value` as a row shows it.
fn shown(value: &Value) -> String {
    match value.as_str() {
        Some(text) => text.to_owned(),
        None => value.to_string().trim().to_owned(),
    }
}

/// `path` as one dotted key, each part quoted where TOML needs it.
fn dotted(path: &[&str]) -> String {
    path.iter()
        .map(|part| Key::new(*part).to_string())
        .collect::<Vec<_>>()
        .join(".")
}

/// Whether a secret lies in the table at `path`.
fn holds_secret(path: &[&str], secrets: &[SecretSlot]) -> bool {
    let prefix = format!("{}.", path.join("."));
    secrets.iter().any(|slot| slot.key.starts_with(&prefix))
}

/// Adds the settings of `table`, found at `path`, to `rows`.
fn rows_in<'a>(
    table: &'a InlineTable,
    path: &mut Vec<&'a str>,
    secrets: &[SecretSlot],
    rows: &mut Vec<Setting>,
) {
    for (key, value) in table {
        path.push(key);
        match value {
            Value::InlineTable(inner) if !inner.is_empty() => rows_in(inner, path, secrets, rows),
            // The table of a secret alone has no setting to draw; it stays with its secret.
            Value::InlineTable(_) if holds_secret(path, secrets) => {}
            _ => {
                let indexed = format!("{}[", path.join("."));
                rows.push(Setting {
                    key: dotted(path),
                    value: shown(value),
                    fixed: secrets.iter().any(|slot| slot.key.starts_with(&indexed)),
                });
            }
        }
        path.pop();
    }
}

/// The settings of `held`, `None` for text that is no TOML table.
fn settings_of(held: &SectionResource) -> Option<(InlineTable, Vec<Setting>)> {
    let table = match held.settings.as_deref() {
        Some(text) => table_of(text)?,
        None => InlineTable::new(),
    };
    let mut rows = Vec::new();
    rows_in(&table, &mut Vec::new(), &held.secrets, &mut rows);
    Some((table, rows))
}

impl Binding {
    /// The page of `section`, which `held` provides when anyone does; `None`
    /// when its settings are no TOML table.
    #[must_use]
    pub fn of(
        section: BindingSection,
        held: Option<&SectionResource>,
        (base, approval): (Option<u64>, bool),
    ) -> Option<Self> {
        let settings = match held {
            Some(held) => settings_of(held)?.1,
            None => Vec::new(),
        };
        Some(Self {
            section,
            path: section.path().join("."),
            owner: held.map(|held| held.owner),
            state: held.and_then(|held| held.state),
            settings,
            secrets: held.map_or_else(Vec::new, |held| {
                held.secrets.iter().map(|slot| slot.key.clone()).collect()
            }),
            base,
            approval,
        })
    }
}

/// The value `text` gives a setting that holds `held` now, or a new one.
///
/// Text stays text. Every other value is read as TOML and keeps its type,
/// and a new setting is what TOML reads, else text.
fn read(text: &str, held: Option<&Value>) -> Option<Value> {
    let parsed = text.trim().parse::<Value>().ok();
    match held {
        Some(Value::String(_)) => Some(Value::from(text)),
        Some(held) => parsed.filter(|value| value.type_name() == held.type_name()),
        None => match parsed {
            Some(value) => Some(value),
            None => (!text.trim().is_empty()).then(|| Value::from(text)),
        },
    }
}

/// Sets the value at `path` of `table`; `false` where a part of the path is
/// no table.
fn set(table: &mut InlineTable, path: &[Key], value: Value) -> bool {
    match path {
        [] => false,
        [last] => {
            if table.get(last.get()).is_some_and(Value::is_inline_table) {
                return false;
            }
            table.insert(last.get(), value);
            true
        }
        [first, rest @ ..] => table
            .entry(first.get())
            .or_insert_with(|| Value::InlineTable(InlineTable::new()))
            .as_inline_table_mut()
            .is_some_and(|inner| set(inner, rest, value)),
    }
}

/// Removes the value at `path` of `table`, with each table it leaves empty
/// that no secret lies in.
fn unset(table: &mut InlineTable, (path, at): (&[&str], usize), secrets: &[SecretSlot]) {
    let Some(key) = path.get(at) else {
        return;
    };
    let next = at.saturating_add(1);
    if next == path.len() {
        table.remove(key);
        return;
    }
    if let Some(inner) = table.get_mut(key).and_then(Value::as_inline_table_mut) {
        unset(inner, (path, next), secrets);
        let here = path.get(..next).unwrap_or_default();
        if inner.is_empty() && !holds_secret(here, secrets) {
            table.remove(key);
        }
    }
}

/// The settings the form makes of `held`, as one TOML inline table.
///
/// # Errors
/// Returns the rows it got wrong; held settings that are no table refuse the
/// form as a whole, under `settings`.
pub fn edited(held: Option<&SectionResource>, rows: &[SettingForm]) -> Result<String, Problems> {
    let secrets = held.map_or(&[][..], |held| held.secrets.as_slice());
    let Some((mut table, drawn)) =
        held.map_or_else(|| Some((InlineTable::new(), Vec::new())), settings_of)
    else {
        return Err(Problems::from([(String::from("settings"), "unreadable")]));
    };
    let mut problems = Problems::new();
    for gone in drawn
        .iter()
        .filter(|setting| !rows.iter().any(|row| text(row.key.as_ref()) == setting.key))
    {
        if gone.fixed {
            problems.insert(String::from("settings"), "fixedRemoved");
        } else if let Ok(path) = Key::parse(&gone.key) {
            let path: Vec<&str> = path.iter().map(Key::get).collect();
            unset(&mut table, (&path, 0), secrets);
        }
    }
    for (position, row) in rows.iter().enumerate() {
        let mut wrong = |field: &str, key| {
            problems.insert(format!("settings.{position}.{field}"), key);
        };
        let key = text(row.key.as_ref());
        let value = row.value.as_deref().unwrap_or_default();
        if rows
            .iter()
            .take(position)
            .any(|other| text(other.key.as_ref()) == key)
        {
            wrong("key", "settingTwice");
            continue;
        }
        let before = drawn.iter().find(|setting| setting.key == key);
        if before.is_some_and(|setting| setting.value.trim() == value.trim()) {
            continue;
        }
        if before.is_some_and(|setting| setting.fixed) {
            wrong("value", "fixedChanged");
            continue;
        }
        let Ok(path) = Key::parse(key) else {
            wrong("key", "settingKeyInvalid");
            continue;
        };
        if path.last().is_some_and(|last| {
            SECRETS.contains(&last.get())
                || SECRETS
                    .iter()
                    .any(|secret| last.get() == format!("{secret}_file"))
        }) {
            wrong("key", "settingIsSecret");
            continue;
        }
        let held = path
            .split_first()
            .and_then(|(first, rest)| {
                rest.iter().try_fold(table.get(first.get())?, |at, key| {
                    at.as_inline_table()?.get(key.get())
                })
            })
            .cloned();
        match read(value, held.as_ref().filter(|_| before.is_some())) {
            None => wrong("value", "settingValueInvalid"),
            Some(value) => {
                if !set(&mut table, &path, value) {
                    wrong("key", "settingKeyInvalid");
                }
            }
        }
    }
    if problems.is_empty() {
        Ok(Value::InlineTable(table).to_string().trim().to_owned())
    } else {
        Err(problems)
    }
}

#[cfg(test)]
mod tests {
    use ferrofed_operator_api::console::{ConsoleState, Owner};
    use ferrofed_operator_api::resource::{BindingSection, Resource, SecretSlot, SectionResource};

    use super::{Binding, Problems, SettingForm, edited};

    /// A section with a value of every type, a quoted key, a table that
    /// holds only a secret and an array whose tables hold one.
    const SETTINGS: &str = r#"{ base_url = "https://resolver.example.org/fhir", timeout = "5s", retries = 2, enabled = true, ratio = 0.5, nodes = ["node-a", "node-b"], "odd.key" = "x", oauth2 = { client_id = "ferrofed" }, tls = {  }, keys = [{ id = "one" }] }"#;

    fn held() -> SectionResource {
        let slot = |key: &str| SecretSlot {
            key: key.to_owned(),
            reference: String::from("/run/secrets/synthetic-reference"),
        };
        SectionResource {
            resource: Resource::Binding(BindingSection::Pixm),
            owner: Owner::Console,
            state: Some(ConsoleState::Running),
            settings: Some(SETTINGS.to_owned()),
            secrets: vec![
                slot("oauth2.client_secret"),
                slot("tls.client_identity"),
                slot("keys[0].id_key"),
            ],
        }
    }

    fn untouched() -> Vec<SettingForm> {
        Binding::of(BindingSection::Pixm, Some(&held()), (Some(4), false))
            .expect("a section")
            .settings
            .into_iter()
            .map(|setting| SettingForm {
                key: Some(setting.key),
                value: Some(setting.value),
            })
            .collect()
    }

    fn read(text: &str) -> toml::Table {
        toml::from_str(&format!("held = {text}")).expect("a table")
    }

    /// The rows with `key` set to `value`, added when no row has it.
    fn with(key: &str, value: &str) -> Vec<SettingForm> {
        let mut rows = untouched();
        match rows.iter_mut().find(|row| row.key.as_deref() == Some(key)) {
            Some(row) => row.value = Some(value.to_owned()),
            None => rows.push(SettingForm {
                key: Some(key.to_owned()),
                value: Some(value.to_owned()),
            }),
        }
        rows
    }

    #[test]
    fn a_form_nobody_changed_makes_the_settings_it_was_drawn_from() {
        let next = edited(Some(&held()), &untouched()).expect("the settings");
        assert_eq!(read(SETTINGS), read(&next));
    }

    #[test]
    fn a_changed_value_keeps_its_type_and_every_other_setting() {
        for (key, value, from, to) in [
            ("retries", "3", "retries = 2", "retries = 3"),
            ("timeout", "30", "timeout = \"5s\"", "timeout = \"30\""),
            (
                "nodes",
                r#"["node-a"]"#,
                r#"["node-a", "node-b"]"#,
                r#"["node-a"]"#,
            ),
            ("\"odd.key\"", "y", "= \"x\"", "= \"y\""),
        ] {
            let next = edited(Some(&held()), &with(key, value)).expect("the settings");
            assert_eq!(read(&SETTINGS.replace(from, to)), read(&next), "{key}");
        }
    }

    #[test]
    fn a_value_of_another_type_is_refused() {
        let rows = with("retries", "many");
        let position = rows
            .iter()
            .position(|row| row.key.as_deref() == Some("retries"))
            .expect("a row");
        assert_eq!(
            Err(Problems::from([(
                format!("settings.{position}.value"),
                "settingValueInvalid"
            )])),
            edited(Some(&held()), &rows)
        );
    }

    #[test]
    fn a_removed_row_takes_its_key_and_leaves_the_table_of_a_secret() {
        let rows: Vec<SettingForm> = untouched()
            .into_iter()
            .filter(|row| row.key.as_deref() != Some("oauth2.client_id"))
            .collect();
        let next = edited(Some(&held()), &rows).expect("the settings");
        assert_eq!(
            read(&SETTINGS.replace(r#"client_id = "ferrofed""#, "")),
            read(&next),
            "the table stays for its secret"
        );
    }

    #[test]
    fn a_new_section_is_made_of_its_rows() {
        let rows = [
            ("base_url", "https://x.example.org"),
            ("a.b", "3"),
            ("a.c", "true"),
        ]
        .map(|(key, value)| SettingForm {
            key: Some(key.to_owned()),
            value: Some(value.to_owned()),
        });
        let next = edited(None, &rows).expect("the settings");
        assert_eq!(
            read(r#"{ base_url = "https://x.example.org", a = { b = 3, c = true } }"#),
            read(&next)
        );
    }

    #[test]
    fn a_secret_and_what_holds_one_by_its_place_do_not_change_as_a_setting() {
        for (key, value, problem) in [
            ("oauth2.client_secret", "synthetic", "settingIsSecret"),
            ("oauth2.client_secret_file", "/x", "settingIsSecret"),
            ("keys", "[]", "fixedChanged"),
            ("a..b", "x", "settingKeyInvalid"),
            ("timeout.more", "x", "settingKeyInvalid"),
        ] {
            let problems = edited(Some(&held()), &with(key, value)).expect_err("a refusal");
            assert_eq!(
                vec![&problem],
                problems.values().collect::<Vec<_>>(),
                "{key}"
            );
        }
    }
}
