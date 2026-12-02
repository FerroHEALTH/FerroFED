// SPDX-FileCopyrightText: Cadasto B.V.
// SPDX-License-Identifier: BUSL-1.1

//! The configuration tree read from its JSON Schema: one [`Section`] per
//! table, each holding its leaf [`Key`]s, in the order the schema declares
//! them. No specification governs this reading: our own design.

#![expect(
    clippy::disallowed_types,
    reason = "a JSON Schema document is JSON by definition (JSON Schema 2020-12 \
              Core §4.2): this module is the one seam that walks it as values"
)]

use serde_json::{Map, Value};

/// How a section is written in TOML.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Shape {
    /// `[path]`: one table.
    Table,
    /// `[[path]]`: an array of tables.
    Array,
    /// `[path.<name>]`: one table per name the operator chooses.
    Named,
}

/// One table of the configuration tree.
#[derive(Debug, Clone)]
pub(super) struct Section {
    /// The dotted path, `<name>` standing for an operator-chosen key.
    pub(super) path: String,
    /// How the section is written.
    pub(super) shape: Shape,
    /// The first paragraph of the table's description.
    pub(super) description: String,
    /// The leaf keys, in declaration order.
    pub(super) keys: Vec<Key>,
}

/// One leaf key.
#[derive(Debug, Clone)]
pub(super) struct Key {
    /// The key as written.
    pub(super) name: String,
    /// The type, in words.
    pub(super) kind: String,
    /// The default as TOML, `None` when the key has none.
    pub(super) default: Option<String>,
    /// Whether every table of its kind must name the key.
    pub(super) required: bool,
    /// The environment variable that sets the key.
    pub(super) env: String,
    /// The first paragraph of the key's description.
    pub(super) description: String,
}

/// The sections of the tree `root` describes, every table before the tables
/// it holds, with each key's environment variable under `prefix`.
///
/// # Errors
/// A message naming the `$ref` the schema does not define.
pub(super) fn sections(root: &Value, prefix: &str) -> Result<Vec<Section>, String> {
    let defs = root
        .get("$defs")
        .and_then(Value::as_object)
        .cloned()
        .unwrap_or_default();
    let walker = Walker { defs: &defs };
    let mut out = Vec::new();
    let place = Place {
        path: String::new(),
        env: prefix.to_owned(),
        shape: Shape::Table,
        described: None,
        inherited: root.get("default").filter(|d| d.is_object()),
    };
    walker.table(root, &place, &mut out)?;
    out.retain(|section| !section.keys.is_empty() || !section.path.is_empty());
    Ok(out)
}

/// Where a table sits: its path, its variable prefix, its shape, the
/// description its holder gives it and the default its holder fills it from.
struct Place<'a> {
    /// The dotted path.
    path: String,
    /// The environment variable prefix of its keys.
    env: String,
    /// How the table is written.
    shape: Shape,
    /// The holder's description of the table.
    described: Option<&'a str>,
    /// The holder's default of the table.
    inherited: Option<&'a Value>,
}

/// One table member that is itself a table.
struct Child<'a> {
    /// Its dotted path.
    path: String,
    /// Its environment variable prefix.
    env: String,
    /// Its schema.
    target: &'a Value,
    /// How it is written.
    shape: Shape,
    /// The holder's schema of the member.
    member: &'a Value,
    /// The member's name in its holder.
    name: &'a str,
}

/// Reads schemas against the `$defs` of one root.
struct Walker<'a> {
    /// The root's `$defs`.
    defs: &'a Map<String, Value>,
}

