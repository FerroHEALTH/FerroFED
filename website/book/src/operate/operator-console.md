<!-- SPDX-FileCopyrightText: Cadasto B.V. -->
<!-- SPDX-License-Identifier: BUSL-1.1 -->

# The operator console

The operator console is a web interface to a FerroFED federation, for the
people who run it. It ships as its own binary, `ferrofed-console`, and its own
image, `ghcr.io/ferrohealth/ferrofed-console`, beside the gateway. No
specification governs the console: it is FerroFED's own design.

The console is one more client of the gateway. It reaches the gateway over
HTTP, on the same public surface any other client uses, and it adds no
behaviour to the gateway. It stores no clinical data, and no page shows an
`ehr_id`. Every answer is `Cache-Control: no-store`, and the page puts
nothing in browser storage, a service worker or a URL.

## What is built

The console is a Laravel for Rust app whose pages are React pages drawn with
FerroUI, the FerroHEALTH component library (`@ferrohealth/ui`), in its
FerroFED theme. The console's server holds the sign-in, the session, the
operator's token and every call to the gateway, and hands each page only
what it draws.

- **Sign-in.** A visitor reads a sign-in card and signs in at your OpenID
  Provider. A sign-in the provider or the console stops (a provider that
  cannot be reached, a refused answer) is drawn as a page that says why and
  whether to try again. A sign-out lands on a signed-out page, and a
  session that ended on a session-expired page; both clear the browser
  history of the session.
- **The frame.** A signed-in operator reads every page in one frame: the
  sidebar with the product switcher, Help at its foot and the operator's
  menu below it (Preferences, the language and Sign out), and on a phone a
  menu that opens over the page. `Ctrl+K` or `Cmd+K` opens the command
  menu, and `?` lists the keyboard shortcuts. On a phone every list fits
  the screen: a row keeps its first column, its state and its menu, writes
  the other columns under the first, and leaves out the answer times, the
  counts of versions and runs, and a query's purpose and duration, each on
  the item's own page, and a consent decision's query, which its menu opens.
  In every table a long name wraps and the header row stays in view while
  the page scrolls. A table still wider than its place, such as one with a
  long unbroken identifier on a phone, scrolls sideways, and its first
  column stays in view where the screen has room for it.
- **The overview.** "Run a query" and four figures: the nodes reachable,
  the queries of the last 24 hours, the median answer time with its 95th
  percentile, and the share of complete answers. Below them, Needs
  attention lists the unreachable and degraded nodes, the open integrity
  incidents by kind, time and members, each opening the Integrity page, and
  any read that failed. Then come the queries per hour, a Federation card
  with the organisations, the nodes and the services by state and the
  stored queries, the configuration revision that runs with who applied it
  and when, and the five newest queries. Each part reads the gateway on its
  own, so a read the gateway refuses is drawn as its failure and never as
  an empty list. The network by organisation lives on the Organisations
  page, and the running gateway's version, replica and profile are in
  Help, under About.
- **Queries.** The query console runs an AQL query or a stored query at a
  version as the signed-in operator, through the gateway's ITS-REST face,
  with its parameters, the endpoints to ask, the dedup mode and best-effort
  completion. The query and its parameters travel in the request body,
  never in an address. The answer shows whether it is complete, each node's
  status, rows and answer time, the rows, and the raw result set. The query
  log lists the gateway's query record a page at a time, newest first, with
  the last day's share of complete, partial and refused or failed queries,
  filtered by result or by query id, stored query, client or purpose. A query's
  page shows who asked, how many nodes answered in how long against the
  budget, each node's part and the AQL the gateway sent to each node, when
  it kept it ([Client authentication](authentication.md) describes the
  record).
- **Stored queries.** The registry lists every stored query by its
  qualified name, with its newest version, how many versions it has, who
  holds it (the console, the definition files or the gateway itself), its
  runs of the last day and when it was saved, filtered by namespace or
  owner. A stored query's page shows the AQL of a version with the
  parameters it binds, every version, and, where the gateway sends stored
  queries to its members, whether each member holds the version, read live.
  "Send again" repairs a member that lacks it, on the gateway's admin
  listener. A new version is saved with a `PUT` of its AQL, and sent to
  every member when the operator asks.
