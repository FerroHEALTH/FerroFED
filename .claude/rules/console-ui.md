---
paths: ["app/ferrofed-console/**"]
---

<!-- SPDX-FileCopyrightText: Cadasto B.V. -->
<!-- SPDX-License-Identifier: BUSL-1.1 -->

# The FerroFED Console's own rules (`app/ferrofed-console`)

The console is a Laravel for Rust app (`laravel-rust`, pinned `=0.4.0`)
whose pages are React components that Inertia hands their props, drawn with
`@ferrohealth/ui`, the family's React library on shadcn
(FerroHEALTH/FerroUI), pinned exactly in the console's `package.json`. No
specification governs the rendering stack: the owner's decision of
2026-12-18 for every FerroHEALTH console. The design of record is the
approved canvas of the FerroFED screens (`FED-*`), and the rebuild is
tracked on #2436.

The family's console rules come first and are not repeated here:
`AGENTS.md`, the playbook `.claude/rules/console-laravel.md`, the skills
`console-components`, `console-i18n`, `console-props-privacy`,
`console-sign-in` and `console-screens-in-ci`, and FerroUI's `docs/api.md`
and component rules at the tag of the pinned version. This file keeps what
is particular to FerroFED's console.

## 1. The library leads the UI

- **FerroFED writes its own pages and the parts only it has** (the
  federation topology on FerroUI's React Flow layer, a node's completeness
  in a federated answer), composed from the library's primitives.
  Everything else is `@ferrohealth/ui`'s, and a gap is an issue on
  FerroHEALTH/FerroUI named on the FerroFED issue that waits on it, never a
  local copy, a shadow component or a stylesheet override.

## 2. The shape

- **A client of the gateway over HTTP and nothing else.** Every request is
  an ordinary request to the gateway's public surface (the ITS-REST face,
  `{base}/operator/` behind the `[auth] product_scope`, and the admin
  listener), sent from the console's server. The console links no part of
  the gateway (`ferrofed-engine`, `ferrofed-identity`, `ferrofed-server`);
  `app/ferrofed-engine/tests/it/architecture.rs` holds it. A page that
  needs what the gateway does not serve gets a gateway issue first, and
  never draws data the gateway did not send.
- **A route is a handler that renders an Inertia page** with typed props
  from the console's view models, never a `serde_json::Value`. A part a
  page reads that failed is drawn as the library's error state beside the
  parts that read, with the gateway's status and stable `code`.
- **An incomplete federated answer is never drawn as complete**
  (Federation Tier §11.4): every node's status and completeness from
  `meta.federation` is on the page that shows the answer.
- **Every word is a message** of the console's catalogs, English and
  Dutch; the server sends data and stable codes, never prose.
- **A form is an Inertia form** that posts to the console and is answered
  with a `303` back to its page; a configuration change is saved as a
  revision through the gateway's admin routes, and a secret is never sent
  back to the browser.

## 3. Privacy guarantees, each held by a test

- **No token in any answer**: the access token, the refresh token, a code
  and a verifier stay in `ferrohealth-session`'s server-side session.
- **No patient identifier in a URL, a prop, the history or a log**
  (`.claude/rules/identifier-hygiene.md`): a query and its parameters are
  a `POST` body, and a page prop carries what the screen shows and no more.
- **`Cache-Control: no-store` and a nonce-based Content-Security-Policy on
  every answer**, prefetch off, and Inertia history encryption on every
  page, cleared on the signed-out and session-expired pages.
- **No clinical value, token or password in a log line, a `Debug`
  rendering or an error**: a refusal from the gateway is logged by its
  status and code only.

## 4. Tests and screens

- **Rust:** `cargo nextest run -p ferrofed-console` drives the app
  in-process against a `wiremock` OpenID Provider and gateway.
- **Browser:** CI's `console` job runs the formatter and linter, the type
  check, the unit tests, the build and `npm audit`, then Playwright and axe
  at WCAG 2.2 AA on a desktop and a phone, light and dark, into the
  `console-screens` artifact.
- **Every page is checked on its CI screenshots against the canvas**
  before its pull request merges, and improved where it differs. The
  browser run is CI's, never a shared machine's.
