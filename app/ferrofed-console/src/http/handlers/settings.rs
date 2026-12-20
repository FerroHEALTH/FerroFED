// SPDX-FileCopyrightText: Cadasto B.V.
// SPDX-License-Identifier: BUSL-1.1

//! The Settings page, `GET /settings`, and the save of the settings an
//! operator changed, `PUT /settings`.
//!
//! The page draws the gateway's running configuration by section, read
//! from the admin listener with the newest revision from its resources
//! report; a failed read is drawn as the page's failure. A save sends the
//! changed values to `PUT /admin/config/settings` as the revision after the
//! one the page was drawn on, and the gateway refuses a setting that is not
//! editable, a secret among them, and a base that is no longer the newest.
//! The revision is saved, not applied. No specification governs the
//! console: our own design.

use std::collections::BTreeMap;

use ferrofed_operator_api::console::Resources;
use ferrofed_operator_api::revision::{self, RevisionId};
use ferrofed_operator_api::running::{RunningConfig, SettingsRequest};
use http::Method;
use laravel::inertia::{self, Page, props};
use laravel::prelude::*;

use crate::gateway::{Failure, Gateway};
use crate::http::handlers::membership::{Changed, SAVED, Saved};
use crate::http::middleware::handle_inertia_requests::ACTION_FAILURE;
use crate::views::operator::Signed;
use crate::views::overview::Part;
use crate::views::settings::GatewaySettings;

/// The save of settings on the admin listener.
const SETTINGS: &str = "/admin/config/settings";

/// The form of a save: the revision the page was drawn on, why, and each
/// changed setting by its dotted key with the text the operator typed.
#[laravel::input]
#[derive(Debug, Clone)]
pub struct SettingsForm {
    /// The newest revision when the page was drawn, none before the first.
    pub base: Option<u64>,
    /// Why the settings change.
    pub reason: Option<String>,
    /// Each changed setting's text, by its dotted key.
    #[serde(default)]
    pub settings: BTreeMap<String, String>,
}

/// `GET /settings`: the running configuration by section, with what the
/// last save saved or how it failed, once.
pub async fn show(gateway: Inject<Gateway>, Signed(token): Signed, request: Request) -> Page {
    let (running, resources) = tokio::join!(
        gateway.admin_report::<RunningConfig>(&token),
        gateway.admin_report::<Resources>(&token),
    );
    let settings = Part::of(
        "running configuration",
        running.and_then(|running| resources.map(|resources| (running, resources))),
        GatewaySettings::from,
    );
    let session = request.session().ok();
    let saved = session
        .as_ref()
        .and_then(|session| session.pull::<Saved>(SAVED));
    let action = session.and_then(|session| session.pull::<Failure>(ACTION_FAILURE));
    inertia::render(
        "Settings/Index",
        props! { settings => settings, saved => saved, action => action },
    )
}

/// `PUT /settings`: saves the changed settings as the revision after the
/// form's base, and returns to the page.
///
/// # Errors
/// Fails with `422` for a form that changes no setting, names no reason or
/// a reason over the limit, or names a base that is no revision.
pub async fn update(
    gateway: Inject<Gateway>,
    Signed(token): Signed,
    request: Request,
) -> laravel::Result<Redirect> {
    let form: SettingsForm = request.parse()?;
    let reason = revision::reason(form.reason.as_deref().unwrap_or_default())
        .or_abort(422)?
        .to_owned();
    laravel::abort_if(form.settings.is_empty(), 422)?;
    let base = match form.base {
        None => None,
        Some(number) => Some(RevisionId::new(number).or_abort(422)?),
    };
    let body = SettingsRequest {
        base,
        reason,
        settings: form.settings,
    };
    let saved = gateway
        .saved(&token, (Method::PUT, SETTINGS.to_owned()), &body)
        .await;
    let back = Redirect::to("/settings");
    Ok(match saved {
        Ok(revision) => back.with(
            SAVED,
            Saved {
                revision: revision.id.get(),
                change: Changed::Edited,
            },
        ),
        Err(error) => {
            let failure = error.failure();
            tracing::warn!(action = "settings", kind = ?failure.kind, status = ?failure.status, "an action on the gateway failed");
            back.with(ACTION_FAILURE, failure)
        }
    })
}