impl Walker<'_> {
    /// `node` with its `$ref` followed.
    fn resolve<'b>(&'b self, node: &'b Value) -> Result<&'b Value, String> {
        match node.get("$ref").and_then(Value::as_str) {
            Some(target) => {
                let name = target.trim_start_matches("#/$defs/");
                let def = self
                    .defs
                    .get(name)
                    .ok_or_else(|| format!("the schema defines no {target}"))?;
                self.resolve(def)
            }
            None => Ok(node),
        }
    }

    /// The schema `node` stands for once a `null` alternative is dropped.
    fn unwrap<'b>(&'b self, node: &'b Value) -> Result<&'b Value, String> {
        Ok(self.nullable(node)?.0)
    }

    /// The schema `node` stands for once a `null` alternative is dropped,
    /// and whether it had one.
    fn nullable<'b>(&'b self, node: &'b Value) -> Result<(&'b Value, bool), String> {
        let node = self.resolve(node)?;
        if let Some(Value::Array(types)) = node.get("type") {
            return Ok((node, types.iter().any(|t| t == "null")));
        }
        if let Some(Value::Array(branches)) = node.get("anyOf") {
            let rest: Vec<&Value> = branches
                .iter()
                .filter(|branch| !branch.get("type").is_some_and(|t| t == "null"))
                .collect();
            if let [one] = rest.as_slice()
                && rest.len() < branches.len()
            {
                return Ok((self.unwrap(one)?, true));
            }
        }
        Ok((node, false))
    }

    /// Whether `node` is a table with named members.
    fn is_table(node: &Value) -> bool {
        node.get("properties")
            .and_then(Value::as_object)
            .is_some_and(|members| !members.is_empty())
    }

    /// Adds the section described by `node` at `place`, then the sections
    /// of the tables it holds.
    fn table(&self, node: &Value, place: &Place<'_>, out: &mut Vec<Section>) -> Result<(), String> {
        let required: Vec<&str> = node
            .get("required")
            .and_then(Value::as_array)
            .map_or_else(Vec::new, |names| {
                names.iter().filter_map(Value::as_str).collect()
            });
        let mut keys = Vec::new();
        let mut children = Vec::new();
        let members = node.get("properties").and_then(Value::as_object);
        for (name, member) in members.into_iter().flatten() {
            let target = self.unwrap(member)?;
            if target.get("deprecated").is_some_and(|d| d == true) {
                continue;
            }
            if let Some(child) = self.child(name, member, target, place)? {
                children.push(child);
                continue;
            }
            // NOTE: a holder's own default wins over its member type's, as
            // serde's container `default` fills a missing table from the holder.
            let default = place
                .inherited
                .and_then(|table| table.get(name))
                .or_else(|| member.get("default"))
                .filter(|d| !d.is_null());
            let required = required.contains(&name.as_str());
            let optional = self.nullable(member)?.1;
            let default = match default {
                Some(value) => Some(toml_value(value)),
                None if required || optional => None,
                None => Some(empty(target, &join(&place.path, name))?),
            };
            keys.push(Key {
                name: name.clone(),
                kind: self.kind(member)?,
                default,
                required,
                env: format!("{}__{}", place.env, name.to_uppercase()),
                description: first_paragraph(member),
            });
        }
        out.push(Section {
            path: place.path.clone(),
            shape: place.shape,
            description: place
                .described
                .or_else(|| node.get("description").and_then(Value::as_str))
                .map(|text| clean(paragraph(text)))
                .unwrap_or_default(),
            keys,
        });
        for child in children {
            // A table the holder's default fills is read from it; an array or
            // a named table has no one default element, so its keys keep
            // their own.
            let inherited = match child.shape {
                Shape::Table => place
                    .inherited
                    .and_then(|holder| holder.get(child.name))
                    .or_else(|| child.member.get("default"))
                    .filter(|d| d.is_object()),
                Shape::Array | Shape::Named => None,
            };
            let below = Place {
                path: child.path,
                env: child.env,
                shape: child.shape,
                described: child.member.get("description").and_then(Value::as_str),
                inherited,
            };
            self.table(child.target, &below, out)?;
        }
        Ok(())
    }

    /// The table member `name` holds, when it is a table, an array of
    /// tables or a table per chosen name.
    fn child<'b>(
        &'b self,
        name: &'b str,
        member: &'b Value,
        target: &'b Value,
        place: &Place<'_>,
    ) -> Result<Option<Child<'b>>, String> {
        let path = join(&place.path, name);
        let env = format!("{}__{}", place.env, name.to_uppercase());
        if Self::is_table(target) {
            return Ok(Some(Child {
                path,
                env,
                target,
                shape: Shape::Table,
                member,
                name,
            }));
        }
        if let Some(items) = target.get("items") {
            let item = self.unwrap(items)?;
            if Self::is_table(item) {
                return Ok(Some(Child {
                    path,
                    env: format!("{env}__<N>"),
                    target: item,
                    shape: Shape::Array,
                    member,
                    name,
                }));
            }
        }
        if let Some(value) = target.get("additionalProperties").filter(|v| v.is_object()) {
            let value = self.unwrap(value)?;
            if Self::is_table(value) {
                return Ok(Some(Child {
                    path: join(&path, "<name>"),
                    env: format!("{env}__<NAME>"),
                    target: value,
                    shape: Shape::Named,
                    member,
                    name,
                }));
            }
        }
        Ok(None)
    }

    /// The type of `node`, in words.
    fn kind(&self, node: &Value) -> Result<String, String> {
        let node = self.resolve(node)?;
        if let Some(values) = node.get("enum").and_then(Value::as_array) {
            return Ok(one_of(values.iter()));
        }
        if let Some(value) = node.get("const") {
            return Ok(format!("`{}`", toml_value(value)));
        }
        for alternatives in ["oneOf", "anyOf"] {
            if let Some(Value::Array(branches)) = node.get(alternatives) {
                let mut kinds: Vec<String> = Vec::new();
                for branch in branches {
                    let branch = self.resolve(branch)?;
                    if branch.get("type").is_some_and(|t| t == "null") {
                        continue;
                    }
                    let kind = self.kind(branch)?;
                    if !kinds.contains(&kind) {
                        kinds.push(kind);
                    }
                }
                return Ok(kinds.join(" or "));
            }
        }
        let types: Vec<&str> = match node.get("type") {
            Some(Value::String(one)) => vec![one.as_str()],
            Some(Value::Array(many)) => many
                .iter()
                .filter_map(Value::as_str)
                .filter(|t| *t != "null")
                .collect(),
            _ => Vec::new(),
        };
        let mut words = Vec::new();
        for kind in types {
            words.push(match kind {
                "array" => match node.get("items") {
                    Some(items) => format!("array of {}", self.kind(items)?),
                    None => "array".to_owned(),
                },
                "object" => match node.get("additionalProperties").filter(|v| v.is_object()) {
                    Some(value) => format!("table of {}", self.kind(value)?),
                    None => "table".to_owned(),
                },
                other => other.to_owned(),
            });
        }
        Ok(if words.is_empty() {
            "any value".to_owned()
        } else {
            words.join(" or ")
        })
    }
}

