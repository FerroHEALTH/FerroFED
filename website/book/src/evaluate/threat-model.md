<!-- SPDX-FileCopyrightText: Cadasto B.V. -->
<!-- SPDX-License-Identifier: BUSL-1.1 -->

# Threat model

This page names what a FerroFED gateway protects, the trust boundaries it
sits on, who can attack each boundary and from where, and what stops them.
Each mitigation names the setting, the check or the test that provides it.
Each risk the gateway does not close is named too, with the issue that
tracks it or the control your deployment has to supply. The
[hardening guide](../operate/hardening.md) turns this page into a checklist.

The method is STRIDE per boundary: spoofing, tampering, repudiation,
information disclosure, denial of service and elevation of privilege. The
specification's own security model is §13: every client is authenticated
(§13.1, N25), the gateway authenticates to every node and tells it who asks
(N24), each node makes its own access and consent decision (§13.2, N26, N27),
and no directly identifying patient identifier reaches a node (§5.4.1, N33).
§13.4 leaves five decisions to each deployment, which
[The §13.4 deployment decisions](../operate/deployment-decisions.md) answers
for the gateway. No specification governs the rest of this page: our own
design.

## Assets

| Asset | Why it matters |
|---|---|
| The patient identifier | it names a person; it may reach the identity services and nothing else |
| Clinical data in transit | the answers a node releases and the writes a client sends |
| The caller's identity and token | the token admits its holder at the gateway; the identity is what each node audits and decides on |
| The onward credentials and the signing key | they make the gateway's requests acceptable to every node; the signing key vouches for every caller |
| Routing state | the resolution bindings, the `ehr_id` index and the `creating_system_id` routes decide which node a follow-up reaches; a wrong route sends a request to another patient's record |
| The audit records | the IHE audit trail and the access records name patients and callers, and are evidence after the fact |
| The configuration and the registry | they decide whom the gateway trusts and where it sends data |
| Availability | one federated query becomes a request to every member, so the gateway's load is every CDR's load |

## Trust boundaries

```mermaid
flowchart LR
    client["Client application"] -->|"B1"| proxy["Reverse proxy, TLS"]
    proxy -->|"B1, HTTP"| gw["FerroFED gateway"]
    browser["Operator's browser"] -->|"B4"| console["Operator console"]
    console -->|"B4, operator token"| proxy
    gw -->|"B2"| node["Member CDRs and<br/>their token endpoints"]
    gw -->|"B3"| idsvc["PIX Manager, PDQm, XCPD,<br/>NVI, Mitz, mCSD"]
    pmir["PMIR Registry"] -->|"B3, feed token"| proxy
    gw -->|"B7"| issuers["Callers' issuers:<br/>key sets, introspection"]
    scraper["Prometheus, operator"] -->|"B5"| admin["Admin listener"]
    admin --- gw
    gw -->|"B6"| sinks["Audit spool and repository,<br/>log, metrics, traces"]
    files["Configuration, registry,<br/>secret files"] -->|"B8"| gw
```

| Boundary | Between | What crosses it |
|---|---|---|
| B1 | a client and the gateway | the access token, the AQL with the patient identifier, write bodies, answers |
| B2 | the gateway and each member node | the node's `ehr_id`, the onward credential, the signed caller token, write bodies, answers |
| B3 | the gateway and the identity services | the patient identifier, the gateway's credentials, the identities in a PMIR feed message |
| B4 | the operator's browser, the console and the gateway | the operator's sign-in, the operator's token, query answers |
| B5 | a scraper or an operator and the admin listener | metrics; the stored-query distribution |
| B6 | the gateway and its audit and telemetry sinks | audit records that name patients and callers; log lines, metrics and spans that name neither |
| B7 | the gateway and the issuers it trusts | the key sets that decide which tokens are genuine |
| B8 | the host and the gateway | the configuration, the registry document, the credentials and the signing key |

## Attacker positions

