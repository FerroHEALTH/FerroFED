// SPDX-FileCopyrightText: Cadasto B.V.
// SPDX-License-Identifier: BUSL-1.1

//! `/resources/bindings/{section}`: one binding section, its settings and
//! its secrets, which the console adds, changes and removes.
//!
//! The form is drawn from the newest revision and saved on that revision, so
//! a change somebody else saved in between is refused by the gateway and
//! never written over. A secret not touched keeps its reference, and a
//! section the configuration file provides is shown and never changed. No
//! specification governs the console: our own design.

use std::fmt;

use ferrofed_operator_api::console::{Owner, Resources};
use ferrofed_operator_api::resource::{
    BindingSection, Resource, SecretChange, SectionRequest, SectionResource,
};
use ferrofed_operator_api::revision::{self, RevisionId};
use laravel::inertia::{self, Page, props};
use laravel::prelude::*;

use crate::gateway::config::Change;
use crate::gateway::{AccessToken, Failure, Gateway, GatewayError};
use crate::http::handlers::membership::{Changed, SAVED, Saved, logged};
use crate::http::handlers::secrets::{Secret, Unsaveable, text};
use crate::http::middleware::handle_inertia_requests::ACTION_FAILURE;
use crate::views::binding::{Binding, Problems, SettingForm, edited};
use crate::views::operator::Signed;
use crate::views::overview::Part;

/// One secret as the form posts it.
#[laravel::input]
#[derive(Clone, Default)]
pub struct SecretForm {
    /// Its dotted key.
    pub key: Option<String>,
    /// What happens to it: `keep`, `value`, `file` or `clear`.
    pub mode: Option<String>,
    /// Its value, for `value`; the form's `Debug` leaves it out.
    pub value: Option<String>,
    /// The absolute path of the file it is read from, for `file`.
    pub file: Option<String>,
}

impl SecretForm {
    /// The secret as the form names it.
    fn secret(&self) -> Secret<'_> {
        Secret {
            mode: text(self.mode.as_ref()),
            value: self.value.as_deref().unwrap_or_default(),
            file: text(self.file.as_ref()),
        }
    }
}

impl fmt::Debug for SecretForm {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("SecretForm")
            .field("key", &self.key)
            .field("mode", &self.mode)
            .field("file", &self.file)
            .finish_non_exhaustive()
    }
}

/// The edit of a binding section.
#[laravel::input]
#[derive(Debug, Clone)]
pub struct BindingForm {
    /// The revision the form was drawn from, none before the first.
    pub base: Option<u64>,
    /// Its settings, every one it keeps and every new one.
    #[serde(default)]
    pub settings: Vec<SettingForm>,
    /// Its secrets, those that are set and every new one.
    #[serde(default)]
    pub secrets: Vec<SecretForm>,
    /// Why it changes.
    pub reason: Option<String>,
}

/// The removal of a binding section.
#[laravel::input]
#[derive(Debug, Clone)]
pub struct RemovalForm {
    /// The revision the page was drawn from.
    pub base: Option<u64>,
    /// Why it goes.
    pub reason: Option<String>,
}

/// The section the path names.
fn section_of(request: &Request) -> laravel::Result<BindingSection> {
    request
        .route("section")
        .and_then(BindingSection::named)
        .or_abort(404)
}

/// The revision `base` names.
fn revision_of(base: Option<u64>) -> laravel::Result<Option<RevisionId>> {
    match base {
        None => Ok(None),
        Some(number) => Ok(Some(RevisionId::new(number).or_abort(422)?)),
    }
}

/// What the gateway holds of `section`.
struct Held {
    /// The section, when anyone provides it.
    section: Option<SectionResource>,
    /// The newest revision.
    head: Option<RevisionId>,
    /// Whether a change of it takes a second operator's approval.
    approval: bool,
}

impl Held {
    /// Reads `section` from the gateway's resources.
    async fn read(
        gateway: &Gateway,
        token: &AccessToken,
        section: BindingSection,
    ) -> Result<Self, GatewayError> {
        let resources = gateway.admin_report::<Resources>(token).await?;
        Ok(Self {
            approval: resources.approval.contains(&section),
            section: resources
                .sections
                .into_iter()
                .find(|held| held.resource == Resource::Binding(section)),
            head: resources.head,
        })
    }

    /// Whether the configuration file provides it.
    fn file_owned(&self) -> bool {
        self.section
            .as_ref()
            .is_some_and(|section| section.owner != Owner::Console)
    }

    /// The page of `section` as the revision `base` holds it.
    fn page(&self, section: BindingSection, base: Option<u64>) -> Option<Binding> {
        Binding::of(section, self.section.as_ref(), (base, self.approval))
    }
}

/// The page of `section`, with the rows to correct and how the last change
/// failed.
fn page(
    section: BindingSection,
    binding: Part<Option<Binding>>,
    problems: Option<Problems>,
    failure: Option<Failure>,
) -> Page {
    inertia::render(
        "Resources/Binding",
        props! {
            section => section.as_str(),
            path => section.path().join("."),
            binding => binding,
            problems => problems,
            failure => failure,
        },
    )
}

