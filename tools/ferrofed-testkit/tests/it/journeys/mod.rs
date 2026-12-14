// SPDX-FileCopyrightText: Cadasto B.V.
// SPDX-License-Identifier: BUSL-1.1

//! The operator console's browser journeys, behind the `FERROFED_JOURNEYS`
//! gate (#608).
//!
//! Each journey drives headless Chrome over `WebDriver`, through a chromedriver
//! of its own, against a running gateway over two stub nodes and a
//! running console that draws every page whole, with FerroUI's script
//! modules loaded or refused. The operator signs in at a test
//! OpenID Provider. Each journey fails on any error the browser logs to its
//! console, and waits on elements explicitly, never on a timer.
//!
//! The gate is `FERROFED_JOURNEYS=1`; without it each journey returns at
//! once, so the ordinary suite needs no browser. The `journeys (browser)` job
//! of `.github/workflows/ci.yml` sets it and names the pinned chromedriver,
//! and `scripts/checks/e2e-placement.sh` keeps every gated
//! journey in this module. The book's screenshots of the console are taken
//! on the same stack behind a gate of their own, `FERROFED_SCREENSHOTS`
//! (`screenshots`). No specification governs the journeys: our own design.

mod admin;
mod browser;
mod configure;
mod configure_credentials;
mod configure_import;
mod configure_settings;
mod overview;
mod provider;
mod pseudo;
mod query;
mod reflow;
mod screenshots;
mod shell;
mod shots;
mod sign_in;
mod sign_out;
mod stack;
mod states;
mod stored;
mod views;

/// The environment variable that opts in to the browser journeys.
const JOURNEYS_GATE: &str = "FERROFED_JOURNEYS";

/// Whether the browser journeys run: only when [`JOURNEYS_GATE`] is `1`.
#[expect(
    clippy::disallowed_methods,
    reason = "a test-run switch is an environment variable of the test runner, which is no configuration"
)]
fn journeys_enabled() -> bool {
    std::env::var(JOURNEYS_GATE).is_ok_and(|value| value == "1")
}
