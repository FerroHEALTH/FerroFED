// SPDX-FileCopyrightText: Cadasto B.V.
// SPDX-License-Identifier: BUSL-1.1

//! The result-cell seam: a node's `RESULT_SET` cell decoded into the typed
//! value the Tier comparator orders. ITS-REST types a cell as any JSON value;
//! the typed seam is our own design, since no specification governs it.
//!
//! A cell is a boolean, a number, a temporal value, a string, an RM
//! `DV_ORDERED` object decoded through `openehr-its` canonical JSON, any other
//! JSON, or null. The decoded cell keeps its canonical JSON text, the
//! fallback of rule 4 of the Tier comparator. The cells of a recombined
//! aggregate are encoded here too, so no other module of the merge sees a
//! `Value`.
#![expect(
    clippy::disallowed_types,
    reason = "the result-cell seam: ITS-REST types a RESULT_SET cell as a JSON value"
)]

use std::collections::BTreeMap;

use openehr_base::v1_3::base_types::identification::object_version_id::ObjectVersionId;
use openehr_base::v1_3::foundation_types::time::iso8601_date_time::Iso8601DateTime;
use openehr_its::json::from_canonical_value;
use openehr_rm::v1_2::data_types::quantity::dv_ordered::DvOrdered;
use rust_decimal::Decimal;
use serde_json::{Number, Value};

use super::place::anywhere;

/// One decoded cell, in the class order of the Tier comparator: boolean,
/// number, temporal, string, data value, other JSON, and null last.
#[derive(Debug, Clone)]
pub(super) enum Cell {
    /// A JSON boolean.
    Bool(bool),
    /// A JSON number.
    Number(Num),
    /// A string that is a complete ISO 8601 date-time.
    Temporal(Temporal),
    /// Any other string.
    Text(String),
    /// An RM `DV_ORDERED` value.
    Data(Box<Data>),
    /// Any other JSON, by its canonical text.
    Other(String),
    /// JSON `null`.
    Null,
}

impl Cell {
    /// The class rank of rule 2 of the Tier comparator.
    pub(super) fn rank(&self) -> u8 {
        match self {
            Self::Bool(_) => 0,
            Self::Number(_) => 1,
            Self::Temporal(_) => 2,
            Self::Text(_) => 3,
            Self::Data(_) => 4,
            Self::Other(_) => 5,
            Self::Null => 6,
        }
    }
}

/// A JSON number as the reader holds it: an integer, exactly, or a binary
/// float.
// NOTE: the JSON reader keeps a fractional number as an f64 (the workspace does
// not enable serde_json's arbitrary_precision), so a literal finer than f64
// arrives rounded; no integer is ever compared through f64.
#[derive(Debug, Clone, Copy)]
pub(super) enum Num {
    /// An integer that fits `i64` or `u64`.
    Int(i128),
    /// Any other number.
    Float(f64),
}

/// An ISO 8601 date or date-time, keyed on the instant it is placed at
/// ([`super::place`]).
#[derive(Debug, Clone)]
pub(super) struct Temporal {
    /// Whether the value carries an offset.
    pub(super) zoned: bool,
    /// Where it is placed, in nanoseconds from the epoch: its instant, or for
    /// a value in no known zone its local time read as UTC.
    pub(super) nanos: i128,
    /// The earliest instant it may be.
    pub(super) earliest: i128,
    /// The latest instant it may be, the same as the earliest for a value
    /// whose instant is known.
    pub(super) latest: i128,
    /// The value as written, the tie-break between two spellings of one
    /// instant.
    pub(super) text: String,
}

/// A decoded `DV_ORDERED` value.
#[derive(Debug, Clone)]
pub(super) struct Data {
    /// The RM value.
    pub(super) value: DvOrdered,
    /// Its canonical JSON text.
    pub(super) json: String,
    /// The rank of its comparability class among the values of the answer,
    /// assigned by [`super::compare::rank_classes`].
    pub(super) class: usize,
    /// Whether its magnitude is available (`less_than` decides with itself).
    pub(super) measured: bool,
}

