<!-- SPDX-FileCopyrightText: Cadasto B.V. -->
<!-- SPDX-License-Identifier: BUSL-1.1 -->

# Health probes

The gateway answers the health routes every FerroHEALTH product serves, from
the family's `ferrohealth-server`, under its
[base path](configuration.md#the-base-path), and the binary carries a
`healthcheck` command for a runtime that cannot send an HTTP request itself.
An operator reads the state of every member and service from the
[dependency report](#the-dependency-report). No specification governs
health probes: our own design.

## The routes

| Route | Answers | Use it as |
|---|---|---|
| `GET {base}/health/liveness` | `200` while the process serves; it checks nothing else | liveness |
| `GET {base}/health/readiness` | `200` while the gateway serves and its own subsystems are up; `503` before boot completes and from the moment `SIGTERM` or `SIGINT` arrives | readiness, startup, the image `HEALTHCHECK` |
| `GET {base}/health` | the status of readiness with the state alone, `{"state":"up"}` | a monitor that needs no detail |

All three answer without a token and name no member. Readiness names each
indicator and its state and never its detail, since anyone who reaches the
port reads it. The body reads:

```json
{
  "state": "up",
  "phase": "serving",
  "indicators": [
    { "name": "configuration", "state": "up" },
    { "name": "registry", "state": "up" }
  ]
}
```

Readiness reports the gateway's own subsystems by name: the configuration,
the registry and the outbound clients when a registry is configured, the
stored-query store when one is, and `store`, FerroFED's own PostgreSQL store,
when `[store]` is set. `store` alone is checked on every probe: it is down
while the database does not answer, which takes the replica out of rotation
([FerroFED's own store](store.md#readiness-and-failure)). Its body names the phase of the process,
`booting`, `serving` or `draining`. On `SIGTERM` readiness turns `503` at
once, while the listener still accepts, so a load balancer stops sending
requests before the gateway stops taking them
([Stopping without dropping a request](#stopping-without-dropping-a-request)).

No member node and no identity source gates readiness. A node outage is
reported per query in `meta.federation` (§11), and a gateway that went unready
with one node would turn one CDR outage into a total outage. Their state is
in the dependency report instead.

## The dependency report

`GET {base}/operator/dependencies` answers `200` with the state the gateway
last observed of each member endpoint, of the resolver, of the consent
pre-filter, of the localizer, of the demographics step, of the mCSD
directory, of the audit repository and of the PMIR Patient Identity
Registry. Use it for monitoring, never as a probe. It names every member
and which of them are down, so it sits on the
[operator surface](authentication.md#the-operator-surface): only a caller
whose token carries `auth.product_scope` reads it, a request
without a token is a `401`, and one without the scope is a `403`. Give your
monitoring a token with the operator scope, as the operator console has
one. A report reads:

```json
{
  "endpoints": { "node-a-query": "up", "node-b-query": "down" },
  "resolver": "up",
  "consent": "down",
  "localizer": "up",
  "replica": "ferrofed-0"
}
```

`replica` names the gateway process that observed the states, since each
replica observes its own ([The replica name](configuration.md#the-replica-name)).

Each state is the one the last request the gateway made for a client
observed, and it reports the member's reachability and health, never whether
that request was valid:

| State | The last request |
|---|---|
| `up` | got an answer below `500`, a refusal such as `400`, `401`, `404` or `409` included |
| `failing` | got a `5xx` answer |
| `down` | got no answer: the member could not be reached, or did not answer in time |
| `unknown` | none has reached the member since the registry was loaded or reloaded |

The state reads the node's own HTTP status, whatever the call's §11.1 record
in `meta.federation` says: a query member that answered `400` is
`node-error` there and `up` here. The gateway sends no request of its own to
find out unless an operator probes a node, and a request that never left the
gateway changes nothing. Every call that sends a request to a member updates
it: a federated query, a request routed to one node, the ask-all probe, a
fan-out template upload, a stored-query distribution, repair or drift check,
and the [operator's probe](#probing-a-node). A drift check that finds
a member's copy different or missing records the member `up`, because it
answered. A resolution updates `resolver`, which is absent when no resolver
is configured. A call to the consent pre-filter updates `consent` by the same
rule: a decision, or an answer below `500`, is `up`, a `5xx` is `failing`, and
no answer is `down`. It is absent when no pre-filter is configured
([Consent](consent.md)). A call to the localizer updates `localizer`
by the same rule: a candidate set, or an answer that no member holds the
patient, is `up`, a failure answered below `500` is `up`, a `5xx` is
`failing`, an XCPD exchange whose audit message could not be recorded is
`failing`, and no answer, a silent localizer past its budget included, is
`down`. It is absent when no localizer is configured
([Node selection](registry.md#node-selection)). A call to the PDQm
Supplier updates `demographics` by the same rule: an answer, no match or an
ambiguous one included, is `up`, a `5xx` is `failing`, an exchange whose
audit record could not be stored is `failing`, and no answer is `down`. It
is absent when `[pdqm]` is not configured
([Demographics first](identity.md#demographics-first-pdqm)). A refresh of the mCSD
directory the registry is read from updates `directory`: an answer the
gateway accepts is `up`, an answer whose change the gateway refuses is
`degraded`, an HTTP error (a `4xx` included), an answer that breaks ITI-90
or ITI-91 or one past a cap is `failing`, and no answer before the deadline
is `down`. While the directory is `degraded`, `directory_fault` names the
class of the refusal: `registry-invalid` when the changed registry breaks a
rule of its own, and `configuration-mismatch` when it is sound and the rest
of the configuration does not fit its members. The gateway then serves the
registry it last accepted, and the directory stays `degraded` until a later
refresh is accepted. A directory that answers `401` or `403` is `failing`
with `directory_fault = "refused-credentials"`: check the credentials of
`[registry.mcsd]`. `directory_fault` is absent in every other state, and it
names a class only, never a member, an endpoint or a URL. Both are absent when the
registry is a document
([The registry](registry.md#the-registry-read-from-an-mcsd-directory)). The
[audit repository](localization.md#the-audit-repository) shows as
`audit_repository`, read from its spool at each request: `up` when the last
delivery succeeded and nothing waits, `degraded` while the gateway retries a
failed delivery, while audit messages wait in the spool and while any sits in
its quarantine, and `unknown` before the first message. It is absent when the audit messages go elsewhere. The
FHIR Feed repository of `[audit]` shows as `audit_feed` in the same states,
absent unless `destination = "repository"` ([The audit trail](audit.md)).
With it, `audit_read_back` shows the read-back of the access records from
that repository: `up` after a read-back that found every record whole,
`degraded` while a record is missing, relabelled or kept for another
period, or when the last read-back failed, and `unknown` before the first;
`audit_read_back_fault` names why
([Reading the records back](audit.md#reading-the-records-back)). The
PMIR Patient Identity Registry shows as `identity_registry`, from the
identity feed's last check: `up` while the gateway holds a subscription in
`requested` or `active`, `failing` after a refusal, an answer that breaks
ITI-94, or a create the gateway cannot manage, and `down` when the Registry
did not answer. `identity_registry_fault` names why it is not up:
`unreachable`, `refused`, `malformed`, `unmanageable`, or `audit-failed`
when an exchange's audit record could not be stored. Both are absent
without `[pmir]`
([The identity feed](identity.md#the-identity-feed-pmir)). The
body names endpoint ids and states only, never a URL, a credential or a
body.

## Node answer times

`GET {base}/operator/nodes` answers `200` with every member node of the
registry, each with the organisation that runs it and its display name where
the registry gives one, its state, the median
and the 95th percentile of its recent answer times, when it last answered,
and each of its endpoints. It sits on the operator surface beside the
dependency report, and the same token reads it. A report reads:

```json
{
  "replica": "ferrofed-0",
  "nodes": [
    {
      "node": "node-a",
      "organisation": "org-a",
      "organisation_name": "Hospital A",
      "state": "up",
      "times": { "p50_ms": 110, "p95_ms": 240 },
      "last_answer": { "at": "2026-12-19T09:41:00Z", "latency_ms": 120 },
      "endpoints": [
        {
          "endpoint": "node-a-query",
          "suspended": false,
          "state": "up",
          "times": { "p50_ms": 110, "p95_ms": 240 },
          "last_answer": { "at": "2026-12-19T09:41:00Z", "latency_ms": 120 },
          "series": [
            { "start": "2026-12-19T09:00:00Z", "answered": 41, "unanswered": 0, "mean_ms": 130, "max_ms": 310 }
          ]
        }
      ]
    }
  ]
}
```

An endpoint's state is the one the dependency report gives it, and a
node's is the worst state its active endpoints showed, `unknown` only when
none was asked. The percentiles are taken over the last 100 requests, the
same ones `OPTIONS {base}/` reports as `latency_ms_p50` and
`latency_ms_p95`; a node's over the requests of all its endpoints together.
`series` holds one entry per hour of the last 24 in which the gateway sent the
endpoint a request, oldest first, with the requests it answered and those it
did not answer (offline or out of time), and the mean and longest time of the
answered ones. An answer counts whatever its status, a `5xx` included.
`times`, `last_answer` and the hours are absent until a request was sent.
Each replica times its own requests.

### Probing a node

`POST /admin/nodes/{node_id}/probe` on the admin listener sends each active
endpoint of the node the ITS-REST `OPTIONS` of its service root, under the
gateway's own credentials and within `federation.per_node_timeout`, and
answers `200` with what each endpoint showed:

```json
{
  "replica": "ferrofed-0",
  "node": "node-a",
  "endpoints": [
    { "endpoint": "node-a-query", "state": "up", "status": 200, "latency_ms": 118 }
  ]
}
```

`status` is the node's HTTP status, absent when it gave no answer. The probe
updates the endpoint's state, its answer times and the node request metrics
as any request to the member does. It is a write action: only a caller whose
token carries `auth.product_scope` runs it, and the gateway records it with
the operator who ran it
([Who the admin listener serves](metrics.md#who-the-admin-listener-serves)).
The action takes no body (`400 body-invalid`). A node the registry does not
hold is `404 not-found`, a node whose every endpoint is suspended is
`404 no-destination`, and a gateway without a registry answers `501`.

## Stopping without dropping a request

On `SIGTERM` or `SIGINT` the gateway stops in four steps. No specification
governs this: our own design.

1. Readiness answers `503` at once, with the phase `draining`, and the
   listener keeps accepting for `server.drain_delay`. A request that
   arrives in this window is served like any other.
2. The listener closes. Each connection finishes the request it is serving
   and is closed, and no new connection is accepted.
3. The requests in flight get `server.shutdown_timeout` to finish. A
   connection still open after that is dropped.
4. The bindings get `gateway.bindings_drain_timeout` (5 seconds by
   default) to stop their processes, such as deleting the PMIR
   subscription ([The identity feed](identity.md#the-identity-feed-pmir)).
   A process still stopping after that is abandoned, and the gateway logs
   a warning that what it holds at a remote service may be left there.

The delay exists because a load balancer does not stop routing the moment a
process is asked to stop. A balancer that polls readiness needs up to one
polling period, plus its failure threshold, to see the `503`. In Kubernetes,
removing a terminating pod from a Service's endpoints runs alongside the
`SIGTERM`, not before it
([Pod termination](https://kubernetes.io/docs/concepts/workloads/pods/pod-lifecycle/#pod-termination)).
Set the delay to the longest of those times. It is `0` by default, which
closes the listener at once: right for a single process with nothing in
front, and the reason a gateway behind a balancer sets it.

`server.shutdown_timeout` defaults to `server.request_timeout`, and
`config check`, `serve` and a reload refuse a value shorter than that,
naming both keys. A request accepted just before the listener closes may
run for the whole request timeout, so a shorter drain would cut it, and a
federated query that runs to its overall budget would be lost on every
rolling restart.

The runtime's grace period must outlast every step. Docker sends `SIGKILL`
after `stop_grace_period`, and the kubelet after
`terminationGracePeriodSeconds`, counted from the moment the pod is deleted.
Keep each above `drain_delay` plus `shutdown_timeout` plus
`bindings_drain_timeout`, with room for the last metrics and spans to be
pushed. The drain is at least the request timeout, so the grace period is
derived as delay + request timeout + bindings' budget + room. The shipped
examples keep 5 seconds of room:

| Example | `drain_delay` | `shutdown_timeout` | `bindings_drain_timeout` | Arithmetic | Grace period |
|---|---|---|---|---|---|
| `deploy/kubernetes/base/` | 5000 | 30000 | 5000 | 5 (`preStop` sleep) + 5 + 30 + 5 + 5 | `terminationGracePeriodSeconds: 50` |
| `deploy/compose/` | 0 | 30000 | 5000 | 0 + 30 + 5 + 5 | `stop_grace_period: 40s` |
| the quickstart `compose.yaml` | 0 | 30000 | 5000 | 0 + 30 + 5 + 5 | `stop_grace_period: 40s` |

`scripts/checks/kubernetes-example.sh` and
`scripts/checks/release-compose.sh` fail when an example's grace period
does not outlast its delay, its drain and its bindings' budget;
`release-compose.sh` holds the quickstart too. Both read the three values
from the example's configuration and copy no default from the code, so each
example sets all three.

## `ferrofed healthcheck`

```text
ferrofed healthcheck --config /etc/ferrofed/ferrofed.toml
```

The command reads the configuration the way `serve` does and asks the
gateway running on this host for `GET {base}/health/readiness`. It connects
to the port of `server.listen`, on `127.0.0.1` or `[::1]` when the address
is a wildcard and on the address itself otherwise, and prints one line. It
exits `0` only when readiness answers `200` within three seconds, and `1` for
any other status, a refused connection, no answer in time, or a
configuration that does not load: the two codes a container runtime's health
check reads. With `[server.tls]` set it asks over `https` and accepts exactly the
certificate `certificate_file` holds, presenting `healthcheck_identity_file`
where the listener requires a client certificate
([TLS on the listeners](listener-tls.md#tls-on-the-listeners)). The [image](container.md#the-image) runs it as its
`HEALTHCHECK`, and so does the `compose.yaml` gateway service.

The line uses the words every FerroHEALTH product's `healthcheck` prints:

| Outcome | Line | Exit |
|---|---|---|
| Readiness answers `200` | `ferrofed: <address>: healthy` | `0` |
| Readiness answers another status | `ferrofed: <address>: unhealthy: readiness answered <status>` | `1` |
| No answer within three seconds | `ferrofed: <address>: unhealthy: readiness did not answer in time` | `1` |
| The listener presents a certificate other than `certificate_file` holds | `ferrofed: <address>: unhealthy: the listener presents a certificate other than server.tls.certificate_file holds; send SIGHUP so the gateway reads it` | `1` |
| A refused connection, a failed handshake or another failure | `ferrofed: <address>: unhealthy: <reason>` | `1` |
| The configuration does not load | `ferrofed: unhealthy: <reason>` | `1` |

A Kubernetes pod probes the routes directly
([Kubernetes](container.md#kubernetes)): startup and readiness on
`{base}/health/readiness`, liveness on `{base}/health`. Point every probe at
the base path you configured, because every path outside it answers `404`.