- **Organisations and nodes.** The organisations list shows each
  organisation by name with its nodes, its state and its slowest node's
  median answer time; an empty federation shows the steps to a first
  member. An organisation's page shows its answer times over the last 24
  hours, its facts, and its nodes and endpoints. All nodes lists every node
  worst first, and "Add node" there names the organisations the console
  holds, or adds a new one. A node's page says since when it has not answered, shows each
  endpoint's state, last answer and answer times, and "Probe now" asks the
  node through the gateway's admin listener and says what it showed. The
  states and times are what the replica the console reads observed
  ([Health](health.md#node-answer-times)).
- **Changing the members.** An operator adds an organisation with its first
  node and that node's Query API endpoint, adds a node to an organisation,
  edits an organisation's name and membership, removes it, and takes a node
  out of the queries or back in. "Edit node" changes the node's system id
  and product and each endpoint's base URL, whether it is in service and,
  for a FHIR endpoint, its categories, profiles and `ehr_id` system, and
  adds and removes endpoints; a node keeps at least one Query API endpoint.
  An endpoint's credentials open in a sheet, where a secret is written and
  never shown again. Each change is saved as a revision, on the one the form
  was drawn from, and applies from the Revisions page. A form changes only
  what the operator changed. A member of the registry file or of a directory
  is read-only here.
- **Services.** Services lists each service the gateway asks besides its
  nodes (the identity resolver, the localizer, the demographics service,
  the consent pre-filter, the care services directory, the identity
  registry and the audit repositories, as the deployment configures them)
  with what it does and its state, and names the fault the gateway reports
  beside a service that is not up. A service's page shows its state, the
  fault in words and the replica that observed it. The gateway sends no
  probe of its own to a service: the state is what its last request to it
  showed, read from `GET {base}/operator/dependencies`.
- **Integrity.** The Integrity page lists the open integrity incidents,
  newest first, each with its number, its kind in words, what it means, the
  nodes and endpoints it names and when it happened, and the resolved ones
  with who cleared them and why, beside each kind's count since the
  replica started. The replica keeps the last 20 of each kind, and the page
  says since when and how many earlier ones it no longer lists. A collision
  about an `ehr_id` has Clear, which asks for a
  reason and sends `POST /admin/incidents/{sequence}/clear` to the admin
  listener, so the clear names the incident by its number and no `ehr_id`
  passes through the browser; a toast says what the replica forgot. A
  routing conflict opens its node instead. Each replica keeps its own
  incidents and the console reaches one admin listener, so a clear acts on
  that replica only ([Clearing a held
  collision](registry.md#clearing-a-held-collision)).
- **Consent.** The Consent page lists the consent pre-filter's decisions of
  the last day that refused a query whole, excluded nodes or were set aside
  for an emergency, newest first, each with its time, the query it links
  to, the caller, the purposes of use and the decision, read from
  `GET {base}/operator/consent` ([Consent](consent.md)). A line above them
  counts the day's decisions, the refusals, the nodes excluded and the
  emergencies; filters choose a decision, a query id or a caller, and the
  nodes each decision named sit behind the View menu. Beside them, What
  callers learn shows `federation.consent.disclose`,
  `federation.consent.emergency` and the emergency purposes of
  `access_log.emergency_purpose` from the running configuration on the
  admin listener, each with where its value comes from. It says a change takes a
  second operator's approval when the resources report names the consent
  section under `approval`. No patient is
  kept or shown.
- **Audit trail.** The Audit trail page lists every access the gateway
  intermediated and every action an operator ran on the admin listener,
  newest first, as the gateway reads them back from its Audit Record
  Repository through `GET {base}/operator/audit` ([The trail on the
  operator surface](audit.md#the-trail-on-the-operator-surface)). Each row
  names the time, the action, who acted (the client, or the operator's
  subject), the purposes of use and the outcome,
  and links its record. A range of days, read in the operator's time zone,
  and filters by kind, outcome and purpose of use choose the records; with
  no range the page shows the last 24 hours. A record opens in a sheet from
  the address (`/audit?record=<id>`), read through
  `GET {base}/operator/audit/{record_id}`, with its caller, purposes, stored
  query, rows delivered, the nodes reached, a link to its query and Copy as
  JSON. A range of more than 10,000 records asks for a shorter one, and a
  gateway that keeps no trail it can read back says where its records go.
  Export downloads every record the range and the filters admit, at most
  10,000, as one JSON document, `audit-trail.json`. A record carries only
  what the gateway's allow-list lets out: no patient, `ehr_id` or query
  text.
- **Preferences and Help.** Preferences keeps the operator's language,
  density, date format, time zone and whether single keys act as shortcuts,
  in a cookie of the browser. Help links this book and names the version of
  the console, of the gateway it reads and of each component it is built
  on.
- **Not found.** A path the console does not serve answers `404` with its
  page.

- **Certificates and trust.** The Certificates and trust page shows the
  gateway's trust material, read-only, as `GET {base}/operator/trust`
  answers it ([Client authentication](authentication.md)): every
  certificate the listeners serve or trust and each member endpoint's
  client identity, with its subject and SHA-256 fingerprint, issuer, key
  algorithm with its curve or size, end date and state; the issuers on the trust list with what
  their tokens are, their audiences, how their keys are read and whether
  each is a national contact point; and the keys the JWK Set publishes,
  with their thumbprints and where a signing key stands in its rotation
  (active, retiring or next). A certificate within 30 days of its end, or
  past it, is named in an alert at the top. Download JWK Set fetches
  `{base}/.well-known/jwks.json` from the gateway. The gateway keeps no
  creation date of a key, so the page shows none.
- **Self-description.** The Self-description page draws what a client
  reads at `OPTIONS {base}/`: the federation's id, the Federation API
  version and the last day fixes are published for, then the capabilities,
  the limits, the ITS-REST areas, the localization, the endpoints and the
  manufacturer, each a section to open or close. Copy JSON copies the
  document, and Download JSON downloads it as `self-description.json`.
- **Settings.** The Settings page, at the foot of the sidebar, draws every
  deployment-wide setting of the running configuration as
  `GET /admin/config/running` answers it on the admin listener, one group
  per section, each with the value the gateway runs, where it comes from
  (the file, the environment, a `--set` argument, a revision or the
  default), its dotted key and whether a change waits for the next start.
  Under `config.ui = "managed"` an operator changes the editable settings,
  names a reason and saves them as the revision after the newest one
  through `PUT /admin/config/settings` ([Configuration
  revisions](configuration-revisions.md)); the revision is saved, not
  applied. A binding section is changed on its own page under Resources and
  owners; any other list, table or secret is changed by an import, and a
  secret shows only whether it is set and the file it is read from. Under
  `config.ui = "off"` the page is read-only.
- **Revisions.** The Revisions page, under Configuration in the sidebar,
  reads `GET /admin/config` for where the running revision stands and
  draws it first: a revision that waits for its confirmation, with the
  resources it changes, the time left and Confirm and Roll back, or the
  newest revision saved and not applied, with what it needs (a second
  operator's approval, a confirmation once applied) and Apply or Approve.
  Below it the history lists every revision, newest first, 25 to a page,
  with where it came from, its reason, who
  saved it and whether it runs,
  and the opened revision (the newest by default) shows the keys it
  changes against its base and downloads as TOML. Roll back restores the
  revision before the running one, with a reason. Import saves a TOML file
  of at most 1 MiB as the revision after the newest one, not applied, and
  opens it with its changes, to apply from there.
- **Resources and owners.** The Resources page lists every member, onward
  credential, binding section and stored-query version of
  `GET /admin/config/resources`, with who owns it (the file, a directory,
  the console, the gateway or the store) and, for one the console holds,
  whether it runs or waits to be applied, filtered by kind and owner. A
  binding section opens a page with one row per setting and its write-only
  secrets, where an operator changes it, adds one that is missing or removes
  it, saved as a revision. A setting whose tables hold a secret each is
  shown there and changed by an import.
- **The topology.** The federation read top to bottom. The callers stand
  above the gateway: every issuer on the trust list, the national contact
  point marked, each with the queries it sent in the last 24 hours, and
  their edges run along one line into the gateway's top. The services the
  gateway uses stand on its left, the audit edge dashed, and the
  organisations it asks on its right, both centred on the gateway. Each
  federation node stands beside its organisation with its state and median
  answer time, all as the replica last observed them. A path to a part in
  trouble is dashed in its colour. The graph opens at the callers, at a zoom
  where every card reads and none lies under the minimap; drag it down to
  reach the rest, or use Fit view and the minimap to see the whole
  federation. Picking a part opens its
  facts over the graph's top right corner with a link to its page, a
  caller its row on the Certificates and trust page, and Close, Escape or a
  click on the graph closes them. On a phone, or by choice, the graph is a
  list in the same order. Only what the gateway reports is drawn: its
  self-description, its node report, its dependency report, its trust list
  and its query record.

## The screens

The `console` job of `ci.yml` draws every page against a stub gateway that
answers invented documents, captures each on a desktop, in the dark theme
and on a phone, and holds each to WCAG 2.2 AA with axe. It uploads the
captures as the `console-screens` artifact, and
`scripts/site/console-screens.sh <run-id>` copies them into this book and
the README.

![The overview: four figures for the nodes reachable, the queries today, the median answer and the complete answers, what needs attention, the queries per hour, the federation and its services, and the recent queries.](img/console/overview.png)

[The overview in the dark theme](img/console/overview-dark.png)

![The topology: the callers above the gateway, the services it uses on its left, the organisations it asks on its right and each organisation's nodes beside it, a path to a part in trouble dashed.](img/console/topology.png)

![A node picked on the topology: its state, answer times, last answer and replica over the graph's top right corner, with a link to its page.](img/console/topology-node.png)

![The sign-in card: the FerroFED mark, "Sign in" and the button that signs in at your organisation's provider.](img/console/sign-in.png)

![Preferences: the language, the density, the date format, the time zone and single-key shortcuts.](img/console/preferences.png)

![Help: the book, the console's build and the gateway it reads.](img/console/help.png)

![Edit node: the node's system id and product, a card per endpoint with its address, whether it is in service and what a FHIR endpoint serves, and the reason.](img/console/node-edit.png)

[Edit node in the dark theme](img/console/node-edit-dark.png)

![A binding section: one row per setting, a write-only secret that is set, and the reason.](img/console/binding-edit.png)

[A binding section in the dark theme](img/console/binding-edit-dark.png)

## Why a console of its own

The gateway authenticates every request by bearer token and holds no browser
session ([Client authentication](authentication.md)). The console holds the
operator's session on its own server and calls the gateway with the
operator's token, so the gateway's authentication stays as it is. The gateway
also serves no static files: it answers `501` on a path it does not serve,
and its request log carries no body and no header value.

## Configuration

The console reads the TOML file `FERROFED_CONSOLE_CONFIG` names, with the
family's loader (`ferrohealth-config`). Every key can be set from the
environment as `FERROFED_CONSOLE__<SECTION>__<KEY>`, and the client secret
can be read from a file through `client_secret_file`. A refused
configuration names the key, never a value, so no secret reaches a message
or a log. `ferrofed-console config check` reads and checks the file without
binding a socket or asking the provider.

```toml
[site]
organisation = "Example Federation"
profile_url = "https://idp.example.org/account"
time_zone = "Europe/Amsterdam"
products = [{ id = "ferropix", url = "https://pix.example.org/" }]

[gateway]
base_url = "https://gateway.example.org/"
admin_url = "http://ferrofed-0.ferrofed-admin.internal:9464/"
timeout = "30s"

[server]
trusted_proxies = ["10.0.0.5"]

[session]
secure_cookie = true
idle_timeout = "30min"
absolute_timeout = "12h"

[oidc]
issuer = "https://idp.example.org/realms/ferrofed"
client_id = "ferrofed-console"
client_secret_file = "/run/secrets/console-client-secret"
redirect_uri = "https://console.example.org/auth/callback"
end_session_endpoint = "https://idp.example.org/realms/ferrofed/protocol/openid-connect/logout"
post_logout_redirect_uri = "https://console.example.org/signed-out"
scopes = ["openid"]
```

`[server] trusted_proxies` names the proxies in front of the console, each an
address or a CIDR block, whose `X-Forwarded-For` and `X-Forwarded-Proto`
headers it believes. It is empty by default
([Serve it over HTTPS](https.md)).

`[site]` is what the frame shows: the organisation under the product, the
link to the operator's profile at the provider, the time zone dates are
written in unless the operator chooses another, and the other FerroHEALTH
products the site runs, which the switcher lists. `[gateway] base_url` is
the gateway's `{base}`; the operator's token must carry the gateway's
`auth.product_scope`. `admin_url` is the admin listener of one
replica, which runs "Send again" for a stored query; without it the console
does not offer the action. The admin listener belongs on an internal network
only.

The `[oidc]` and `[session]` tables are those of `ferrohealth-session`, the
family's console sign-in. With `issuer` alone, the console reads the
provider's endpoints from its discovery document when it starts (OpenID
Connect Discovery 1.0 §4); each endpoint the table names takes the place
of the discovered one. The provider's URLs must be `https` unless their host
is loopback, and `scopes` must include `openid`. `secure_cookie = false`
sends the cookies over plain HTTP, so the console refuses it unless
`redirect_uri` is an `http` URL on a loopback host.

What Laravel for Rust owns is read from its own variables: `APP_KEY`, the
key the console seals its cookies with (AES-256-GCM, required), `APP_URL`,
the address operators open, and `SERVER_HOST` and `SERVER_PORT`, where it
listens. Make a key with:

```sh
printf 'APP_KEY=base64:%s\n' "$(openssl rand -base64 32)"
```

The console logs to standard output, at the level `LOG_LEVEL` or `RUST_LOG`
sets (`info` by default). `LOG_FORMAT` is `json` in the image and `text`
elsewhere. Each request gets one line with the method, the route's template,
the status, the duration and the request's id, and no line names a path or a
query. The console exports no traces and no metrics.

The image sets `SERVER_HOST=0.0.0.0` and `SERVER_PORT=3000`, runs as the
numeric user `65532`, and runs `healthcheck`, which asks `GET /up`, as its
`HEALTHCHECK`.

## From the release compose file

The `compose.yaml` every release carries runs the console beside the
gateway under the `console` profile, from the published image at the
release's version, with the gateway's hardening: a read-only root
filesystem, every capability dropped, `no-new-privileges`, and CPU and
memory limits. Its port binds the loopback interface, as the gateway's
does.

```sh
# the client secret at your OpenID Provider, read as a file secret
printf '%s' "$CLIENT_SECRET" > secrets/console_oidc_client_secret
# the key the console seals its cookies with
printf 'APP_KEY=base64:%s\n' "$(openssl rand -base64 32)" > secrets/console.env
export FERROFED_CONSOLE__OIDC__ISSUER=https://idp.example.org/realms/ferrofed
export FERROFED_CONSOLE__OIDC__CLIENT_ID=ferrofed-console
export FERROFED_CONSOLE__OIDC__CLIENT_SECRET_FILE=/run/secrets/console_oidc_client_secret
export FERROFED_CONSOLE__OIDC__REDIRECT_URI=http://127.0.0.1:3000/auth/callback
export FERROFED_CONSOLE__SESSION__SECURE_COOKIE=false
docker compose --profile console up --wait
```

Then open `http://127.0.0.1:3000`. The console reaches the gateway over
the compose network at `http://ferrofed:8080/`
(`FERROFED_CONSOLE__GATEWAY__BASE_URL`). `secure_cookie = false` is
admitted only because the redirect URI is plain HTTP on loopback; behind a
proxy that ends TLS, drop it and name the proxy's URL as the redirect URI
([Serve it over HTTPS](https.md)).
Every variable the service passes through is set only when your shell or
`.env` sets it. `FERROFED_CONSOLE_PORT`, `FERROFED_CONSOLE_CPUS` and
`FERROFED_CONSOLE_MEMORY` move the port and the limits, and
`FERROFED_CONSOLE_OIDC_CLIENT_SECRET_FILE` another secret file.