/// `GET /resources/bindings/{section}`: the section, drawn from the newest
/// revision.
///
/// # Errors
/// Fails with `404` for a path that names no binding section.
pub async fn edit(
    gateway: Inject<Gateway>,
    Signed(token): Signed,
    request: Request,
) -> laravel::Result<Page> {
    let section = section_of(&request)?;
    let failure = request
        .session()
        .ok()
        .and_then(|session| session.pull::<Failure>(ACTION_FAILURE));
    let binding = match Held::read(&gateway, &token, section).await {
        Ok(held) => Part::Read {
            value: held.page(section, held.head.map(RevisionId::get)),
        },
        Err(error) => Part::Failed {
            failure: logged("binding section", &error),
        },
    };
    Ok(page(section, binding, None, failure))
}

/// The changes `rows` make to the secrets of `held`.
fn changes(
    rows: &[SecretForm],
    held: Option<&SectionResource>,
    problems: &mut Problems,
) -> Vec<SecretChange> {
    let mut changes = Vec::new();
    for (position, row) in rows.iter().enumerate() {
        let key = text(row.key.as_ref());
        let set = held.is_some_and(|held| held.secrets.iter().any(|slot| slot.key == key));
        let mut wrong = |field: &str, problem| {
            problems.insert(format!("secrets.{position}.{field}"), problem);
        };
        if key.is_empty() {
            wrong("key", "secretKeyRequired");
            continue;
        }
        match row.secret().change(key, set, !set) {
            Ok(change) => changes.extend(change),
            Err(Unsaveable) => wrong("value", "secretInvalid"),
        }
    }
    changes
}

/// `POST /resources/bindings/{section}`: saves the section as the form
/// changes it.
///
/// It is saved as the revision after the one the form was drawn from, and
/// the answer returns to the resources, or draws the form again with the
/// rows to correct or the gateway's refusal.
///
/// # Errors
/// Fails with `404` for a path that names no binding section, `409` for one
/// the configuration file provides, and `422` for a body that is not the
/// form's.
pub async fn update(
    gateway: Inject<Gateway>,
    Signed(token): Signed,
    request: Request,
) -> laravel::Result<Response> {
    let section = section_of(&request)?;
    let form: BindingForm = request.parse()?;
    let base = revision_of(form.base)?;
    let held = match Held::read(&gateway, &token, section).await {
        Ok(held) => held,
        Err(error) => {
            let failure = logged("binding section", &error);
            return Ok(page(section, Part::Failed { failure }, None, None).into_response());
        }
    };
    laravel::abort_if(held.file_owned(), 409)?;
    let drawn = || Part::Read {
        value: held.page(section, form.base),
    };
    let settings = edited(held.section.as_ref(), &form.settings);
    let mut problems = settings.as_ref().err().cloned().unwrap_or_default();
    let secrets = changes(&form.secrets, held.section.as_ref(), &mut problems);
    let reason = revision::reason(form.reason.as_deref().unwrap_or_default());
    if reason.is_none() {
        problems.insert(String::from("reason"), "reasonRequired");
    }
    let (Ok(settings), Some(reason), true) = (settings, reason, problems.is_empty()) else {
        return Ok(page(section, drawn(), Some(problems), None).into_response());
    };
    let body = SectionRequest {
        base,
        reason: reason.to_owned(),
        settings,
        secrets,
    };
    let change = if held.section.is_none() {
        Changed::Added
    } else {
        Changed::Edited
    };
    match gateway.save_binding(&token, section, &body).await {
        Ok(revision) => Ok(Redirect::to("/resources")
            .with(
                SAVED,
                Saved {
                    revision: revision.id.get(),
                    change,
                },
            )
            .into_response()),
        Err(error) => {
            let failure = logged("binding section", &error);
            Ok(page(section, drawn(), None, Some(failure)).into_response())
        }
    }
}

/// `DELETE /resources/bindings/{section}`: saves the revision without the
/// console's section, and returns to the resources, or to the section with
/// the gateway's refusal.
///
/// # Errors
/// Fails with `404` for a path that names no binding section, and `422` for
/// a form that names no reason.
pub async fn destroy(
    gateway: Inject<Gateway>,
    Signed(token): Signed,
    request: Request,
) -> laravel::Result<Redirect> {
    let section = section_of(&request)?;
    let form: RemovalForm = request.parse()?;
    let base = revision_of(form.base)?;
    let reason = revision::reason(form.reason.as_deref().unwrap_or_default()).or_abort(422)?;
    Ok(
        match gateway
            .remove_binding(&token, section, Change { base, reason })
            .await
        {
            Ok(revision) => Redirect::to("/resources").with(
                SAVED,
                Saved {
                    revision: revision.id.get(),
                    change: Changed::Removed,
                },
            ),
            Err(error) => Redirect::to(format!("/resources/bindings/{}", section.as_str()))
                .with(ACTION_FAILURE, logged("remove binding section", &error)),
        },
    )
}
