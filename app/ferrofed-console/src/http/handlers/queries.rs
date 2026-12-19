// SPDX-FileCopyrightText: Cadasto B.V.
// SPDX-License-Identifier: BUSL-1.1

//! The Queries pages: `GET /queries`, the query log; `GET /queries/{query}`,
//! one query's record; and `/queries/run`, the query console, which a `GET`
//! draws and a `POST` runs.
//!
//! The log's address carries its filters alone, which name no patient. A
//! query and its parameters travel in the `POST` body and come back only
//! in the page that ran them (§5.4.1, N33).

use std::collections::BTreeMap;

use ferrofed_operator_api::operator::{PageRequest, StoredVersion};
use ferrofed_operator_api::query::{QueryListRequest, QueryResult};
use laravel::inertia::{self, Page, props};
use laravel::prelude::*;
use openehr_federation::options::OptionsRoot;
use openehr_its::rest::generated::definition::StoredQuery;
use serde::Serialize;

use crate::gateway::{
    Ask, Failure, FailureKind, Gateway, QueryId, StoredName, StoredVersionNumber, Target,
};
use crate::views::operator::Signed;
use crate::views::overview::Part;
use crate::views::queries::{Answered, Choices, Detail, Log};

/// The rows a page of the log holds.
const PAGE: u64 = 25;

/// The log's filters, from the address.
#[laravel::query]
#[derive(Debug)]
pub struct LogQuery {
    /// One result: `complete`, `partial`, `refused`, `timed-out` or `failed`.
    pub result: Option<String>,
    /// Text a stored query name, client or purpose holds.
    pub search: Option<String>,
    /// One node, by its registry id: only the queries its answers name.
    pub node: Option<String>,
    /// The page, from 1.
    #[default = 1]
    pub page: u64,
}

/// The filters the log draws back into its controls.
#[derive(Debug, Serialize)]
struct Filters {
    result: Option<QueryResult>,
    search: Option<String>,
    node: Option<String>,
    page: u64,
}

/// `GET /queries`: one page of the query log, newest first.
///
/// # Errors
/// Fails with `422` for a result that is none of the five.
pub async fn index(
    gateway: Inject<Gateway>,
    Signed(token): Signed,
    request: Request,
) -> laravel::Result<Page> {
    let query: LogQuery = request.query().await?;
    let filters = Filters {
        result: match query.result.as_deref() {
            None | Some("") => None,
            Some(text) => Some(
                QueryResult::ALL
                    .into_iter()
                    .find(|result| result.as_str() == text)
                    .or_abort(422)?,
            ),
        },
        search: query
            .search
            .map(|text| text.trim().to_owned())
            .filter(|text| !text.is_empty()),
        node: query
            .node
            .map(|node| node.trim().to_owned())
            .filter(|node| !node.is_empty()),
        page: query.page.max(1),
    };
    let asked = QueryListRequest {
        offset: filters.page.saturating_sub(1).saturating_mul(PAGE),
        limit: PAGE,
        result: filters.result,
        search: filters.search.clone(),
        node: filters.node.clone(),
    };
    let log = Part::of(
        "query log",
        gateway.queries(&token, &asked).await,
        Log::from,
    );
    Ok(inertia::render(
        "Queries/Index",
        props! { log => log, filters => filters },
    ))
}

/// `GET /queries/{query}`: one query's record.
///
/// # Errors
/// Fails with `404` for a path that is no query id.
pub async fn show(
    gateway: Inject<Gateway>,
    Signed(token): Signed,
    request: Request,
) -> laravel::Result<Page> {
    let id = request
        .route("query")
        .and_then(QueryId::new)
        .or_abort(404)?;
    let detail = Part::of(
        "query record",
        gateway.query(&token, &id).await,
        Detail::from,
    );
    Ok(inertia::render(
        "Queries/Show",
        props! { id => id, detail => detail },
    ))
}

/// One query parameter as the console's form posts it.
#[laravel::input]
#[derive(Debug, Clone)]
pub struct Parameter {
    /// Its name, with or without the `$`; a blank one arrives as `None`.
    pub name: Option<String>,
    /// Its value; a blank one arrives as `None`.
    pub value: Option<String>,
}

/// The query console's form.
#[laravel::input]
#[serde(rename_all = "camelCase")]
#[derive(Clone)]
pub struct RunForm {
    /// `aql` or `stored`.
    pub kind: String,
    /// The AQL of an ad hoc query.
    pub aql: Option<String>,
    /// The qualified name of a stored query.
    pub name: Option<String>,
    /// The version of a stored query, none for its latest.
    pub version: Option<String>,
    /// The query parameters.
    #[serde(default)]
    pub parameters: Vec<Parameter>,
    /// The endpoints to ask, none for every one.
    #[serde(default)]
    pub endpoints: Vec<String>,
    /// The dedup mode, none for the gateway's default.
    pub dedup: Option<String>,
    /// Whether to accept a partial answer.
    #[serde(default)]
    pub partial: bool,
}

