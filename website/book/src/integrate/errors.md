<!-- SPDX-FileCopyrightText: Cadasto B.V. -->
<!-- SPDX-License-Identifier: BUSL-1.1 -->

# Errors and status codes

When FerroFED fails a request, the HTTP status follows the table of §11.2 of
the Federation Tier specification, and the body names a stable code your
client can branch on. This page lists every code.

The codes are API. A code is only ever added: it is never renamed, never
removed and never moved to another status, so a client written against this
page keeps working across releases. A test holds this page to the gateway's
own table, so a code the gateway answers is always listed here.

## The error body

A failure the gateway reports on its own behalf answers with an RFC 9457
problem details document, `application/problem+json`
([RFC 9457](https://www.rfc-editor.org/rfc/rfc9457)), with the status of the
code tables below:

- `type`: the problem type, this page with the code as its fragment, such as
  `https://ferrofed.eu/docs/integrate/errors.html#offset-unsupported`. Each
  code row below carries that anchor.
- `title`: the code's fixed summary. Its wording can change between
  releases, so do not parse it.
- `status`: the HTTP status, the same as the response's.
- `detail`: a sentence for a person about this occurrence. Do not parse it
  either.
- `instance`: the request id as a `urn:uuid:` URI, when the request id is a
  UUID.
- `code`: the stable code, from the tables below. Branch on this member or
  on `type`.
- `request_id`: the request id, the value of the `X-Request-Id` response
  header. It is your own `X-Request-Id` when you sent one, and otherwise the
  gateway's own id, the one its log and every node record. Your own id never
  leaves the gateway: no node receives it and the log does not record it,
  because the gateway cannot tell whether free text names a patient (§5.4.1,
  N33). To name a request the operator can find by its id, send none. A
  `500 internal` for a request whose handler failed, a `503 overloaded`
  and a `429 rate-limited` always name the gateway's own id here, while the
  header still echoes yours.

```json
{
  "type": "https://ferrofed.eu/docs/integrate/errors.html#offset-unsupported",
  "title": "the query is refused",
  "status": 400,
  "detail": "offset-based paging is not supported across a fan-out (§11.6.2, N39)",
  "instance": "urn:uuid:6f1c0b9e-3d1a-4c55-9a43-0d8f1f2b7c11",
  "code": "offset-unsupported",
  "request_id": "6f1c0b9e-3d1a-4c55-9a43-0d8f1f2b7c11"
}
```

Under the
FHIR face (`[fhir]`) every error stays a FHIR `OperationOutcome`.

No error body quotes your request: not the AQL text, not the value of a
query parameter, not a header value and not the path. A message about part of
the query points at it by byte range (`bytes 52..77`), and a message about a
query parameter names the parameter and never its value (§5.4.3). This holds
for every answer in the code tables below. A `targeting-conflict` message
names the node sets your request selected, as §8.4.1 requires, by the
registry's own endpoint identifiers, which are membership information and
carry no patient data (§7a.2). A failed fan-out answers a result
set instead, which echoes your own query as `q`, as every result set does
(N17).

## A failed fan-out

Under the default all-or-nothing strategy, a query fails when a node it asked
did not answer or answered with an error (§11.4, N37). That answer is not an
error body. It is the federated `RESULT_SET` with your `q`, your `columns`
and no rows (N17), and its `meta.federation` carries `complete: false` and
every node with its status (§11.1, §11.4):

| Status | When | The cause, in `meta.federation.endpoints[]` |
|---|---|---|
| 504 | a node did not answer in time, or could not be reached | `time-out` or `offline`, with the node's `error` |
| 424 | a node answered with an error, or with a result the gateway cannot use (under `version-identity`, a version uid that is not an `OBJECT_VERSION_ID`) | `node-error`, with the node's own failure in `error` |
| 424 | the cross-reference service could not answer for a member | `not-resolved`, with the service's failure in `error` |

A node the gateway already sends as many requests as
`federation.max_in_flight_per_node` allows is `time-out` too: your request
waited for a slot until its per-node deadline and was never sent, and the
node's `error` says so (§11.5, N38; [Overload protection](../operate/overload.md)).
When both a 504 and a 424 cause occur, the answer is `504` (§11.4). With
`openEHR-federation-completeness: partial` on a gateway that offers it, the
same causes answer `200` with the rows of the nodes that did answer, and the
failed nodes reported the same way.

Two statuses are answers and never fail a query: `not-resolved` (the patient
is not known at that node) and `consent-denied` (a consent pre-filter dropped the
node, or the node refused with a code the registry lists for it; see
[Consent](../operate/consent.md)). A query where no node knows
the patient answers `200` with no rows (§11.3). A deployment that declares
`federation.consent.disclose: false` in `OPTIONS {base}/` reports a node the
pre-filter dropped as `not-resolved`, with the same `error` as a node that
does not know the patient, so there a `not-resolved` node may be one the
patient restricted ([Withholding consent exclusions](../operate/consent-exclusions.md)).

## A node's own answer

On a route the gateway forwards to one node, the node's status and body pass
through as the node sent them: a node's `404` is the node's `404`, and a
node's `500` is the node's `500` (§11.2). Those answers carry no FerroFED
code, because the body is the node's. The single-node routes are the EHR
resources under a path `ehr_id`, `{base}/v1/ehr/{ehr_id}` and below it
(§7a.1), `POST {base}/v1/ehr`, the creation of an EHR (§12.4),
`GET {base}/v1/ehr?subject_id=…&subject_namespace=…`, the read of an EHR by
subject, which the gateway sends as `GET {base}/v1/ehr/{ehr_id}` to the one
member that resolves the subject, and every
request under `{base}/v1/definition/` the stored-query registry does not
answer itself (§12.6). A template-missing
validation failure a node reports is that node's error and passes through
unmasked (§12.6). A request under `{base}/v1/demographic/` answers `501`
unless the deployment declared its endpoint; then it is routed there, with
or without a header naming it, and is `targeting-conflict` when a header
names another endpoint (§7a.1, §12.6, N32). Every other ITS-REST path except the federated query and,
where the registry is offered, a stored query run by name answers `501` with
the code `not-implemented`. On a request routed by its target alone (a new
EHR or a definition request), a malformed declared
value is refused before the missing target is: `parameter-value-invalid`, or
the `406` or `415`, comes before `target-required`.

Three answers on a routed request are the gateway's, because the node gave
none of its own to pass on: `node-timeout` and `node-unreachable` (`504`),
and `node-refused` (`424`) when the node refused the gateway's onward
credentials with a `401`. That `401` is about the gateway's credentials, not
yours, so it is never passed to you as a challenge. Every answer to a routed
request, these three included, names the acting endpoint in
`openEHR-federation-endpoint` and its node's `system_id` in
`openEHR-federation-system-id` (N31, §9.6).

Inside a fan-out, a node's `404` or `500` is not passed through. The node is
reported `node-error`, and the query fails with `424`, or, under `partial`,
the node is reported and the query succeeds.

## A fan-out template upload

Where the deployment offers fan-out template upload, an upload naming `*` or
several endpoints is answered per node, and no node's body passes through
(§12.6, N43). The body is `meta.federation` alone, one `endpoints[]` entry per
registry member, as in a federated result set (§9.5):

| Status | When |
|---|---|
| 200 | every member the request named accepted the template, so `complete` is `true` |
| 207 | some members accepted and others failed: `complete` is `false`, each failed member is `node-error`, `time-out` or `offline` with its `error`, and the members that accepted keep the template (§12.6) |
| 424 | no member accepted, and every one answered with a failure (`node-error`, the node's HTTP status in `error`) |
| 504 | no member accepted, and at least one timed out or could not be reached (§11.2) |

The provenance headers name only the members that accepted (§7a.3).

## A distributed stored query

Where the deployment distributes stored-query definitions, a `PUT` naming
members is answered on the statuses of the table above, and the definition is
stored at the registry first whatever they are (§12.7, N44). The body is the
registry's `StoredQuery` with `meta.federation` beside it, so even a `424` or
a `504` names the definition the registry holds.

A `GET` of a version naming members reports drift: `200` when every named
member's copy matches, and `207` otherwise. A member whose copy differs, or
that holds none, is `node-error` with an `error` object whose `code` is
`definition-differs` or `definition-missing`. §11.1 has no status for drift,
and its set is closed, so the code says which.

## Gateway codes

| Code | Status | When |
|---|---|---|
| <a id="body-invalid"></a>`body-invalid` | 400 | The request body is not the ITS-REST request the route takes, for example an `AdhocQueryExecute` without a string `q`. On a `GET` form of query execution, and on a stored-query `PUT`, it answers a query string the ITS-REST decoder refuses: a required parameter absent, a parameter given twice, a value that is not of its declared type, or a pair that does not percent-decode to UTF-8 text. |
| <a id="completeness-invalid"></a>`completeness-invalid` | 400 | The `openEHR-federation-completeness` header is repeated, or carries neither `all` nor `partial` (§11.4). |
| <a id="partial-unsupported"></a>`partial-unsupported` | 400 | The request asks for `partial`, and this gateway does not offer best-effort (§11.4, N37). |
| <a id="dedup-invalid"></a>`dedup-invalid` | 400 | The `openEHR-federation-dedup` header is repeated, or names neither `none` nor `version-identity` (§10, §7a.2). |
| <a id="parameter-invalid"></a>`parameter-invalid` | 400 | A query parameter is `null`, an array, an object, or an integer outside 64 bits. |
| <a id="patient-invalid"></a>`patient-invalid` | 400 | The query's patient identifier or namespace cannot form a patient reference (§5.2). It also answers `GET {base}/v1/ehr` when `subject_id` or `subject_namespace` is absent, empty or given more than once (ITS-REST 1.1.0 declares both required). |
| <a id="no-destination"></a>`no-destination` | 404 | The request can be routed to no destination at all: node selection left no registry member in scope, or the `ORGANISATION` directive or the `openEHR-federation-organisation` header names only organisations that manage no endpoint (§11.2, §11.3). It also answers a read of an EHR resource that nothing routes, and a query scoped to one `ehr_id`, when every member the ask-all probe asked answered `404` (§12.5.1), and `GET {base}/v1/ehr` when no member, or not the member the `openEHR-federation-endpoint` header names, holds an EHR for the subject (a deployment that withholds consent exclusions answers `subject-unavailable` there instead). That is the operation's own `404` for a subject with no EHR: it reads one EHR resource, so the `200` with no rows of §11.3, which answers a query, does not apply (ITS-REST 1.1.0, §11.2). |
| <a id="ehr-id-collision"></a>`ehr-id-collision` | 409 | The `ehr_id` is claimed by more than one node: your session's resolution bindings or the gateway's `ehr_id` index hold it at two members or more, or the ask-all probe of a read, or of a query scoped to that `ehr_id`, found it at two members or more. The message lists the claiming endpoints. The gateway never chooses between them and sends the request, a read or a write, to neither; name the node in the `openEHR-federation-endpoint` header to address one of them (§12.5.1, §12.5.2, N41, N42). |
| <a id="controlling-system-unreachable"></a>`controlling-system-unreachable` | 409 | A versioned write (an update of a composition, `EHR_STATUS` or directory, a delete, or a `CONTRIBUTION` amending versions) amends a version its path `ehr_id`'s node did not create: the registry routes that preceding version's `creating_system_id` to another member, or to none. The write goes to its controlling CDR alone, and the path `ehr_id` belongs to the other node, so the gateway sends it to no node, the controlling node included, whether that node is up or down. A write against a row that de-duplication kept is held to the same rule. The message names the controlling system: the version's `creating_system_id` as the registry spells it, the controlling node, and its endpoint. For a system the registry does not know, it names the version's `creating_system_id` as your request spells it, says the controlling system is outside the federation, and points at where your request names the version (`If-Match`, the path, or a `CONTRIBUTION` version by position); it quotes no other part of your request (§10.3, §12.2, §12.4, §12a.1, N23, N36). |
| <a id="internal"></a>`internal` | 500 | The gateway failed on its own side. The operator's log records the failure under the gateway's request id. |
| <a id="not-found"></a>`not-found` | 404 | The path is outside every surface the gateway serves. |
| <a id="not-implemented"></a>`not-implemented` | 501 | The request addresses a part of the ITS-REST API the gateway does not serve (§7a.1, N32). That is: every path under `{base}/v1/`, and `OPTIONS {base}/`, when no registry is configured; the DEMOGRAPHIC API under `{base}/v1/demographic/`, unless the deployment declares the one endpoint that serves it; running a stored query, `GET` or `POST {base}/v1/query/{name}`, where the stored-query registry is not offered; a path under `{base}/v1/` that ITS-REST does not define, or a method ITS-REST does not declare for its path; and `OPTIONS` on a path the gateway does not serve. No node is asked. |
| <a id="endpoint-unknown"></a>`endpoint-unknown` | 400 | The `FROM ENDPOINT` directive or the `openEHR-federation-endpoint` header names an identifier that is not an endpoint of the registry, or the header names no identifier at all (§8.4.1, N19). This holds on every request the header applies to: a query, and a request routed to one node. The message names the directive or the header, points at the identifier by its place in the list, and never quotes it. |
| <a id="organisation-unknown"></a>`organisation-unknown` | 400 | The `ORGANISATION` directive or the `openEHR-federation-organisation` header names an identifier that is not an organisation of the registry, or the header names no identifier at all (§8.1, §8.4.1, N20). The message points at the identifier by its place in the list and never quotes it. |
| <a id="target-required"></a>`target-required` | 400 | A write to an EHR resource names no node in `openEHR-federation-endpoint`, and neither a resolution binding of the session nor the gateway's `ehr_id` index names exactly one; the gateway never finds a write's destination by trial, so nothing is probed (§12.5.1, N41). The creation of an EHR, `POST {base}/v1/ehr` or `PUT {base}/v1/ehr/{ehr_id}`, always names its node in the header, because a new EHR has no owner for a binding or the index to name (§12.4, N23). So does every request under `{base}/v1/definition/` the stored-query registry does not answer: a template lives at the node it was sent to, and the gateway never picks one for you (§12.6, N43). |
| <a id="endpoint-several"></a>`endpoint-several` | 400 | A request routed to one node selects more than one endpoint through `openEHR-federation-endpoint` or `openEHR-federation-organisation` (§7a.1, §12.4). A definition request is never fanned out, so a `*` there is an unknown endpoint (`endpoint-unknown`) and two named endpoints are this error (§12.6, N43), except a template upload where fan-out template upload is offered ([above](#a-fan-out-template-upload)), and a stored-query `PUT` or version `GET` where definition fan-out is offered beside the registry ([above](#a-distributed-stored-query)); so is a DEMOGRAPHIC request naming two (§7a.1, N32). |
| <a id="query-parameter-refused"></a>`query-parameter-refused` | 400 | A request routed to one node carries a query parameter the ITS-REST operation it addresses does not declare, or `subject_id` or `subject_namespace` anywhere but on `GET {base}/v1/ehr`, where the gateway consumes both as resolution input. The gateway cannot tell an identifying value from any other, so it sends nothing; the message names the parameter by position, never by name or value (§5.4.1, N33). |
| <a id="node-timeout"></a>`node-timeout` | 504 | The node a request was routed to, or a member the ask-all probe asked, did not answer in time (§11.2, §11.5). A member that did not answer may hold the `ehr_id`, so the probe names no owner; the message names that member. |
| <a id="node-unreachable"></a>`node-unreachable` | 504 | The node a request was routed to, or a member the ask-all probe asked, could not be reached (§11.2). |
| <a id="node-refused"></a>`node-refused` | 424 | The node a request was routed to, or a member the ask-all probe asked, refused the gateway's onward credentials (§11.2). |
| <a id="targeting-conflict"></a>`targeting-conflict` | 400 | The request names its node set twice, and the two sets differ: the AQL directive and a targeting header, or the endpoint header and the organisation header. The gateway never merges them and never picks one (§8.4.1, N35). The message names both sets by the registry endpoints each selects; every identifier in it is one the registry already holds. Two mechanisms that select the same set are accepted. A DEMOGRAPHIC request whose header names an endpoint other than the one the deployment declared for that area is this error too, naming both (§7a.1, N32). |
| <a id="ehr-id-invalid"></a>`ehr-id-invalid` | 400 | The `ehr_id` in the request path, or the one `ehr_id` a query is scoped to (N29), is not an openEHR `HIER_OBJECT_ID`, so it names no EHR and the request is not routed (§12.5). The message never quotes the value. |
| <a id="node-error"></a>`node-error` | 424 | A member the ask-all probe asked answered with neither a success nor `404`, so whether it holds the `ehr_id` is unknown and the read is not served (§11.2, §12.5.1). The message names the member and its status. |
| <a id="probe-requires-uuid"></a>`probe-requires-uuid` | 400 | A read of an EHR resource, or a query scoped to one `ehr_id` (N29), that no targeting header, resolution binding or `ehr_id` index entry routes to one node has an `ehr_id` that is not a bare UUID: an ISO OID, an internet id, or a UUID with an extension. The gateway cannot tell such a value from a patient identifier, and the ask-all probe would send it to every member, so it asks no member anything (§5.4.1, N33, §12.5.1). Name the node in `openEHR-federation-endpoint`. The message never quotes the path. |
| <a id="query-name-invalid"></a>`query-name-invalid` | 400 | A stored query's name is not `[{namespace}::]{query-name}` over `a-z`, `A-Z`, `0-9`, `_`, `.` and `-`, or its query name is `aql`, which ITS-REST reserves. The message never quotes the name. |
| <a id="query-version-invalid"></a>`query-version-invalid` | 400 | A stored query's version is not `major.minor.patch` with no leading zeros, or, where a version is looked up, not a `{major}` or `{major}.{minor}` prefix either (ITS-REST, "Qualified query name"). |
| <a id="query-version-required"></a>`query-version-required` | retired | Not raised. A definition `PUT` at `{base}/v1/definition/query/{name}` with no version is stored at a new version the registry assigns ([Stored queries](stored-queries.md)). Until then it was a `400`. |
| <a id="query-type-unsupported"></a>`query-type-unsupported` | 400 | A definition's `query_type` is not `AQL`; the registry stores AQL only. |
| <a id="subject-literal"></a>`subject-literal` | 400 | A definition names its patient by a literal identifier. The registry would hold that identifier at rest, so it refuses the definition; name the patient through a `$parameter` and bind it in `query_parameters` when you invoke the query (§5.4.1, N33). |
| <a id="stored-query-held"></a>`stored-query-held` | 409 | The registry already holds a definition at this name and version. A stored version is immutable, so the second `PUT` is refused and the held text stands; store the change as a new version (§12.7, N44). A `PUT` with no version answers it too when other writers stored each version the registry assigned it first, eight times, or when the newest version's patch is the largest a version holds, so it has no next one; nothing is stored. |
| <a id="stored-query-unknown"></a>`stored-query-unknown` | 404 | The registry holds no stored query at this name, or none at the version or version prefix the path names. |
| <a id="preceding-version-invalid"></a>`preceding-version-invalid` | 400 | A versioned write names no single version it amends: `If-Match` is absent, repeated, a list, `*`, a weak tag or unquoted, or names no `OBJECT_VERSION_ID`; or the path of a composition `DELETE` is no `OBJECT_VERSION_ID`; or a `CONTRIBUTION` body is not one, in the representation its `Content-Type` selects (canonical JSON, or a canonical envelope whose `data` is FLAT or STRUCTURED), whose every `preceding_version_uid` is an `OBJECT_VERSION_ID`. Without that version the gateway cannot find the write's controlling CDR, so it sends nothing (ITS-REST 1.1.0 `If-Match` and `contribution_create`; §12.4, N23). |
| <a id="parameter-value-invalid"></a>`parameter-value-invalid` | 400 | A request routed to one node carries a value that is not what the ITS-REST operation declares for it: a path `version_uid` that is no `OBJECT_VERSION_ID`, a `versioned_object_uid` that is no UUID, a `version_at_time` that is no extended ISO 8601 date-time, or a `detail_level` outside its listed values. The gateway sends nothing; the message names the header, or the parameter by its position and declared name, and never quotes the value (§5.4.1, N33). |
| <a id="media-type-not-acceptable"></a>`media-type-not-acceptable` | 406 | The `Accept` header of a request routed to one node admits none of the media types the ITS-REST operation answers in, as a node would answer it (RFC 9110 §12.5.1). The message lists the media types the operation offers. |
| <a id="media-type-unsupported"></a>`media-type-unsupported` | 415 | The `Content-Type` header of a request routed to one node, or of a request the gateway answers itself (`POST {base}/v1/query/aql`, a stored query run by name, a stored-query definition `PUT`), is not one of the media types the ITS-REST operation takes, or carries a parameter other than `charset=utf-8` (RFC 9110 §8.3, §15.5.16); the gateway sends and stores nothing. A `CONTRIBUTION` in canonical XML is one, answered before it is routed: `contribution_create` takes its body in JSON alone (ITS-REST 1.1.0 EHR API). A body sent without a `Content-Type` is never refused: it is read as, or travels with, the first media type the operation lists. The message lists the media types the operation takes. |
| <a id="subject-several"></a>`subject-several` | 400 | The subject of `GET {base}/v1/ehr` resolves at more than one member, and no `openEHR-federation-endpoint` header names one of them. The gateway never chooses by where the patient resolved, so it sends the read to none; the message lists the endpoints and never the subject. Name the endpoint in the header to read that member's EHR (§8.4, §12.5.2, N41). |
| <a id="subject-records"></a>`subject-records` | 409 | The one member that holds the subject of `GET {base}/v1/ehr` holds more than one record of it, or one the PIX Manager states as `old`. The operation answers one EHR and nothing says which it is, so the gateway sends nothing; the message names the member and never the subject or an `ehr_id`. Query the subject to read every record in use, or read one EHR by its `ehr_id` ([Two records at one member](../operate/identity.md#two-records-of-a-patient-at-one-member)). |
| <a id="resolution-unavailable"></a>`resolution-unavailable` | 424 | The cross-reference service could not answer for a member while resolving the subject of `GET {base}/v1/ehr`, or no cross-reference service is configured. That member may hold the EHR, so the gateway answers neither its `404` nor another member's EHR; the message names the members and never the subject (§5.2, §11.2). |
| <a id="ehr-id-held"></a>`ehr-id-held` | 409 | `PUT {base}/v1/ehr/{ehr_id}` names one member in `openEHR-federation-endpoint` while your session's resolution bindings or the gateway's `ehr_id` index already place that `ehr_id` at another member. Creating it would put one `ehr_id` at two members, the collision of §12.5.2, so the gateway sends the create to no node. The message names the holding endpoints and the one you named, and never quotes the `ehr_id`. When the member you named is the one that holds it, the create is sent there and that node answers its own `409` (ITS-REST 1.1.0 `ehr_create_with_id`; §12.4, §12.5.2, N23, N42). |
| <a id="definition-endpoint-targeted"></a>`definition-endpoint-targeted` | 400 | A stored-query `PUT` names members to distribute the definition to, and its AQL carries a `FROM ENDPOINT` or `ORGANISATION` directive. The directive names members of the federation, which a node cannot run, so the gateway distributes nothing and stores nothing; store it without naming members and it runs federated (§12.7, §8.1, N44). |
| <a id="stored-query-fan-out-unsupported"></a>`stored-query-fan-out-unsupported` | 400 | A stored-query `PUT` or version `GET` at the registry carries `openEHR-federation-endpoint` or `openEHR-federation-organisation`, which asks for distribution to members or a per-member drift report, and the gateway offers neither (`definition.stored_query_fan_out` is `false`). The gateway stores and reads nothing, so a request for distribution is never answered as a plain one; send it without the header (§12.7, N44). |
| <a id="stored-query-read-only"></a>`stored-query-read-only` | 405 | A stored-query `PUT`, with or without a version, at a gateway whose registry is read-only: it loads its definitions from files when it starts, so nothing is stored. `Allow` names `GET, OPTIONS`, the methods the registry serves there, and `OPTIONS` on the path lists no `PUT`. Read or run a definition the registry holds; a new one is added by its operator ([stored-query backends](../operate/queries-and-areas.md#stored-queries)) (§12.7, N44). |
| <a id="stored-query-reserved"></a>`stored-query-reserved` | 409 | A stored-query `PUT` names a definition in the namespace `eu.ferrofed.eehrxf`, or one nested under it, in any letter case. The gateway reserves it for its own read-only queries, the patient summary's section queries, so nothing is stored at any version and the held text stands. Store the definition under a namespace of your own ([the reserved queries](stored-queries.md#the-gateways-own-queries)) (§12.7, N44). |
| <a id="consent-denied"></a>`consent-denied` | 403 | The consent pre-filter does not permit asking the members that might hold the subject of `GET {base}/v1/ehr`, and no other member holds an EHR for it. The gateway resolves and sends nothing there; the message names the denied endpoints and never the subject. A denied member may hold the EHR, so this is never the `404` of a subject with no EHR (N27a, §13.2.1; [Consent](../operate/consent.md)). A deployment that withholds consent exclusions never answers it. |
| <a id="subject-unavailable"></a>`subject-unavailable` | 404 | Only where the deployment withholds consent exclusions (`federation.consent.disclose: false`): no member the gateway may read holds the EHR. It answers `GET {base}/v1/ehr` for a subject no member knows, one only a member the consent pre-filter denied holds, and one whose holder refused on consent grounds; a request under `{base}/v1/ehr/`, the creation of an EHR or a DEMOGRAPHIC request that the node refuses on consent grounds or answers `404`, in place of the node's own answer; and an ask-all probe no member answers with the EHR, whether none holds it or the holder refused. It also answers every request of a national contact point outside the patient of its treatment relationship confirmation: a query or a read by subject for another patient, an `ehr_id` outside that patient's own pairs, a TRC patient no member holds and one every holder restricts, with nothing sent (eHDSI XCA Profile 8.0.1 §4.2.1, §4.2.2; [National contact point](national-contact-point.md#the-binding-on-the-its-rest-face)). One answer for all of them never shows that a restriction exists (Regulation (EU) 2025/327 Art 8). A `404` covers each, since HTTP defines it for a resource the server did not find or "is not willing to disclose" (RFC 9110 §15.5.5). The message names no endpoint and never the subject; a routed answer still names the endpoint it was routed to in its headers ([Withholding consent exclusions](../operate/consent-exclusions.md)). |
| <a id="localization-unavailable"></a>`localization-unavailable` | 424 | The localizer could not answer while localizing the subject of `GET {base}/v1/ehr`, or the patient of a request on the FHIR face, and the deployment fails closed (`federation.localization.on_failure = "closed"`), or, under any policy, the XCPD exchange could not be audited (ITI TF-2 §3.55.5.1). No member was asked. A member may hold the EHR, so this is never the `404` of a subject with no EHR; the message never names the subject (N4, §14.1; [Node selection](../operate/registry.md#node-selection)). |
| <a id="unauthenticated"></a>`unauthenticated` | 401 | The request carries no access token the gateway accepts: none, one in another scheme, or a token that does not verify. A token does not verify when it is no RFC 9068 access token (a claim missing, a type other than `at+jwt`), is signed with `none`, an HMAC or an algorithm its issuer does not allow, comes from an issuer the deployment does not trust, carries a signature that does not verify or a key its issuer does not publish, is past its `exp` or before its `nbf` beyond the clock skew, was issued for another audience, or is one the issuer's introspection endpoint calls inactive (§13.1, N25). Every such token gets one challenge, `error="invalid_token"` with no description, so the answer does not say which check failed (RFC 6750 §3.1, RFC 9068 §4); the security log names the check ([Client authentication](../operate/authentication.md)). No node is asked. On the admin listener it also answers a write action, such as the stored-query distribution, whose caller has no token that verifies, and a scrape of `GET /metrics` without a client-credentials token of a `metrics.scrape_clients` client where one is named ([Metrics](../operate/metrics.md#who-the-admin-listener-serves)). |
| <a id="credential-malformed"></a>`credential-malformed` | 400 | The request carries two `Authorization` fields, or one that is no credential at all, such as a `Bearer` with no token. The challenge names `error="invalid_request"` (RFC 6750 §3.1). No node is asked. |
| <a id="trc-missing"></a>`trc-missing` | 403 | A national contact point's request on the ITS-REST face reaches patient data, and its access token names no patient of a treatment relationship confirmation in `extensions.ihe_iua.person_id` (eHDSI SAML Profile 10.0.0 §4.3 makes the TRC's `subject-id` mandatory). No member and no identity service is asked. The FHIR face answers the same case with an `OperationOutcome` ([National contact point](national-contact-point.md#the-binding-on-the-its-rest-face)). |
| <a id="trc-unbound"></a>`trc-unbound` | 403 | A national contact point's request on the ITS-REST face names no patient or EHR its treatment relationship confirmation can bind: a query that names no patient and is scoped to no `ehr_id`, or reads beyond its one `EHR`; the creation of an EHR; or a DEMOGRAPHIC request (eHDSI XCA Profile 8.0.1 §4.2.1). Nothing is sent, and the request is logged as a `trc-patient-mismatch` security event ([National contact point](national-contact-point.md#the-binding-on-the-its-rest-face)). |
| <a id="audit-trail-unavailable"></a>`audit-trail-unavailable` | 424 | The operator surface could not search or read the Audit Record Repository the gateway reads its audit trail back from ([The trail on the operator surface](../operate/audit.md#the-trail-on-the-operator-surface)). Nothing was read; ask again once the repository answers. |
| <a id="scope-insufficient"></a>`scope-insufficient` | 403 | The token is valid, and no scope it grants covers the operation, or, on the DEMOGRAPHIC API, its client is not one the issuer's entry lists as a demographic client ([Client authentication](../operate/authentication.md#scopes-per-route)). No node is asked. On the admin listener it answers a write action whose token verifies and does not carry `auth.product_scope`, from any peer ([Metrics](../operate/metrics.md#who-the-admin-listener-serves)). |
| <a id="purpose-of-use-required"></a>`purpose-of-use-required` | 403 | The token is valid and its scopes cover the operation, and it declares no purpose of use, which the deployment requires (§13.4). No node is asked. |
| <a id="authentication-unavailable"></a>`authentication-unavailable` | 503 | The token's issuer cannot be asked: its key set cannot be fetched or read, or its introspection endpoint does not answer or answers with an error. The gateway cannot verify the caller, so it admits no one; ask again later (§13.1). No node is asked. |
| <a id="operation-refused"></a>`operation-refused` | 403 | The request addresses the ADMIN API under `{base}/v1/admin/`, which the gateway admits no caller to, whatever its token; nothing is verified and no node is asked. |
| <a id="patient-context-missing"></a>`patient-context-missing` | 403 | Only a `patient/` scope covers the operation, its issuer is bound to a member (`[trust.issuer.patient]`), and the token carries no `ehrId` claim, or one that is no `HIER_OBJECT_ID`. Without it there is no patient to confine the grant to (SMART on openEHR master07 §Context Selection; [Patient grants](../operate/patient-grants.md)). No node is asked. |
| <a id="patient-confinement"></a>`patient-confinement` | 403 | The token's `patient/` grant is confined to one patient, and the request reaches beyond that patient's own `{node, ehr_id}` pairs: a query for another patient, a query that names no patient, a query whose `FROM` reads a class beside its one scoped `EHR` (under `AND` or `OR`, a second `EHR`, an `EHR` under `NOT CONTAINS`), an `ehr_id` that is not the patient's at the member it would go to, a read by subject of another patient, the creation of an EHR or a definition request. A token whose resource scopes are all `patient/` is refused on the DEMOGRAPHIC API too, whether or not its issuer is bound and even when its client is a listed demographic client. The gateway sends nothing, never probes for the `ehr_id`, records no binding or index entry for another patient, asks no localizer, consent pre-filter or other member about another patient it resolves at the bound member, and the message names no `ehr_id` and no endpoint (§5.2, §12.5; [Patient grants](../operate/patient-grants.md)). |
| <a id="patient-context-unavailable"></a>`patient-context-unavailable` | 424 | The cross-reference service could not resolve the patient of the token's `patient/` grant, or the patient a national contact point's treatment relationship confirmation binds, at every member, places a grant's patient under another `ehr_id` at the member that issued the token, or no cross-reference service is configured. The request cannot be held to its patient, so the gateway sends nothing (§5.2, §11.2). |
| <a id="overloaded"></a>`overloaded` | 503 | The gateway is serving as many requests as `server.max_concurrent_requests` allows, so it refused this one before reading it: no authentication, no resolver and no node. `Retry-After` names the seconds to wait, `server.retry_after` (RFC 9110 §15.6.4, §10.2.3). The health family is never refused ([Overload protection](../operate/overload.md)). |
| <a id="rate-limited"></a>`rate-limited` | 429 | You sent more requests than `[server.caller_rate]` admits from one caller, counted per verified issuer and `client_id`, whatever address a request comes from. `Retry-After` names the whole seconds until your next request is admitted (RFC 6585 §4). No node is asked ([Overload protection](../operate/overload.md)). |
| <a id="access-unrecorded"></a>`access-unrecorded` | 503 | The request reached patient data at a node, and the gateway could not store the record of that access in its access log, so it withholds the answer (Regulation (EU) 2025/327 Annex II 3.2; [Audit](../operate/access-log.md)). A query or a read returned nothing to you. A write may have reached the node before the record failed, so read the resource before you write again. |
| <a id="natural-person-required"></a>`natural-person-required` | 401 | The request reaches patient data (a query, the EHR API or the DEMOGRAPHIC API), and the token names no natural person: its `sub` is its `client_id`, or only `system/` scopes cover the operation. Unless your deployment declares the issuer's client tokens as acting for a professional, and the token names that professional, a client token reaches no patient data (Regulation (EU) 2025/327 Annex II 3.1). The challenge carries `error="insufficient_user_authentication"` (RFC 9470 §3). No node is asked ([Professionals and assurance](../operate/authentication.md#professionals-and-assurance)). |
| <a id="contact-point-attributes-required"></a>`contact-point-attributes-required` | 403 | The token's issuer is a national contact point, and the token falls short of the MyHealth@EU contact-point profile `ferrohealth-smart` holds it to: it does not carry what a conforming eHDSI HP Identity Assertion and treatment relationship confirmation provide (eHDSI SAML Profile 10.0.0 §2.1, §2.3), its purpose of use is not `TREATMENT` or `EMERGENCY`, or it outlives an assertion's window. The answer quotes no value. No node is asked ([National contact points](../operate/contact-point-issuers.md#national-contact-points)). |
| <a id="emergency-limit-reached"></a>`emergency-limit-reached` | 403 | The token's issuer is declared a national contact point, the token declares an emergency purpose of use (`[[access_log.emergency_purpose]]`), and the health professional it relays reached the limit of emergency accesses in the window, five per 24 hours unless `[emergency]` tightens it. Too many attempts for an emergency access have been made, so the access is denied (eHDSI Section II Security Services 10.0.0 §2.5; NCPeH Architecture Specifications 10.0.0 §5.1.9). On the FHIR face the outcome names `ERROR_SEC_GENERIC`. The access record carries the emergency mark and the warning `EHDSI_WARNING_SEC_UNEXPECTED_NUMBER_OF_REQUESTS`. No node is asked ([The emergency access limit](national-contact-point.md#the-emergency-access-limit)). |
| <a id="emergency-uncounted"></a>`emergency-uncounted` | 503 | A national contact point's emergency access could not be counted against the professional's limit, because FerroFED's own store did not answer, so it is refused; ask again later. No node is asked ([FerroFED's own store](../operate/store.md)). |
| <a id="correlation-invalid"></a>`correlation-invalid` | 400 | The token's issuer is declared a national contact point, and the correlation header it declares is sent twice, empty, longer than 128 bytes, or with a byte outside visible ASCII. No node is asked ([National contact points](../operate/contact-point-issuers.md#national-contact-points)). |
| <a id="authentication-assurance-insufficient"></a>`authentication-assurance-insufficient` | 401 | The request reaches patient data, the token's issuer requires an authentication assurance level, and the token states none at that level or above it: the claim is missing, carries a value the deployment declares at no level, or carries a lower level. Authenticate again at the level the deployment requires. The challenge carries `error="insufficient_user_authentication"` (RFC 9470 §3). No node is asked ([Professionals and assurance](../operate/authentication.md#professionals-and-assurance)). |
| <a id="configuration-invalid"></a>`configuration-invalid` | 422 | Under `config.ui = "managed"`, a configuration revision saved, applied or restored on the admin listener is refused: its TOML does not read, it sets a key of the bootstrap core, it holds a secret inline where only a `_file` reference is kept, its reason is empty, `config check` would refuse the configuration it makes with the file's core, or the reload refused it. The message carries the error `ferrofed config check` reports, which names the key and never its value. Nothing is stored, and the running configuration stays ([Configuration revisions](../operate/configuration-revisions.md)). |
| <a id="revision-stale"></a>`revision-stale` | 409 | A save on the admin listener names a base that is not the newest revision, an apply names a revision a later one supersedes or the one already running, or a rollback names a running revision that is no longer running. Another operator or replica changed the revisions first, and nothing changed; read them again ([Configuration revisions](../operate/configuration-revisions.md)). |
| <a id="revision-unknown"></a>`revision-unknown` | 404 | A configuration revision route on the admin listener names a number the store holds no revision under ([Configuration revisions](../operate/configuration-revisions.md)). |
| <a id="rollback-unavailable"></a>`rollback-unavailable` | 409 | A rollback on the admin listener asks for the revision before the running one, and none ran before it ([Configuration revisions](../operate/configuration-revisions.md)). |
| <a id="resource-file-owned"></a>`resource-file-owned` | 409 | A change on the admin listener names a member the registry document provides, or a care services directory, or a stored-query version the read-only definition files provide. Only that source changes it, and nothing is saved ([Console-managed resources](../operate/configuration-revisions.md#console-managed-resources)). |
| <a id="resource-unknown"></a>`resource-unknown` | 404 | The removal of a member on the admin listener names a `node_id` the newest configuration revision holds no console member under ([Console-managed resources](../operate/configuration-revisions.md#console-managed-resources)). |
| <a id="approval-required"></a>`approval-required` | 409 | An apply on the admin listener names a configuration revision that changes a resource `config.approval` names, and no operator other than its author approved it. Nothing changes ([Second-operator approval](../operate/configuration-revisions.md#second-operator-approval)). |
| <a id="approval-own-revision"></a>`approval-own-revision` | 403 | The author of a configuration revision approves it on the admin listener; only another operator does ([Second-operator approval](../operate/configuration-revisions.md#second-operator-approval)). |
| <a id="approval-not-required"></a>`approval-not-required` | 409 | An approval on the admin listener names a configuration revision that changes no resource `config.approval` names ([Second-operator approval](../operate/configuration-revisions.md#second-operator-approval)). |
| <a id="operator-unverified"></a>`operator-unverified` | 403 | A confirmation or an approval on the admin listener comes from a caller the client authentication did not verify, such as a loopback peer under the development profile: each records the operator who gave it ([Commit-confirm](../operate/configuration-revisions.md#commit-confirm)). |
| <a id="confirmation-unavailable"></a>`confirmation-unavailable` | 409 | A confirmation on the admin listener names a configuration revision that does not run awaiting one, or whose deadline passed, so the gateway rolls it back ([Commit-confirm](../operate/configuration-revisions.md#commit-confirm)). |
| <a id="confirmation-pending"></a>`confirmation-pending` | 409 | An apply on the admin listener while the running configuration revision awaits its confirmation: confirm it or roll it back first ([Commit-confirm](../operate/configuration-revisions.md#commit-confirm)). |
| <a id="secret-store-unavailable"></a>`secret-store-unavailable` | 409 | A change on the admin listener sends a secret value while `config.secrets_dir` is unset, so the gateway writes no secret file; nothing is saved. Set the secret by a reference to a file ([Secrets are write-only](../operate/configuration-revisions.md#secrets-are-write-only)). |
| <a id="configuration-unmanaged"></a>`configuration-unmanaged` | 404 | `GET /admin/config` on the admin listener of a gateway whose configuration is not managed (`config.ui = "off"`): it serves no configuration revisions, and the file alone configures it ([Configuration revisions](../operate/configuration-revisions.md)). |

On the client listener the gateway answers `409` with six codes, and none
of them sends anything to a node:

- `ehr-id-collision`: two members claim one `ehr_id`, on a read or a write.
  The gateway also raises an integrity incident for the federation operator,
  because two nodes holding one `ehr_id` is a defect in the federation
  (§12.5.2, N42).
- `ehr-id-held`: a new EHR would take an `ehr_id` another member already
  holds. The refusal keeps the collision from arising, so it raises no
  integrity incident; the gateway logs a warning naming the endpoints
  (§12.4, §12.5.2).
- `controlling-system-unreachable`: a versioned write would be committed at
  a node other than its controlling CDR, which would fork the object (§10.3,
  N23).
- `subject-records`: the one member that holds a subject has more than one
  record of it, or a former one, and the read by subject answers one.
- `stored-query-held`: the registry already holds the stored query's name
  and version, and a stored version is immutable (§12.7, N44).
- `stored-query-reserved`: the stored query's namespace is the one the
  gateway reserves for its own read-only queries (§12.7, N44).

`subject-several` is a `400`, never a `409`: the subject of
`GET {base}/v1/ehr` resolving at more than one member is no integrity
defect, because a patient may have an EHR at several members, each under its
own `ehr_id`. The read by subject returns one EHR, so the gateway asks you to
name the member, as N41 has it when no one node is found (§12.5.2).

## Query refusals

The gateway refuses a query it cannot answer correctly before it sends
anything to a node (§5.4.1, §7.1, §11.6). Every refusal is a `400`.

| Code | Status | When |
|---|---|---|
| <a id="not-aql"></a>`not-aql` | 400 | The query is not AQL 1.1.0. |
| <a id="parameters"></a>`parameters` | 400 | The query parameters cannot be bound: one is used without a value, supplied but unused, supplied twice, or of a form its position cannot hold. |
| <a id="unreducible"></a>`unreducible` | 400 | The patient predicate cannot be reduced to one `ehr_id` scope per node: it sits under `OR` or `NOT`, is not an `=`, compares with a non-literal, or uses another subject path (§7.1, §5.4.3). |
| <a id="identifier-not-string"></a>`identifier-not-string` | 400 | The patient identifier or its namespace is compared with something other than a string. |
| <a id="second-subject"></a>`second-subject` | 400 | The query names two different patient identifiers (§7.1). |
| <a id="second-namespace"></a>`second-namespace` | 400 | The query names two different issuing namespaces for the patient (§5.2, §7.1). |
| <a id="empty-identifier"></a>`empty-identifier` | 400 | The patient identifier is empty (§5.2). |
| <a id="no-namespace"></a>`no-namespace` | 400 | The patient identifier carries no namespace, and the deployment configures no default (§5.2). |
| <a id="subject-projection"></a>`subject-projection` | 400 | A selected subject column is not one the gateway can fill in from the resolution input (N5, §7.1). |
| <a id="subject-without-predicate"></a>`subject-without-predicate` | 400 | The subject column is selected, and the query names no patient (N5). |
| <a id="subject-ordering"></a>`subject-ordering` | 400 | A subject path appears in `ORDER BY`, which would carry it to a node (§5.4.2). |
| <a id="identifier-elsewhere"></a>`identifier-elsewhere` | 400 | The patient identifier appears in another position of the query, where it would reach a node (§5.4.1, N33). |
| <a id="unfoldable-function"></a>`unfoldable-function` | 400 | A string function over a literal is compared with an identifier path and cannot be folded at the gateway (§5.4.1). |
| <a id="undirected-aggregate"></a>`undirected-aggregate` | 400 | An aggregate cannot be computed correctly across nodes; direct the query to one node, or select the rows and aggregate them (N14, §11.6.3). The function is not one the gateway declares decomposable. |
| <a id="indecomposable-aggregate"></a>`indecomposable-aggregate` | 400 | A declared decomposable aggregate cannot be recombined exactly in this query: it selects `DISTINCT`, uses `COUNT(DISTINCT …)`, selects a column that is not an aggregate beside it, or the request selects `openEHR-federation-dedup: version-identity`; direct the query to one node, or select the rows and aggregate them (N14, §11.6.3). |
| <a id="partial-aggregate"></a>`partial-aggregate` | 400 | The request asks for `partial`, and the query is an aggregate recombined across nodes, which is exactly correct only over every node (§11.6.3, §11.4). |
| <a id="undefined-function"></a>`undefined-function` | 400 | The query calls a function AQL 1.1.0 does not define, such as a product-specific `MEDIAN`, and would reach more than one node. The gateway cannot tell whether the function aggregates; direct the query to one node, or select the rows and compute it in the application (N14, §11.6.3). The functions AQL defines (`LENGTH`, `ROUND`, `NOW`, `TERMINOLOGY` and the rest) are sent to every node as written. |
| <a id="offset-unsupported"></a>`offset-unsupported` | 400 | Offset-based paging is not supported across a fan-out (§11.6.2, N39). |
| <a id="offset-page"></a>`offset-page` | 400 | The gateway computes an `OFFSET` page from `k + n` rows per node, and this page cannot be computed that way: `k + n` is past the configured bound, or the query has no `LIMIT` or no `ORDER BY` (§11.6.2, N39). |
| <a id="paging-conflict"></a>`paging-conflict` | retired | Not raised. The ITS-REST `offset` and `fetch` members compose with the query's `OFFSET` and `LIMIT` as a window over its result, so they can no longer disagree. Until then it was a `400` for a member that differed from its clause. |
| <a id="negative-paging"></a>`negative-paging` | 400 | An ITS-REST paging member, or a row count of the query, is negative. |
| <a id="top-backward"></a>`top-backward` | 400 | `TOP … BACKWARD` is not supported across a fan-out; write `ORDER BY … DESC LIMIT n`. |
| <a id="top-with-limit"></a>`top-with-limit` | 400 | The query uses the deprecated `TOP` together with a `LIMIT` clause, which AQL forbids; write `ORDER BY … LIMIT n`. |
| <a id="top-with-fetch"></a>`top-with-fetch` | 400 | The query uses `TOP` and the request carries the ITS-REST `fetch` member, which cannot be combined with it; write `ORDER BY … LIMIT n`, or send `fetch` alone. |
| <a id="order-not-selected"></a>`order-not-selected` | 400 | Under `DISTINCT`, an `ORDER BY` path is not also selected (N13). |
| <a id="unordered-distinct-cut"></a>`unordered-distinct-cut` | 400 | Under `DISTINCT` with `ORDER BY` and `LIMIT`, a selected function column reads a path that is not selected, or a value from outside the row (`NOW()` and the other clock functions, `TERMINOLOGY`). AQL orders a node only on paths, so a node cut at its `LIMIT` could keep different rows on each repeat (§11.6.1, AQL §ORDER BY). Select the paths the function reads, or drop the `LIMIT`. |
| <a id="node-set-undefined"></a>`node-set-undefined` | 400 | The query names no patient, and neither the directive nor a targeting header names endpoints, so no node set is defined (N4, §8). |
| <a id="endpoint-variable"></a>`endpoint-variable` | 400 | The variable of the `FROM ENDPOINT` directive is bound again in `FROM`, or used anywhere but as a selected column or an `ORDER BY` key: in `WHERE` or inside a function. A path through it reads an ENDPOINT attribute (§8.1, §9.3). |
| <a id="endpoint-attribute-unknown"></a>`endpoint-attribute-unknown` | 400 | A path through the `FROM ENDPOINT` variable selects no ENDPOINT attribute: the attributes are `p/id` or `p/endpoint_id`, `p/organisation` or `p/organization_id`, `p/system_id` and `p/url`, each with no predicate and nothing after it (§9.3). |
| <a id="endpoint-name-collision"></a>`endpoint-name-collision` | 400 | An ENDPOINT attribute column has the name of an EHR-derived column, so one name would denote two columns. Alias the attribute to a name no other column carries (N18, CP-35). |
| <a id="incomparable-distinct-key"></a>`incomparable-distinct-key` | 400 | Under `DISTINCT` with `ORDER BY` and `LIMIT`, a selected path names a value AQL defines no order for: a whole RM object (`SELECT DISTINCT c`), a data value that is not a `DV_ORDERED` (`c/name`, a `DV_TEXT`), the `DATA_VALUE` of an `ELEMENT`, a collection, or a path the RM does not resolve. AQL orders only primitives and `Ordered` types (AQL §ORDER BY), so a node cut at its `LIMIT` could keep different rows on each repeat (§11.6.1). Select a path to a primitive value, such as `c/name/value`, or drop the `LIMIT`. |
| <a id="incomparable-order-key"></a>`incomparable-order-key` | 400 | Outside `DISTINCT`, with `ORDER BY` and `LIMIT` (or `TOP`, the `fetch` member, or a bounded `OFFSET` page), an `ORDER BY` path names a value AQL defines no order for: a whole RM object (`ORDER BY c`), a data value that is not a `DV_ORDERED` (`c/name`, a `DV_TEXT`), the `DATA_VALUE` of an `ELEMENT`, a collection, or a path the RM does not resolve. AQL orders only primitives and `Ordered` types (AQL §ORDER BY), so the first rows of a node need not hold the federated first rows, which §11.6.1 shows only under a total order. Order on a path to a primitive value, such as `c/name/value`, or drop the `LIMIT`: without one, the gateway orders every row itself. |
| <a id="endpoint-order-dedup"></a>`endpoint-order-dedup` | 400 | Under version-identity dedup (`openEHR-federation-dedup: version-identity`) with a `LIMIT` (or `TOP`, the `fetch` member, or a bounded `OFFSET` page), an `ORDER BY` key reads an ENDPOINT attribute. The copies of one version at two endpoints differ on it, so a node's first rows need not hold its share of the federated first rows (§10.2, §11.6.1). Drop the key, the `LIMIT` or the dedup. |
| <a id="listless-organisation"></a>`listless-organisation` | 400 | The `ORGANISATION` directive carries no list (`FROM ORGANISATION o CONTAINS …`). Only `FROM ENDPOINT` may be written without one; to label each row with its organisation without choosing the nodes, write `FROM ENDPOINT p` and select `p/organisation` (§8.1, N10). |

## Other answers

Three answers come from the HTTP layer around the gateway and carry no code:
`503` when a request runs past the server's request timeout (RFC 9110
§15.6.4), `408` when its body has not arrived by then (RFC 9110 §15.5.9),
and `413` when the request body is over the configured size limit. The
timeout `503` carries no `overloaded` code. Each is an
`about:blank` problem (RFC 9457 §4.2.1), whose `title` is the status phrase,
with a fixed `detail` and the gateway's request id as `instance`.