/// Decodes one cell.
pub(super) fn decode(value: &Value) -> Cell {
    match value {
        Value::Null => Cell::Null,
        Value::Bool(flag) => Cell::Bool(*flag),
        Value::Number(number) => number_cell(number),
        Value::String(text) => {
            temporal(text).map_or_else(|| Cell::Text(text.clone()), Cell::Temporal)
        }
        Value::Object(_) => data(value).map_or_else(
            || Cell::Other(canonical(value)),
            |data| Cell::Data(Box::new(data)),
        ),
        Value::Array(_) => Cell::Other(canonical(value)),
    }
}

/// Decodes a string cell the gateway writes itself, an ENDPOINT attribute
/// value, as the client receives it: a JSON string (§9.3).
pub(super) fn text(value: &str) -> Cell {
    decode(&Value::String(value.to_owned()))
}

/// Decodes a cell of a column that holds a date or a date-time by the RM: a
/// partial one, such as `2024-05`, is placed at its first moment.
///
/// Any other cell is decoded as [`decode`] does.
pub(super) fn decode_date(value: &Value) -> Cell {
    match decode(value) {
        Cell::Text(text) => partial(&text).map_or(Cell::Text(text), Cell::Temporal),
        other => other,
    }
}

/// The first moment of the partial date or date-time `text`, or `None` for a
/// string that is neither.
// NOTE: a string that is no ISO 8601 date is legitimately a string, so a failed parse is the
// answer and not an error.
fn partial(text: &str) -> Option<Temporal> {
    let written = Iso8601DateTime {
        value: text.to_owned(),
    };
    let year = written.year()?;
    let or = |part: Option<u32>, first: u32| part.unwrap_or(first);
    let zone = match written.timezone() {
        Some(0) => "Z".to_owned(),
        Some(minutes) => {
            let sign = if minutes < 0 { '-' } else { '+' };
            let ahead = minutes.unsigned_abs();
            format!(
                "{sign}{:02}:{:02}",
                ahead.div_euclid(60),
                ahead.rem_euclid(60)
            )
        }
        None => String::new(),
    };
    let completed = format!(
        "{year:04}-{:02}-{:02}T{:02}:{:02}:{:02}{zone}",
        or(written.month(), 1),
        or(written.day(), 1),
        or(written.hour(), 0),
        or(written.minute(), 0),
        or(written.second(), 0),
    );
    Some(Temporal {
        text: text.to_owned(),
        ..temporal(&completed)?
    })
}

/// Reads the version uid of a row, the dedup key of §10.2: `Ok(None)` for
/// `null`, the `OBJECT_VERSION_ID` that `openehr-base` reads for a string, and
/// `Err` for any other cell, which is not a version uid at all.
///
/// A row whose version variable is unbound has no uid, so `null` is an
/// absent version and the row is never suppressed (AQL 1.1.0 §CONTAINS: an
/// `OR` binds one side). A string that is not an `OBJECT_VERSION_ID` is a
/// node defect, never a row without a duplicate.
pub(super) fn version(value: &Value) -> Result<Option<ObjectVersionId>, NotAVersion> {
    match value {
        Value::Null => Ok(None),
        Value::String(text) => ObjectVersionId::new(text.as_str())
            .map(Some)
            .map_err(|_malformed| NotAVersion),
        Value::Bool(_) | Value::Number(_) | Value::Array(_) | Value::Object(_) => Err(NotAVersion),
    }
}

/// A cell where a version uid was expected that is not one.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct NotAVersion;

fn number_cell(number: &Number) -> Cell {
    if let Some(integer) = number.as_i64() {
        Cell::Number(Num::Int(i128::from(integer)))
    } else if let Some(integer) = number.as_u64() {
        Cell::Number(Num::Int(i128::from(integer)))
    } else if let Some(float) = number.as_f64() {
        Cell::Number(Num::Float(float))
    } else {
        // NOTE: a Number is always one of the three; the text is the fallback.
        Cell::Other(number.to_string())
    }
}