impl std::fmt::Debug for RunForm {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        // NOTE: §5.4.1, N33: the query and its parameter values may name a patient.
        formatter
            .debug_struct("RunForm")
            .field("kind", &self.kind)
            .field("parameters", &self.parameters.len())
            .finish_non_exhaustive()
    }
}

impl RunForm {
    /// The query the form asks for, or the fields it got wrong, each with
    /// the message key the page draws.
    fn ask(&self) -> Result<Ask, BTreeMap<&'static str, &'static str>> {
        let mut problems = BTreeMap::new();
        let target = match self.kind.as_str() {
            "aql" => match self.aql.as_deref().map(str::trim) {
                Some(aql) if !aql.is_empty() => Some(Target::Aql(aql.to_owned())),
                _ => {
                    problems.insert("aql", "aqlRequired");
                    None
                }
            },
            "stored" => {
                let name = self
                    .name
                    .as_deref()
                    .map(str::trim)
                    .and_then(StoredName::new);
                let version = match self.version.as_deref().map(str::trim) {
                    None | Some("") => Ok(None),
                    Some(text) => StoredVersionNumber::new(text).map(Some).ok_or(()),
                };
                if name.is_none() {
                    problems.insert("name", "nameRequired");
                }
                if version.is_err() {
                    problems.insert("version", "versionInvalid");
                }
                name.zip(version.ok())
                    .map(|(name, version)| Target::Stored { name, version })
            }
            _ => {
                problems.insert("kind", "kindInvalid");
                None
            }
        };
        let mut parameters = BTreeMap::new();
        for parameter in &self.parameters {
            // NOTE: laravel-rust 0.4 validation.md, "Optional fields": a blank text arrives as null.
            let name = parameter
                .name
                .as_deref()
                .unwrap_or("")
                .trim()
                .trim_start_matches('$');
            let value = parameter.value.clone().unwrap_or_default();
            if name.is_empty() && value.is_empty() {
                continue;
            }
            let legal = !name.is_empty()
                && name
                    .bytes()
                    .all(|byte| byte.is_ascii_alphanumeric() || byte == b'_');
            if !legal || parameters.insert(name.to_owned(), value).is_some() {
                problems.insert("parameters", "parameterInvalid");
            }
        }
        match target {
            Some(target) if problems.is_empty() => Ok(Ask {
                target,
                parameters,
                endpoints: self.endpoints.clone(),
                dedup: self.dedup.clone().filter(|mode| !mode.is_empty()),
                partial: self.partial,
            }),
            _ => Err(problems),
        }
    }
}

/// What the console offers: the gateway's choices and its stored queries.
async fn offered(
    gateway: &Gateway,
    token: &crate::gateway::AccessToken,
) -> (Part<Choices>, Part<Vec<Listed>>) {
    let (description, stored) = tokio::join!(
        gateway.report::<OptionsRoot>(token),
        gateway.page::<StoredVersion<StoredQuery>>(
            token,
            PageRequest {
                offset: 0,
                limit: 100
            }
        ),
    );
    (
        Part::of("self-description", description, |description| {
            Choices::from(&description)
        }),
        Part::of("stored queries", stored, |page| {
            page.items
                .into_iter()
                .map(|listed| Listed {
                    name: listed.definition.name.to_string(),
                    version: listed.definition.version.to_string(),
                })
                .collect()
        }),
    )
}

/// One stored query the console offers.
#[derive(Debug, Serialize)]
struct Listed {
    name: String,
    version: String,
}

/// `GET /queries/run`: the query console.
pub async fn console(gateway: Inject<Gateway>, Signed(token): Signed) -> Page {
    let (choices, stored) = offered(&gateway, &token).await;
    inertia::render(
        "Queries/Run",
        props! { choices => choices, stored => stored },
    )
}

/// `POST /queries/run`: runs the form's query as the operator and draws
/// the console again with the answer, or with the fields to correct.
///
/// # Errors
/// Fails with `422` for a body that is not the console's form.
pub async fn run(
    gateway: Inject<Gateway>,
    Signed(token): Signed,
    request: Request,
) -> laravel::Result<Page> {
    let form: RunForm = request.parse()?;
    let (choices, stored) = offered(&gateway, &token).await;
    let page = match form.ask() {
        Ok(ask) => {
            let answer = match gateway.run(&token, &ask).await.map(Answered::of) {
                Ok(Some(value)) => Part::Read { value },
                Ok(None) => unreadable(),
                Err(error) => Part::of("query", Err(error), std::convert::identity),
            };
            inertia::render(
                "Queries/Run",
                props! { choices => choices, stored => stored, answer => answer },
            )
        }
        Err(problems) => inertia::render(
            "Queries/Run",
            props! { choices => choices, stored => stored, problems => problems },
        ),
    };
    Ok(page)
}

/// The failure of an answer that is no federated result set.
fn unreadable() -> Part<Answered> {
    tracing::warn!(
        read = "query",
        "the gateway answered no federated result set"
    );
    Part::Failed {
        failure: Failure {
            kind: FailureKind::Unreadable,
            status: None,
            code: None,
        },
    }
}