| Position | Who |
|---|---|
| P1 | anyone who can reach the gateway's listener without a valid token |
| P2 | an authenticated caller that reaches for more than it was granted: another patient, another operation, the operator surface |
| P3 | someone on the network path of a hop: between the proxy and the gateway, the gateway and a node, the gateway and a service |
| P4 | a member node, or an identity service, that is compromised or misbehaves |
| P5 | an issuer that is compromised, or a party that can substitute an issuer's keys |
| P6 | someone with read access to the logs, metrics or traces |
| P7 | a workload in the same pod network or on the same host as the gateway |
| P8 | a website the operator visits while signed in to the console |
| P9 | an insider with access to the host, the volumes or the secrets |

## B1: client to gateway

| | Threat | From | Mitigation | Provided by |
|---|---|---|---|---|
| S | a request without a valid token, a token signed with `none` or an HMAC key, a token for another audience or from an untrusted issuer | P1 | every request to `{base}/v1/` and `OPTIONS {base}/` is verified before anything else is read: `at+jwt`, ES256, ES384, PS256 or RS256, a trusted `iss`, this gateway's `aud`, `exp` and `nbf` (RFC 9068, RFC 8725 §3.1, §3.2); there is no unauthenticated mode | `[auth]`, `[auth.issuer.<name>]`; `app/ferrofed-server/tests/it/auth/token.rs` |
| S | a proxy header that claims a caller | P1, P3 | the edge mode takes a signed assertion verified like a token, never a header trusted for where it came from (RFC 7239 §8.1) | `trust.mode = "edge"`, `[trust.edge]`; `app/ferrofed-server/tests/it/auth/edge.rs` |
| E | a caller reads another patient, or an operation its scopes do not cover | P2 | SMART on openEHR scopes per route; `system/aql-*` only for `backend_clients`; a `patient/` grant admits nothing unless its issuer is bound to one member, and then only that patient's `{node, ehr_id}` pairs; purpose of use required | [Scopes per route](../operate/authentication.md#scopes-per-route), [Patient grants](../operate/patient-grants.md); `app/ferrofed-server/tests/it/auth/scope.rs`, `patient.rs`, `other_patient.rs`, `purpose.rs` |
| E | a caller that may only create sends a `CONTRIBUTION` that changes or deletes | P2 | the gateway asks for `c` of `composition-*` alone, whatever the `CONTRIBUTION` holds; FerroEHR asks for `u` and `d` itself from 6.0.0-rc19 on | **carried by the deployment:** members that ask for `u` and `d` themselves ([#2609](https://github.com/FerroHEALTH/FerroFED/issues/2609)) |
| S | a client application with no user, or a user authenticated below the level the deployment requires, reading patient data | P1 | a token `ferrohealth-smart` classifies as a system's, or that only `system/` scopes cover, reaches no patient data whatever it names; an issuer's `[auth.issuer.<name>.assurance]` refuses a token below its least level (Regulation (EU) 2025/327 Annex II 3.1; RFC 9470 §3) | [Professionals and assurance](../operate/authentication.md#professionals-and-assurance); `app/ferrofed-server/tests/it/auth/professional.rs` |
| E | the ADMIN API, or the operator surface without the operator scope | P2 | the ADMIN API is refused to every caller; the operator routes need `auth.product_scope` as one whole scope token | `auth.product_scope`; `app/ferrofed-server/tests/it/operator.rs` |
| T | an AQL query that smuggles the patient identifier, a second patient, or text around the subject | P2 | the query is parsed and the node query is printed from the rewritten syntax tree; a subject the rewrite cannot consume exactly is `400` before any dispatch (§5.4.3) | [Where the patient identifier stops](../how-it-works/identifier-hygiene.md); `app/ferrofed-server/tests/it/hygiene.rs` |
| T | an undeclared header or query parameter, or a declared value of the wrong kind, forwarded to a node | P2 | a routed request carries only what its ITS-REST operation declares; `Accept`, `Content-Type` and `Prefer` are composed by the gateway; a value of the wrong kind is `400` with nothing sent | [Declared values](../operate/node-requests.md#declared-values); `app/ferrofed-server/tests/it/declared.rs` |
| R | a caller denies a request | P2 | the gateway records each query, read and write that reached a node with the verified caller and its request id, before the answer leaves; the request id travels to every node with the signed caller token, and each node audits who asked (N24) | [The access log](../operate/access-log.md), [Verifying it at the node](../operate/caller-token.md#verifying-it-at-the-node); `app/ferrofed-server/tests/it/access/`, `conveyance.rs` |
| I | the patient identifier in a response, an error or a refusal | P1, P2 | errors name the position of the offending part, never the value; a node's error quoted in `meta.federation` has each consumed value masked | `app/ferrofed-server/tests/it/errors.rs`, `facade/query.rs`; `app/ferrofed-engine/tests/it/dispatch/` |
| D | a flood of requests, a large body, a slow request | P1, P2 | a concurrency limit refused before the caller is verified; a per-caller rate; a body limit (`413`) and a request timeout (`503`, or `408` for a body that has not arrived) | `server.max_concurrent_requests`, `[server.caller_rate]`, `server.body_limit`, `server.request_timeout`; `app/ferrofed-server/tests/it/overload.rs` |
| I | the token or the patient identifier read on the hop between the proxy and the gateway | P3 | the listener speaks plain HTTP by default: keep that hop inside one host or pod, protect it with a mesh, or set `[server.tls]` with a `client_ca_file` that admits the proxy alone | [TLS on the listeners](../operate/listener-tls.md#tls-on-the-listeners); `app/ferrofed-server/tests/it/listener_tls/` |

The health family, `GET {base}/` and `GET {base}/.well-known/jwks.json` are
open by design, and none of them names a member. `GET {base}/` names the
product version; restrict it at the proxy if your network should not learn
it. The dependency report, which names every member endpoint id and its last
observed state, is served only to an operator, at
`GET {base}/operator/dependencies` behind the operator scope.

## B2: gateway to member node

| | Threat | From | Mitigation | Provided by |
|---|---|---|---|---|
| I | the patient identifier reaches a node in the query, the path, the query string, a header or the caller claims | P4 | the rewrite strips or refuses the subject; the outbound gate re-reads every finished request, the caller claims included, and stops one that carries a consumed value (§5.4.1, N33, CP-2, CP-26, CP-38) | `app/ferrofed-engine/tests/it/gate.rs`; the adversarial track 10, `app/ferrofed-server/tests/it/track10/` |
| S | a node replays the caller's token at another node | P4 | the caller's token is never forwarded; each node gets its own onward credential and a caller token signed for its endpoint id alone, valid 60 seconds | [What a node is told about the caller](../operate/caller-token.md); `app/ferrofed-server/tests/it/auth/token.rs` |
| S | someone obtains an onward token and replays it at its node | P3, P4 | onward tokens can be bound to the gateway's key with DPoP, or the connection to a client certificate with RFC 8705 | `[credentials."<id>"] … dpop_key_file`, `tls.client_identity_file`; `app/ferrofed-engine/tests/it/dpop/`, `mtls.rs` |
| I | a credential sent to a node in cleartext | P3 | outside the development profile, a node URL that receives a credential must be `https`, refused at start and on reload | [What must travel encrypted](../operate/service-endpoints.md#what-must-travel-encrypted); `app/ferrofed-server/tests/it/transport/` |
| T | two nodes claim one `ehr_id`, or a node claims another's `creating_system_id` | P4 | a follow-up on a collided `ehr_id` is `409` and an integrity incident; a conflicting learned route is withdrawn (§12.5.2, §12b.2, N21, N42) | `app/ferrofed-server/tests/it/ehr_id_collision.rs`; `FerroFEDIntegrityIncident` |
| E | a node releases more than the caller may see | P4 | each node gets the caller's scopes and purposes of use and decides what to release (§13.2, N26, N27) | the node's own enforcement |
| D | a slow or failing node holds the gateway | P4 | per-node and overall budgets; at most `max_in_flight_per_node` requests to one member at once; a silent member is named in the answer and fails it under the all-or-nothing default (§11) | `federation.per_node_timeout`, `overall_timeout`, `max_in_flight_per_node`; `app/ferrofed-server/tests/it/timeouts.rs`, `overload.rs` |
| D | a node answers without end, or with a body too large to hold, so the gateway buffers it on every request | P4 | the gateway reads at most `max_node_answer_size` of one answer from a node or its token endpoint and drops the rest unread; the member is `node-error`, named in the answer, and fails it `424` under the all-or-nothing default (§11.1, §11.4) | `federation.max_node_answer_size`; `app/ferrofed-server/tests/it/overload.rs`, `app/ferrofed-server/src/onward.rs` |

## B3: gateway to the identity services

| | Threat | From | Mitigation | Provided by |
|---|---|---|---|---|
| I | the patient identifier read in transit | P3 | the URL of every PIX Manager, PDQm Supplier, XCPD gateway and NVI must be `https` outside development; optional mutual TLS | [What must travel encrypted](../operate/service-endpoints.md#what-must-travel-encrypted), [Mutual TLS to the identity services](../operate/service-endpoints.md#mutual-tls-to-the-identity-services) |
| T | a wrong or forged cross-reference routes a query to another patient's EHR | P4 | none in the gateway beyond the transport: the identity service is trusted for its links | **carried by the deployment:** the service's own controls; record the trust in your [§13.4 decisions](../operate/deployment-decisions.md#5-what-the-technique-does-not-cover) |
| S | a forged ITI-93 message drops bindings | P1 | the feed route takes only a client-credentials token of a client `pmir.feed_clients` names; a message without one is `401`, one of another client or of a person `403`, and neither changes anything | `pmir.feed_clients`, `[auth.issuer.<name>]`; `app/ferrofed-server/tests/it/pmir/feed.rs` |
| T | a stale binding after a merge at the identity source | P4 | each binding lives `binding_ttl` after the last resolution that returned it; `[pmir]` drops the stale ones as the change arrives, on the replica that receives it | `federation.binding_ttl`, `[pmir]` |
| D | an identity service that does not answer | P4 | budgets per exchange; a resolution that fails is never a pass: under the all-or-nothing default the query fails `424` | `[pixm]`, `[pdqm.endpoint] timeout`, `[federation.localization] on_failure` |
| R | a transaction with no audit record | P9 | every record is on disk before the transaction's answer is used; a record that cannot be stored fails the transaction closed | [The spool and the failure policy](../operate/audit.md#the-spool-and-the-failure-policy); `app/ferrofed-server/tests/it/feed_audit/`, `audit_repository.rs` |

## B4: the operator console

| | Threat | From | Mitigation | Provided by |
|---|---|---|---|---|
| S | a forged sign-in, a replayed ID Token | P8 | authorization code with PKCE and a `nonce`; the ID Token verified against the provider's key set, issuer, audience and expiry | [The operator console](../operate/operator-console.md); `app/ferrofed-console/tests/it/sign_in.rs` |
| T | another site signs the operator out or posts a form as the operator | P8 | every unsafe request comes from the console's own origin by `Sec-Fetch-Site` or carries the session's CSRF token (Laravel for Rust's request forgery check); the cookies are `SameSite=Lax`; a sign-out is a `POST` | `app/ferrofed-console/tests/it/privacy.rs`, `app/ferrofed-console/tests/it/sign_in.rs` |
| I | a node's value runs as script in the console, or the page is framed | P4, P8 | React escapes every value it draws; a nonce CSP per response with `frame-ancestors 'none'`, `X-Frame-Options: SAMEORIGIN`, `nosniff`, `no-referrer` | `app/ferrofed-console/tests/it/privacy.rs` |
| I | the operator's token or an answer kept by the browser | P8, P9 | the token stays on the console's server; every answer is `no-store`; the page history is encrypted and cleared at sign-out; no page carries an `ehr_id` | `[session] secure_cookie`; `app/ferrofed-console/tests/it/privacy.rs`, `app/ferrofed-console/tests/it/overview.rs` |
| D | a flood of `GET /login` | P1 | pending sign-ins and sessions are separate, bounded pools | `max_sign_ins`, `max_sessions`; **carried by the deployment:** a rate limit for `/login` at the edge |

The console sends no `Strict-Transport-Security`; set it at the proxy in
front of it.

## B5: the admin listener

| | Threat | From | Mitigation | Provided by |
|---|---|---|---|---|
| E | a remote peer runs a write action, such as the stored-query distribution | P7 | every write action needs a token that client authentication verifies and that carries `auth.product_scope`; the listener is off unless `[metrics] listen` is set, on loopback unless `allow_remote = true`, and never under the base path; the operator console calls it from its own server, on an internal address, with the signed-in operator's own token, and the browser never reaches it | `[metrics]`, `auth.product_scope`, the console's `[admin]`; `app/ferrofed-server/tests/it/admin_peer.rs`, `app/ferrofed-console/tests/it/admin.rs` |
| S | a local process on the host or in the pod runs a write action | P7, P9 | the same token is needed from a loopback peer; only `profile = "development"` admits a loopback peer without one | `profile`; `app/ferrofed-server/tests/it/admin_peer.rs` |
| R | an operator denies running a write action | P7 | each admitted write action is logged under `ferrofed::security` before it has any effect (`admin-write-admitted`, counted) and when it ends with its outcome (`admin-write-finished`, `abandoned` when it never answered), with the operator's issuer and subject, the action and the time; no log filter quiets the target | `app/ferrofed-server/tests/it/admin_record.rs`, `stored_redistribution.rs`, `node_times.rs`; **carried by the deployment:** keeping the security log |
| I | anyone who reaches the port reads the metrics | P7 | no label carries a request value; off loopback the gateway refuses to start outside development unless a scrape client's client-credentials token or a client CA authenticate the scrape; the Kubernetes package opens the port to Prometheus and the console alone | `[metrics] scrape_clients`, `[auth.issuer.<name>]`, `[metrics.tls] client_ca_file`; `app/ferrofed-server/tests/it/metrics/hygiene.rs`, `config/admin.rs`; `deploy/kubernetes/networkpolicy.yaml` |

## B6: audit and telemetry sinks

| | Threat | From | Mitigation | Provided by |
|---|---|---|---|---|
| I | a patient identifier or a caller in a log line, a metric or a span | P6 | the request log carries no body, AQL text, header value or path; labels come from closed sets; spans carry route templates, ids and counts; the trace id is the gateway's own | `app/ferrofed-server/tests/it/request_log.rs`, `metrics/hygiene.rs`, `traces/`; `track10` asserts the logs clean |
| I | the audit spool read on disk | P9 | the spool is `0700` with files `0600`, and the gateway refuses to start when it is open to other users | `app/ferrofed-server/tests/it/audit_repository.rs`; **carried by the deployment:** an encrypted volume |
| T, R | audit records lost with a spool | P9 | records are delivered in order from disk; a lost spool loses them for good, and `audit_feed` or `audit_repository` reads `degraded` while records wait | [Losing a spool](../operate/container.md#losing-a-spool); **carried by the deployment:** durable storage per replica |
| I | metrics or spans pushed in cleartext | P3 | an `https://` collector is reached over TLS with the platform's roots, and the `trust_roots_file` and `client_identity_file` of `[telemetry.otlp]` add private trust roots and a client identity for mutual TLS; an `http://` collector is plain gRPC, so run it beside the gateway; a credential in an `http://` URL is refused outside development | `app/ferrofed-server/tests/it/traces/tls.rs` (`a_span_reaches_a_mutual_tls_collector_only_with_the_identity_and_the_roots`); **carried by the deployment:** an `https://` collector for one off the host ([Tracing](../operate/tracing.md#a-remote-collector-over-tls)) |
| R | no record of which caller read which EHR | P2 | every federated query, stored-query execution, routed read and routed write that reached a node is recorded with the verified caller, the patient, each `ehr_id` and each endpoint asked; the record is stored before the answer leaves, and an access whose record cannot be stored is `503 access-unrecorded` with none of the data; outside development a gateway with a registry refuses every `[audit] destination` but `repository`; the node audits the conveyed caller too (N24) | [The access log](../operate/access-log.md); `[audit]`, `[access_log]`; `app/ferrofed-server/tests/it/access/`, `feed_audit/config.rs` |

## B7: the callers' issuers

| | Threat | From | Mitigation | Provided by |
|---|---|---|---|---|
| S | a key set fetched in the clear and substituted | P3 | every issuer, the key set its metadata names, and every introspection endpoint is `https`, or `http` to loopback, under every profile | [What must travel encrypted](../operate/service-endpoints.md#what-must-travel-encrypted) |
| D | tokens naming unknown keys make the gateway flood the issuer | P1 | an unknown `kid` reads the set again at most once per `jwks_refresh_interval`; an unavailable key set is `503`, never a pass | `auth.issuer.<name>.jwks_refresh_interval`; `app/ferrofed-server/tests/it/auth/keys.rs` |
| S, E | an issuer compromised: any token it signs is admitted | P5 | none in the gateway: a trusted issuer is trusted for every caller it vouches for | **carried by the deployment:** a short trust list, per-issuer `backend_clients` and `demographic_clients`, `auth.product_scope` granted by your operators' issuer alone, and removing an issuer at once, which a reload applies without a restart ([Reloading the registry](../operate/registry.md#reloading-the-registry)) |

## B8: configuration and secrets

| | Threat | From | Mitigation | Provided by |
|---|---|---|---|---|
| I | a secret in a log, an error, the banner or a `Debug` print | P6 | secrets come from `_file` keys, are redacted in `Debug` and zeroised after reading; a refused configuration names the key, never the value | [Configuration](../operate/configuration.md); `app/ferrofed-server/tests/it/config/redaction.rs`, `config/secrets.rs`, `credentials.rs`, `banner.rs` |
| T | a configuration that weakens transport or resolves from a static table | P9 | the gateway keeps no patient table and refuses a `[dev]` table at load; the development profile alone admits cleartext credentials to loopback services, takes a restart to change, and prints a red notice; `config check` exits `78` on a refused file | `profile`; `app/ferrofed-server/tests/it/transport/` |
| S | the signing key leaks | P9 | the key is a file; rotation publishes the next key ahead of signing with it | `[signing] next_key_file`, `previous_key_file`; `app/ferrofed-server/tests/it/next_key.rs` |

## Risks the deployment carries

The gateway cannot close these on its own. Each needs a decision or a
control from you, or an issue that is open:

1. **The proxy-to-gateway hop is cleartext unless you set `[server.tls]`.**
   Bearer tokens and patient identifiers cross it. Keep it on one host or in
   one pod, put a mesh with mutual TLS on it, or serve TLS on the listener
   with a client CA that admits the proxy alone
   ([TLS on the listeners](../operate/listener-tls.md#tls-on-the-listeners)).
2. **The development profile opens the admin listener's write actions on
   loopback.** Under `profile = "development"` any process that reaches the
   listener's loopback address runs a write action without a credential.
   Never serve real requests in that profile
   ([Metrics](../operate/metrics.md#who-the-admin-listener-serves)).
3. **The access records live at your Audit Record Repository.** The
   gateway stores each record in the spool before it answers, and refuses
   an access it cannot record, but who may read the records and how long
   they are kept is the repository's; each record states the period its
   origins and categories call for. The records are reviewed there with
   ITI-81 ([Reading the log](../operate/access-log.md#reading-the-log)).
4. **Bearer replay.** An onward token or a caller token stolen at a node can
   be replayed at that node until it expires (§13.4). DPoP or mutual TLS
   narrows it for onward tokens; the caller token lives 60 seconds.
5. **A compromised issuer** is admitted for every caller it vouches for
   until you remove it from `[auth]` and reload
   ([Reloading the registry](../operate/registry.md#reloading-the-registry)).
6. **A node that ignores the conveyed caller** releases what its own
   credential allows. Admission is where you check that each node verifies
   the token ([Admitting a node](../operate/admission.md)).
7. **The identity service is trusted for its links.** A wrong link routes a
   query, or a bound patient grant, to another patient's EHR.
8. **Per-replica routing state.** A PMIR change reaches one replica, and the
   others route on a stale binding for up to `binding_ttl`
   ([Several replicas](../operate/identity.md#several-replicas)).
9. **The audit spool** names patients; its encryption at rest and its
   survival are the volume's.
10. **The console's session** ends when the operator's access token
    expires, and a refresh is
    [#643](https://github.com/FerroHEALTH/FerroFED/issues/643); its
    sign-in has no per-client rate limit of its own.
11. **Telemetry export** is plain gRPC to an `http://` collector; name
    an `https://` one for a collector off the host
    ([A remote collector over TLS](../operate/tracing.md#a-remote-collector-over-tls)).
12. **Egress.** The Kubernetes package's base leaves egress open so the
    gateway reaches its members and services wherever they are; its
    `egress` component restricts it to the destinations you list, which
    are yours to fill in ([Kubernetes](../operate/kubernetes.md)).
