// SPDX-FileCopyrightText: Cadasto B.V.
// SPDX-License-Identifier: BUSL-1.1

//! The shape every stored section query of the exchange format shares.
//!
//! A section query selects, once per member, every whole composition that
//! contains one of a set of archetypes, with its uid and its template id,
//! because a FHIRconnect mapping is chosen per template:
//!
//! ```text
//! SELECT DISTINCT c AS composition, c/uid/value AS uid,
//!   c/archetype_details/template_id/value AS template_id
//! FROM EHR e CONTAINS COMPOSITION c
//!   CONTAINS (OBSERVATION a0[openEHR-EHR-OBSERVATION.laboratory_test_result.v1] OR …)
//! WHERE e/ehr_status/subject/external_ref/id/value = $patient
//!   AND e/ehr_status/subject/external_ref/namespace = $namespace
//! ```
//!
//! `DISTINCT` returns a composition once however many of its entries match
//! (AQL §DISTINCT). The patient is a parameter, so the text holds no
//! identifier, and the rewrite replaces the two predicates with each
//! member's own `ehr_id` (§7.1, §5.4.1, N33). Each category names its
//! archetypes from an openEHR template ([`crate::patient_summary`],
//! [`crate::laboratory`]), or, for a document one composition archetype
//! carries whole, by that archetype ([`composed`], [`crate::discharge`]).
//! A document whose legal authenticator is the record's attester also
//! selects the attestations of each composition's version, through
//! `VERSION v CONTAINS COMPOSITION c` ([`attested`],
//! [`crate::vaccination`]).

use openehr_query::ast::{
    ArchetypePredicate, ClassExprOperand, ColumnExpr, CompareOperand, ContainsConstraint,
    ContainsExpr, IdentifiedExpr, IdentifiedPath, ObjectPath, PathPart, PathPredicate,
    SelectClause, SelectExpr, SelectQuery, Terminal, WhereExpr,
};
use openehr_query::lexer::CompOp;

/// The parameter that carries the patient identifier, as its
/// `query_parameters` key names it.
pub const PATIENT: &str = "patient";

/// The parameter that carries the namespace that issued the identifier
/// (§5.2), as its `query_parameters` key names it.
pub const ISSUER: &str = "namespace";

/// One archetype a section selects compositions by.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Archetype {
    /// The RM class of the archetype's root, the class the `CONTAINS`
    /// expression names.
    pub class: &'static str,
    /// The archetype id.
    pub id: &'static str,
}

/// One archetype a section selects compositions by only where a template
/// section holds it: the `SECTION` archetype that holds it and the archetype.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Placed {
    /// The id of the `SECTION` archetype that holds the archetype.
    pub section: &'static str,
    /// The archetype.
    pub archetype: Archetype,
}

/// The aliases of the columns a described query selects in place of the composition.
///
/// They follow its uid and template id: what the document list's entry reads
/// of a composition, its period, language and territory.
pub const DESCRIPTION: [&str; 4] = ["start_time", "end_time", "language", "territory"];

/// Returns `query` selecting what the document list's entry reads of each composition.
///
/// In place of the whole composition it selects the uid and template id,
/// then the columns [`DESCRIPTION`] names, then any column after the
/// template id, such as the version's attestations.
///
/// The entry describes a composition by its uid's version, its context's
/// start and end time, and its language and territory (openEHR RM 1.1.0
/// `COMPOSITION`, `EVENT_CONTEXT`), so the list carries no more of it; a
/// read still asks for the whole composition. `DISTINCT` over the uid still
/// returns a composition once (AQL §DISTINCT). No specification governs
/// the projection: our own design.
#[must_use]
pub fn described(mut query: SelectQuery) -> SelectQuery {
    let column = |parts: &[&str], alias: &str| SelectExpr {
        column: ColumnExpr::Path(identified("c", parts)),
        alias: Some(alias.to_owned()),
    };
    let columns = &mut query.select.columns;
    if !columns.is_empty() {
        columns.remove(0);
    }
    let after = columns.len().min(2);
    let paths: [&[&str]; 4] = [
        &["context", "start_time", "value"],
        &["context", "end_time", "value"],
        &["language", "code_string"],
        &["territory", "code_string"],
    ];
    for (offset, (parts, alias)) in paths.iter().zip(DESCRIPTION).enumerate() {
        columns.insert(after.saturating_add(offset), column(parts, alias));
    }
    query
}

/// Returns the section query that selects the compositions containing at
/// least one of `archetypes`, or one of `held` under the `SECTION` that
/// holds it, or `None` when both are empty.
///
/// A placed archetype is selected as `SECTION s{i}[section] CONTAINS
/// CLASS a{i}[archetype]`, so a composition that records it under another
/// section is not selected (AQL §CONTAINS).
#[must_use]
pub fn query(archetypes: &[Archetype], held: &[Placed]) -> Option<SelectQuery> {
    let entries = entries(archetypes, held)?;
    Some(selecting(contained(
        class("COMPOSITION", "c", None),
        Some(entries),
    )))
}

/// Returns the query that selects every composition containing
/// `archetype`, in the shape [`query`] gives.
#[must_use]
pub fn containing(archetype: &Archetype) -> SelectQuery {
    selecting(contained(
        class("COMPOSITION", "c", None),
        Some(leaf(archetype, 0)),
    ))
}