/// The default of a key that serde fills when it is left out but whose
/// schema states none: schemars leaves out a default a field's
/// `skip_serializing_if` skips, which for an array or a table is its empty
/// value.
///
/// # Errors
/// A message naming the key at `path` when it is neither, since its
/// default is then unknown.
fn empty(target: &Value, path: &str) -> Result<String, String> {
    match target.get("type").and_then(Value::as_str) {
        Some("array") => Ok("[]".to_owned()),
        Some("object") => Ok("{}".to_owned()),
        _ => Err(format!(
            "{path} is filled when it is left out, but its schema states no default: \
             its type derives no `Serialize`, which schemars needs to write one"
        )),
    }
}

/// `values` as a choice, each a TOML value in a code span.
fn one_of<'a>(values: impl Iterator<Item = &'a Value>) -> String {
    let named: Vec<String> = values
        .filter(|value| !value.is_null())
        .map(|value| format!("`{}`", toml_value(value)))
        .collect();
    match named.as_slice() {
        [one] => one.clone(),
        _ => format!("one of {}", named.join(", ")),
    }
}

/// `path` and `name`, dotted.
fn join(path: &str, name: &str) -> String {
    if path.is_empty() {
        name.to_owned()
    } else {
        format!("{path}.{name}")
    }
}

/// The first paragraph of `member`'s description, on one line.
fn first_paragraph(member: &Value) -> String {
    member
        .get("description")
        .and_then(Value::as_str)
        .map(|text| clean(paragraph(text)))
        .unwrap_or_default()
}

/// The first paragraph of `text`.
fn paragraph(text: &str) -> &str {
    text.split("\n\n").next().unwrap_or_default().trim_end()
}

/// `text` on one line, with rustdoc's intra-doc links reduced to their text.
fn clean(text: &str) -> String {
    unlink(&text.split_whitespace().collect::<Vec<_>>().join(" "))
}

/// `text` with every `[label](target)` written as `label`, and every
/// `[label]` whose label is code written as the label alone.
fn unlink(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(open) = rest.find('[') {
        let (before, after) = rest.split_at(open);
        out.push_str(before);
        let Some(close) = after.find(']') else {
            out.push_str(after);
            return out;
        };
        let (label, tail) = after.split_at(close);
        let label = label.trim_start_matches('[');
        let tail = tail.trim_start_matches(']');
        if let Some(target) = tail.strip_prefix('(')
            && let Some(end) = target.find(')')
        {
            out.push_str(label);
            rest = target.split_at(end).1.trim_start_matches(')');
        } else if label.starts_with('`') && label.ends_with('`') {
            out.push_str(label);
            rest = tail;
        } else {
            out.push('[');
            out.push_str(label);
            out.push(']');
            rest = tail;
        }
    }
    out.push_str(rest);
    out
}

/// `value` as a TOML value: a JSON string is a valid TOML basic string, since
/// every JSON escape is a TOML one (TOML 1.0.0 §String).
pub(super) fn toml_value(value: &Value) -> String {
    match value {
        Value::Null => String::new(),
        Value::Bool(b) => b.to_string(),
        Value::Number(n) => n.to_string(),
        Value::String(s) => Value::String(s.clone()).to_string(),
        Value::Array(items) => format!(
            "[{}]",
            items.iter().map(toml_value).collect::<Vec<_>>().join(", ")
        ),
        Value::Object(members) => {
            if members.is_empty() {
                return "{}".to_owned();
            }
            format!(
                "{{ {} }}",
                members
                    .iter()
                    .filter(|(_, v)| !v.is_null())
                    .map(|(k, v)| format!("{} = {}", bare(k), toml_value(v)))
                    .collect::<Vec<_>>()
                    .join(", ")
            )
        }
    }
}