/// The instant of a complete date-time, through `openehr-base`'s `diff`
/// against the epoch of the same zonedness, or `None` for any other string.
// NOTE: a string that is not a complete date-time is legitimately a string, not
// a defect, so a failed parse is the answer and not an error.
fn temporal(text: &str) -> Option<Temporal> {
    let value = Iso8601DateTime {
        value: text.to_owned(),
    };
    if value.is_partial() {
        return None;
    }
    let zoned = value.timezone().is_some();
    let epoch = Iso8601DateTime {
        value: if zoned {
            "1970-01-01T00:00:00Z".to_owned()
        } else {
            "1970-01-01T00:00:00".to_owned()
        },
    };
    let since = value.diff(&epoch)?;
    if since.years()? != 0 || since.months()? != 0 {
        return None;
    }
    let days = i128::from(since.weeks()?)
        .checked_mul(7)?
        .checked_add(i128::from(since.days()?))?;
    let seconds = days
        .checked_mul(86_400)?
        .checked_add(i128::from(since.hours()?).checked_mul(3_600)?)?
        .checked_add(i128::from(since.minutes()?).checked_mul(60)?)?
        .checked_add(i128::from(since.seconds()?))?;
    let magnitude = seconds
        .checked_mul(1_000_000_000)?
        .checked_add(fraction_nanos(since.fractional_seconds()?)?)?;
    let nanos = if since.is_negative()? {
        magnitude.checked_neg()?
    } else {
        magnitude
    };
    let (earliest, latest) = if zoned {
        (nanos, nanos)
    } else {
        anywhere(nanos)
    };
    Some(Temporal {
        zoned,
        nanos,
        earliest,
        latest,
        text: text.to_owned(),
    })
}

/// The nanoseconds of a fraction of a second in `[0, 1)`.
fn fraction_nanos(fraction: f64) -> Option<i128> {
    let nanos = (fraction * 1e9).round();
    if !(0.0..1e9).contains(&nanos) {
        return None;
    }
    #[expect(
        clippy::as_conversions,
        clippy::cast_possible_truncation,
        reason = "an integral f64 in [0, 1e9) converts to i128 exactly"
    )]
    let whole = nanos as i128;
    Some(whole)
}

/// A `DV_ORDERED` object, decoded through `openehr-its` canonical JSON, or
/// `None` for any other object.
// NOTE: an object that is not a DV_ORDERED (a DV_TEXT, an RM structure) is other
// JSON by rule 4, not a defect, so a failed decode is the answer.
fn data(value: &Value) -> Option<Data> {
    let decoded: DvOrdered = from_canonical_value(value).ok()?;
    let measured = decoded.less_than(&decoded).is_some();
    Some(Data {
        value: decoded,
        json: canonical(value),
        class: 0,
        measured,
    })
}

/// A JSON `null` cell, the recombined aggregate over no value (AQL 1.1.0
/// §Aggregate functions).
pub(super) fn null() -> Value {
    Value::Null
}

/// An integer cell, or `None` past the integers a JSON number holds exactly
/// here (`i64` and `u64`).
pub(super) fn integer(value: i128) -> Option<Value> {
    match i64::try_from(value) {
        Ok(signed) => Some(Value::from(signed)),
        Err(_) => u64::try_from(value).ok().map(Value::from),
    }
}

/// A real cell holding `value` exactly, or `None` when no binary64, the
/// number the writer keeps, reads back as `value`.
pub(super) fn exact_real(value: Decimal) -> Option<Value> {
    let float = nearest(value)?;
    let back = Decimal::from_str_exact(&float.to_string()).ok()?;
    (back == value)
        .then(|| Number::from_f64(float).map(Value::Number))
        .flatten()
}

/// The real cell nearest `value`.
pub(super) fn nearest_real(value: Decimal) -> Option<Value> {
    Number::from_f64(nearest(value)?).map(Value::Number)
}