/// Returns the query that selects every composition of the composition
/// archetype `composition`, whatever entries it holds, in the shape
/// [`query`] gives.
#[must_use]
pub fn composed(composition: &str) -> SelectQuery {
    let predicate = PathPredicate::Archetype(ArchetypePredicate::Hrid(composition.to_owned()));
    selecting(contained(class("COMPOSITION", "c", Some(predicate)), None))
}

/// Returns the query that selects every composition holding the `SECTION`
/// archetype `section`, with the attestations of its version.
///
/// It is in the shape [`query`] gives, with a fourth column, `attestations`
/// (openEHR RM Common `ORIGINAL_VERSION.attestations`).
#[must_use]
pub fn attested(section: &str) -> SelectQuery {
    let predicate = PathPredicate::Archetype(ArchetypePredicate::Hrid(section.to_owned()));
    let composition = contained(
        class("COMPOSITION", "c", None),
        Some(contained(class("SECTION", "s0", Some(predicate)), None)),
    );
    let version = ClassExprOperand::Version {
        variable: Some(String::from("v")),
        predicate: None,
    };
    let mut query = selecting(contained(version, Some(composition)));
    query.select.columns.push(SelectExpr {
        column: ColumnExpr::Path(identified("v", &["attestations"])),
        alias: Some(ATTESTATIONS.to_owned()),
    });
    query
}

/// The alias of the column [`attested`] selects the attestations in.
pub const ATTESTATIONS: &str = "attestations";

/// The query that selects each whole composition `c` the `CONTAINS`
/// expression `held` under the EHR binds, with its uid and its template id,
/// for the patient the two parameters name.
fn selecting(held: ContainsExpr) -> SelectQuery {
    let column = |path: IdentifiedPath, alias: &str| SelectExpr {
        column: ColumnExpr::Path(path),
        alias: Some(alias.to_owned()),
    };
    SelectQuery {
        select: SelectClause {
            distinct: true,
            top: None,
            columns: vec![
                column(identified("c", &[]), "composition"),
                column(identified("c", &["uid", "value"]), "uid"),
                column(
                    identified("c", &["archetype_details", "template_id", "value"]),
                    "template_id",
                ),
            ],
        },
        from: contained(class("EHR", "e", None), Some(held)),
        where_: Some(WhereExpr::And(
            Box::new(subject(&["id", "value"], PATIENT)),
            Box::new(subject(&["namespace"], ISSUER)),
        )),
        order_by: Vec::new(),
        limit: None,
    }
}

/// The `CONTAINS` expression under the composition: one class expression
/// per archetype, then one section expression per placed archetype, joined
/// by `OR`, or `None` for none.
fn entries(archetypes: &[Archetype], held: &[Placed]) -> Option<ContainsExpr> {
    let leaves = archetypes
        .iter()
        .enumerate()
        .map(|(index, archetype)| leaf(archetype, index))
        .chain(held.iter().enumerate().map(|(index, placed)| {
            let index = archetypes.len().saturating_add(index);
            let predicate =
                PathPredicate::Archetype(ArchetypePredicate::Hrid(placed.section.to_owned()));
            contained(
                class("SECTION", &format!("s{index}"), Some(predicate)),
                Some(leaf(&placed.archetype, index)),
            )
        }));
    leaves.reduce(|joined, leaf| ContainsExpr::Or(Box::new(joined), Box::new(leaf)))
}

/// The class expression of `archetype`, bound to the variable `a{index}`.
fn leaf(archetype: &Archetype, index: usize) -> ContainsExpr {
    let predicate = PathPredicate::Archetype(ArchetypePredicate::Hrid(archetype.id.to_owned()));
    contained(
        class(archetype.class, &format!("a{index}"), Some(predicate)),
        None,
    )
}

/// The path `root/part/…`, with no predicate.
pub(crate) fn identified(root: &str, parts: &[&str]) -> IdentifiedPath {
    let path = (!parts.is_empty()).then(|| ObjectPath {
        parts: parts
            .iter()
            .map(|name| PathPart {
                name: (*name).to_owned(),
                predicate: None,
            })
            .collect(),
    });
    IdentifiedPath::new(root.to_owned(), None, path)
}

/// The class expression `rm_type variable[predicate]`.
fn class(rm_type: &str, variable: &str, predicate: Option<PathPredicate>) -> ClassExprOperand {
    ClassExprOperand::Class {
        rm_type: rm_type.to_owned(),
        variable: Some(variable.to_owned()),
        predicate,
    }
}

/// `operand`, containing `inner` when given.
fn contained(operand: ClassExprOperand, inner: Option<ContainsExpr>) -> ContainsExpr {
    ContainsExpr::Contained {
        operand,
        contains: inner.map(|expr| {
            Box::new(ContainsConstraint {
                negated: false,
                expr,
            })
        }),
    }
}

/// `e/ehr_status/subject/external_ref/{tail} = ${parameter}`, the AST
/// holding a parameter with its `$` as the lexer reads it.
fn subject(tail: &[&str], parameter: &str) -> WhereExpr {
    let mut parts = vec!["ehr_status", "subject", "external_ref"];
    parts.extend_from_slice(tail);
    WhereExpr::identified(IdentifiedExpr::Compare {
        lhs: CompareOperand::Path(identified("e", &parts)),
        op: CompOp::Eq,
        rhs: Terminal::Parameter(format!("${parameter}")),
    })
}