/// `key` bare when TOML allows it, quoted otherwise (TOML 1.0.0 §Keys).
fn bare(key: &str) -> String {
    if !key.is_empty()
        && key
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
    {
        key.to_owned()
    } else {
        Value::String(key.to_owned()).to_string()
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn a_tree_reads_as_its_tables_with_their_keys_defaults_and_variables() {
        let schema = json!({
            "type": "object",
            "properties": {
                "profile": {"description": "The profile.", "enum": ["production", "development"]},
                "server": {"$ref": "#/$defs/Server", "description": "The HTTP surface.\n\nMore."},
                "issuer": {"type": "array", "items": {"$ref": "#/$defs/Issuer"}},
                "credentials": {"type": "object", "additionalProperties": {"$ref": "#/$defs/Issuer"}},
            },
            "default": {"profile": "production", "server": {"listen": "127.0.0.1:8080"}},
            "$defs": {
                "Server": {
                    "type": "object",
                    "properties": {
                        "listen": {"type": "string", "description": "The [address](x) to bind."},
                        "limit": {"anyOf": [{"type": "integer"}, {"type": "null"}]},
                    },
                },
                "Issuer": {
                    "type": "object",
                    "required": ["url"],
                    "properties": {"url": {"type": "string"}},
                },
            },
        });
        let sections = sections(&schema, "FERROFED").expect("the schema reads");
        let paths: Vec<(&str, Shape)> = sections
            .iter()
            .map(|s| (s.path.as_str(), s.shape))
            .collect();
        assert_eq!(
            paths,
            vec![
                ("", Shape::Table),
                ("server", Shape::Table),
                ("issuer", Shape::Array),
                ("credentials.<name>", Shape::Named),
            ]
        );
        let profile = &sections[0].keys[0];
        assert_eq!(profile.kind, "one of `\"production\"`, `\"development\"`");
        assert_eq!(profile.env, "FERROFED__PROFILE");
        let server = &sections[1];
        assert_eq!(server.description, "The HTTP surface.");
        assert_eq!(
            server.keys[0].default.as_deref(),
            Some("\"127.0.0.1:8080\"")
        );
        assert_eq!(server.keys[1].default.as_deref(), None);
        assert_eq!(server.keys[0].description, "The address to bind.");
        assert_eq!(server.keys[0].env, "FERROFED__SERVER__LISTEN");
        assert_eq!(server.keys[1].kind, "integer");
        assert_eq!(sections[2].keys[0].env, "FERROFED__ISSUER__<N>__URL");
        assert!(sections[2].keys[0].required);
        assert_eq!(
            sections[3].keys[0].env,
            "FERROFED__CREDENTIALS__<NAME>__URL"
        );
    }

    #[test]
    fn a_holders_default_fills_the_keys_of_its_table() {
        let root = json!({
            "type": "object",
            "properties": {"server": {"$ref": "#/$defs/Server", "default": {"listen": "0.0.0.0:80"}}},
            "$defs": {"Server": {"type": "object", "properties": {"listen": {"type": "string"}}}},
        });
        let sections = sections(&root, "FERROFED").expect("the schema reads");
        // The root holds no key of its own, so its section is left out.
        assert_eq!(sections[0].path, "server");
        assert_eq!(
            sections[0].keys[0].default.as_deref(),
            Some("\"0.0.0.0:80\"")
        );
    }

    #[test]
    fn a_scalar_filled_with_no_stated_default_is_refused() {
        let root = json!({
            "type": "object",
            "properties": {"mode": {"enum": ["a", "b"]}, "codes": {"type": "array", "items": {"type": "string"}}},
        });
        let error = sections(&root, "FERROFED").expect_err("a scalar needs its default");
        assert!(error.contains("mode"), "{error}");
        let root = json!({
            "type": "object",
            "properties": {"codes": {"type": "array", "items": {"type": "string"}}},
        });
        let sections = sections(&root, "FERROFED").expect("an array is empty when left out");
        assert_eq!(sections[0].keys[0].default.as_deref(), Some("[]"));
    }

    #[test]
    fn an_undefined_reference_is_refused() {
        let root = json!({
            "type": "object",
            "properties": {"server": {"$ref": "#/$defs/Missing"}},
        });
        assert!(sections(&root, "FERROFED").is_err());
    }
}