/// The binary64 nearest `value`, read from its decimal text, which the
/// standard library rounds correctly.
fn nearest(value: Decimal) -> Option<f64> {
    value
        .to_string()
        .parse::<f64>()
        .ok()
        .filter(|float| float.is_finite())
}

/// The canonical JSON text of `value`: object members in key order at every
/// depth, the rest as the reader holds it.
pub(super) fn canonical(value: &Value) -> String {
    match value {
        Value::Object(members) => {
            let sorted: BTreeMap<&String, &Value> = members.iter().collect();
            let body: Vec<String> = sorted
                .into_iter()
                .map(|(key, member)| {
                    format!("{}:{}", Value::String(key.clone()), canonical(member))
                })
                .collect();
            format!("{{{}}}", body.join(","))
        }
        Value::Array(items) => {
            let body: Vec<String> = items.iter().map(canonical).collect();
            format!("[{}]", body.join(","))
        }
        Value::Null | Value::Bool(_) | Value::Number(_) | Value::String(_) => value.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::{Cell, decode, decode_date};
    use serde_json::json;

    #[test]
    fn a_complete_date_time_is_temporal_and_honours_its_offset() {
        let Cell::Temporal(later) = decode(&json!("2026-01-01T10:00:00+02:00")) else {
            panic!("a complete zoned date-time")
        };
        let Cell::Temporal(earlier) = decode(&json!("2026-01-01T09:00:00Z")) else {
            panic!("a complete zoned date-time")
        };
        assert!(
            later.nanos < earlier.nanos,
            "10:00+02:00 is 08:00Z, before 09:00Z, which a string comparison gets wrong"
        );
    }

    #[test]
    fn a_partial_date_time_or_a_date_is_a_string() {
        assert!(matches!(decode(&json!("2026-01")), Cell::Text(_)));
        assert!(matches!(decode(&json!("2026-01-01")), Cell::Text(_)));
        assert!(matches!(decode(&json!("abc")), Cell::Text(_)));
    }

    #[test]
    fn a_partial_date_of_a_date_column_is_its_first_moment() {
        for (partial, first) in [
            ("2026", "2026-01-01T00:00:00"),
            ("2026-05", "2026-05-01T00:00:00"),
            ("2026-05-17", "2026-05-17T00:00:00"),
            ("2026-05-17T09", "2026-05-17T09:00:00"),
            ("2026-05-17T09:30+02:00", "2026-05-17T07:30:00Z"),
        ] {
            let (Cell::Temporal(placed), Cell::Temporal(moment)) =
                (decode_date(&json!(partial)), decode(&json!(first)))
            else {
                panic!("{partial} is a date")
            };
            assert_eq!(placed.nanos, moment.nanos, "{partial}");
            assert_eq!(placed.text, partial, "the text stays as written");
        }
        assert!(matches!(decode_date(&json!("abc")), Cell::Text(_)));
    }

    #[test]
    fn the_fraction_is_kept_to_the_nanosecond() {
        let (Cell::Temporal(a), Cell::Temporal(b)) = (
            decode(&json!("2026-01-01T00:00:00.000000001Z")),
            decode(&json!("2026-01-01T00:00:00.000000002Z")),
        ) else {
            panic!("complete date-times")
        };
        assert_eq!(b.nanos - a.nanos, 1, "one nanosecond apart");
    }

    #[test]
    fn a_dv_quantity_decodes_through_canonical_json() {
        let cell = decode(&json!({"_type": "DV_QUANTITY", "magnitude": 72.0, "units": "kg"}));
        assert!(
            matches!(&cell, Cell::Data(data) if data.measured),
            "{cell:?}"
        );
    }

    #[test]
    fn an_object_that_is_no_dv_ordered_is_other_json_in_key_order() {
        let cell = decode(&json!({"b": 1, "a": [true, null]}));
        assert!(
            matches!(&cell, Cell::Other(text) if text == r#"{"a":[true,null],"b":1}"#),
            "{cell:?}"
        );
    }
}
