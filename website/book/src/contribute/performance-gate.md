<!-- SPDX-FileCopyrightText: Cadasto B.V. -->
<!-- SPDX-License-Identifier: BUSL-1.1 -->

# The performance gate

Every pull request that changes what the gateway is built from runs the
`perf` job, and so does every push to `main` and every release. It fails
when the gateway does work while idle, or is slower, heavier or busier under
load than the build of its base, measured beside it on the same runner in
the same job. FerroPIX shipped an outbox sender that busy-looped at about
8,000 PostgreSQL transactions a second while idle, and nothing caught it
before release; this gate catches that shape. No specification governs it:
it is FerroFED's own design over the family's measuring tool,
`ferrohealth-perf`.

## Why the head is judged against its base

GitHub's hosted runners differ: two runners that report the same CPU model
and memory measured one commit 25 to 45 % apart in p50 latency and CPU per
request
([FerroEHR #5095](https://github.com/FerroHEALTH/FerroEHR/issues/5095)).
A baseline stored from one machine failed unchanged code on another, so the
gate keeps none. It builds the base of the change and the change itself,
the head, runs both on one runner, and judges the head over the base. The
difference between machines reaches both alike and cancels.

The base is:

- for a pull request, the merge base of the commit CI checks out with the
  pull request's base branch;
- for a push to `main`, the commit before the push;
- for a manual dispatch, the previous release tag;
- for the release commit, the previous release tag, or the oldest commit
  after it that carries the gate contract when that release carries none
  (see below).

## What runs

The `perf` workflow builds the two arms in two jobs on two runners at once,
so its build time is the slower arm's (#2185). `perf build (base)` installs
`ferrohealth-perf` at its pin in `docs/VERSIONS.md`, and
`scripts/perf/gate.sh build-base` builds the release gateway of the base,
from `git archive` of the base commit under `target/perf-base/`, and keeps
the base tree's configuration contract beside its binary. `perf build
(head)` builds the head's release gateway and token endpoint with
`scripts/perf/gate.sh build-head`. Each job hands its arm to the attempt
jobs as an artifact with `scripts/perf/gate.sh pack base` or `pack head`,
so an attempt builds nothing and a retry measures at once (#1807). In each
attempt, `scripts/perf/gate.sh unpack` restores both arms and
`scripts/perf/gate.sh run` then:

1. starts the head's quickstart, the four FerroEHR nodes and FerroPIX from
   `compose.yaml`, with `perf/compose.yaml` publishing FerroPIX on
   loopback, seeded with `docker/quickstart/patients.tsv`, and gives the
   base its own copy of each of those services that differs in the base's
   tree, as the compose project `ferrofed-perf-base` on `127.0.0.2`;
2. starts a PostgreSQL server over TLS for FerroFED's own store, with a
   database for each gateway;
3. checks with `ferrofed config check` that the base binary reads its own
   tree's configuration, and starts two gateways of each arm, each over its
   arm's nodes and FerroPIX, under its own tree's configuration contract and
   with the stored-query registry on a store database of its own: the head
   on ports 8080 and 8086, the base on ports 8070 and 8076;
4. runs `ferrohealth-perf ab` over `perf/plan.toml` with both gateways of
   each arm;
5. plants a poller of the head's store that never waits, and runs the idle
   phase of `perf/busy-loop.toml` beside it, which must fail on idle
   transactions. That proves the gate still catches the case it was built
   for.

The A/B run has two parts:

1. **Idle.** No request for 60 seconds. The head's CPU time must stay under
   2 % of one core and its store under one committed transaction a second,
   with the store's sweep and every other background worker running. These
   limits are absolute and compared with nothing.
2. **Load, in pairs.** Four pairs, each a load phase against both gateways
   at once: 20 arrivals a second to each for 135 seconds after a 10-second
   warm-up, open loop, one gateway's arrivals half an interval after the
   other's, the gateway that leads alternating by pair. The first two pairs
   take each arm's first gateway and the next two its second, so each
   gateway meets both arms leading. Run side by side,
   both arms see the same runner, whose speed can move by a third from one
   minute to the next. The arrivals go over the gateway's hot
   paths: the self-description, a patient's federated query, a population
   query, a stored query run by name, a template list routed to the one
   member the registry names, and a national contact point's patient
   summary under its treatment token and as an emergency access (see
   below). Every request must be answered with the status the plan names.

## A national contact point under load

`perf/ferrofed.toml` trusts a synthetic national contact point whose
tokens are bound to a `DPoP` key (RFC 9449), with the FHIR face for its
patient summary and the emergency access limit `[emergency] threshold = 5`
per `window = "1s"`: eHDSI Section II Security Services 10.0.0 §2.5 caps a
professional at five, and one second is the shortest window. At the plan's
rate the emergency group sends about three a second, and `gate.sh` mints an
emergency token for each of four professionals and the plan takes them in
turn (`[vars.emergency_token]`). Each professional sends at most one in any
second, a fifth of the limit, so the backlog the generator sends after a stall is
admitted too ([#2284](https://github.com/FerroHEALTH/FerroFED/issues/2284)).
`gate.sh` makes the contact point's signing key, its key set and the P-256
`DPoP` key under `target/perf-run/`, and mints its tokens for the treatment
and the emergency purposes, which the plan names as `{ncp_token}` and
`{ncp_emergency_token_1}` to `{ncp_emergency_token_4}`. Two request groups use them
([#1744](https://github.com/FerroHEALTH/FerroFED/issues/1744)):

| Group | Request | Token |
|---|---|---|
| `contact-point-summary` | `GET /fhir/Patient/$summary?identifier=urn:oid:2.999.1.1%7Cffd-test-0001` | the treatment token |
| `contact-point-emergency` | the same summary, as an emergency access | the emergency token |

Each request names the key in `dpop_key_file`, so `ferrohealth-perf` sends
its token in the `DPoP` scheme with a fresh proof, and carries the
`ncp-correlation-id` header the contact point declares. Node A is reached
through an onward lane of kind `persons`, which carries no contact point's
professional
([The onward lane of a node](../operate/onward-credentials.md#the-onward-lane-of-a-node)),
so node A fails before anything is sent to it. Both groups send
`openEHR-federation-completeness: partial`, which `federation.best_effort`
admits at its default, and the summary names node A beside what nodes B to
D answer. No other group sends the header, so nothing they measure changes. The tool sends the
plan's requests in turn, so the emergency group gets one arrival in seven,
under three a second at the plan's rate of 20, below the limit; a
self-test check fails a plan whose rate over its request count reaches 5.

The gateway counts every emergency access in its store, with or without an
access log ([#1737](https://github.com/FerroHEALTH/FerroFED/issues/1737)).
After the A/B run the gate sums the emergency accesses the head answered
as expected in the A/B report and reads how many attempts the head's store
wrote to `ferrofed.emergency_access`, from PostgreSQL's cumulative
statistics (one insert or update per attempt). Fewer attempts than answers
fail the gate, and the job summary names both counts. The base of the
change serves the same groups once it carries the contact point, which
every release from v0.0.17 does; a base that answers them otherwise only
adds a note.

## The onward lane under load

Node A is reached through an onward lane
([The onward lane of a node](../operate/onward-credentials.md#the-onward-lane-of-a-node)),
so every request a caller sends to node A has the caller's token exchanged
for one of node A's issuer, and the gateway caches the issued token. The
test kit's `ferrofed-perf-token` stands in for node A's authorization
server: `gate.sh` starts it before the nodes, it answers the
client-credentials grant and RFC 8693 token exchange with ES256 tokens, and
it writes its key sets under `target/perf-run/onward`, which
`perf/compose.yaml` mounts into node A beside `perf/ferroehr-onward.toml`,
the quickstart's node configuration with the token endpoint's issuers
trusted. The other three nodes run with their authentication off, so the
gateway sends them no credential: from FerroEHR 5.7.0 a Basic user is a
person bound to a demographic `PERSON`, and the gate measures the gateway,
not the nodes' sign-in.

Node A's share of the load, the definition reads and its part of every
query, carries the exchange and the cache in both arms. A missing or broken
cache shows as one more round trip per request, which a 25 % latency
tolerance can miss, so the gate also counts the exchanges. After the A/B run
it sends 200 definition reads to node A through the head and reads the
token endpoint's `/calls`: more than 5 % as many exchanges as requests fails
the gate. Then it starts a third gateway, the head with `cache = false` on
node A's onward table, and sends it the same 200 reads; it must fail that
limit, which proves the count still catches an uncached lane. The job
summary names both counts.

## Each arm runs its own tree's configuration

Each arm boots under its own tree's configuration contract: the tree's
`perf/ferrofed.toml` and the `FERROFED__` overrides of its `perf/arm.env`,
one `NAME=VALUE` a line. The gate fills `@PORT@` with the arm's port and
`@DIR@` with its work directory, where it writes the store's connection
string, and sets `FERROFED_CONFIG` and `FERROFED__USAGE_REPORT__ENABLED=false`
itself. It refuses any other placeholder and any line that sets no
`FERROFED__` variable, with exit 2. A pull request that renames a key
changes both files for the head alone, so the base keeps reading the keys
its binary knows. Both arms start from the checkout, so a relative path in
either configuration reads the head's tree and the files `run` makes under
`target/perf-run/`.

A change to `perf/ferrofed.toml` that enables more work is measured as part
of the head, the family rule FerroBRIDGE, FerroTERM and FerroPIX follow.

The contract includes the services the tree pins. Each arm runs over the
four FerroEHR nodes and the FerroPIX its own `compose.yaml` and
`perf/compose.yaml` start, at that tree's image pins and under that tree's
configuration and seed. The gate compares the two trees' resolved compose
definitions service by service, with the files each one mounts and, for the
nodes, the files they are seeded from. The start order (`depends_on`) is
left out of the comparison, because it changes no service under load. Every
group of services connected by `depends_on` that holds a difference, such as
FerroPIX with its database and its seed, the base gets its own copy of,
started from the base's tree as the compose project `ferrofed-perf-base`
with every port it publishes on `127.0.0.2` in place of `127.0.0.1`. The groups that are the same, the
nodes when only FerroPIX moved, both arms share, so the runner holds one
copy of them. The base gateway gets its own `perf/ferrofed.toml` with each
address of its own services' ports, on `127.0.0.1` or `localhost`, moved to
`127.0.0.2`, and its own registry document of the nodes it runs over.
Nothing else in the file changes. A base whose
services publish beyond `127.0.0.2`, or whose file reads no
`target/perf-run/registry.toml`, is refused with exit 2.

A base from before `perf/arm.env` has its overrides derived from its own
`scripts/perf/gate.sh`: the gate evaluates that script's `gateway_env()`
with its own `own_urls()` and constants and keeps the `FERROFED__` lines.
A tree with neither file, or a `gateway_env()` that sets nothing, is
refused with exit 2.

Before the gateways start, the gate runs `ferrofed config check` with the
base binary over the base's own configuration and overrides. A base that
refuses them stops the run with exit 2, naming each unknown key or quoting
the refusal:

```text
perf-gate: the base at <commit> does not know the key(s) emergency of its own perf/ferrofed.toml: the pair is not judged
```

### The release base

The release lane's base is the previous release. A release that carries no
gate contract (neither `perf/arm.env` nor a gate whose `gateway_env()` sets
a gateway's overrides; v0.0.16 has none) cannot be booted as an arm, so the
base is then the oldest commit after that tag that carries one.
`scripts/perf/gate.sh build-base` resolves it and writes the base and why to
`target/perf-base/base.md`, which the job summary shows, and the release
workflow adds that line to the release notes:

```text
Performance: The base is `<commit>`, the oldest commit after v0.0.16 that carries the gate contract, since v0.0.16 carries neither perf/arm.env nor a scripts/perf/gate.sh whose gateway_env() sets a gateway's overrides.
```

The release workflow refuses to draft a release whose gate named no base.

## Reading the report

Each load metric (throughput, latency p50, p95 and p99 per group, peak
memory, CPU time per request and transactions per request) is judged on the
median over the pairs of the head's value over the base's in that pair. Its
noise floor is the widest of the two arms' spread, how far an arm's worst
phase strayed from its median, and the spread of those pair ratios. Two
instances of one build on one runner can differ for a whole run. With two
gateways an arm, that difference reaches only the pairs on one gateway, so
it widens the floor and does not fail the head; a regression reaches both
head gateways, so every pair. A metric breaches when the median ratio is
worse than the larger of its tolerance and that floor. The tolerances are the plan's `[tolerance]`
table: latency and CPU 25 %, throughput 20 %, memory 20 %, transactions per
request 10 %. A metric fails only when the head also breaches against the
base in most of the pairs, so a stall in one phase clears and a regression,
which repeats in every pair, fails.

A latency quantile breaches in a pair only when the head's 95 % rank
interval lies wholly above the base's, scaled by the tolerance and the
floor. A pair worse on the point estimate whose intervals overlap shows no
breach. An interval whose upper rank lies past the slowest sample is open
above: the report warns about it, and it decides no breach. A p99 interval
closes from about 385 answers, so the plan sends 20 arrivals a second for
135 seconds: each group gets 385 or 386 answers an arm in a pair, and its
p50, p95 and p99 are all judged. A higher rate does not hold on the 4-vCPU
runner: at 30 a second the one PostgreSQL server of the four FerroEHR nodes
ran at a median of 215 % CPU of the runner's 400 %, every route that reaches the nodes queued for
seconds, and a node call that reached `per_node_timeout` was answered `504`
(#2286). The gateway itself used about 7.5 ms of CPU per request and FerroPIX
under 10 %. The `424`s of the runs at 30 and at 50 a second (#2281, #2284)
came from FerroPIX's audit spool: the quickstart named no audit repository,
so after 29,630 records the spool was full and FerroPIX refused every ITI-83.
The quickstart now runs an audit sink beside FerroPIX
([The quickstart](../operate/container.md#the-quickstart)).

When the head changes a sibling service, the base starts its own copy of
that service's group beside the head's, so the runner carries two stacks.
The gate then says, in its output, in the job summary and as a warning, that
the run is not comparable with a run on one stack and names the base's own
services. The head is still judged against the base, which met the same
runner, but the absolute figures are not a capacity figure
([#2313](https://github.com/FerroHEALTH/FerroFED/issues/2313)).

The job summary names the base commit, the head's idle limits, and per
metric the base, the head, their ratio, the tolerance, the floor, the
threshold and in how many pairs the head breached. Requests the head
alone answered other than expected fail the gate. A group the base
answered only 404 is a route the change adds: the summary names it as new,
its latencies are not compared, and a head failure on it fails the gate.
When the base answered any other request other than expected, the run
cannot be judged, and the head's own failures are then notes. Each attempt
uploads its reports as `perf-report-attempt-<n>`: the JSON reports under
`target/perf/`, the four gateways' logs, the compose and seed logs, the log
of every FerroPIX and FerroEHR container from its start (cut at its end, and
marked, past 64 MiB), the base commit and `base.md`, the line naming the base, so `ferrohealth-perf compare --report target/perf/latest.json`
judges a report again without a gateway.

The tool exits 0 for a pass, 1 for a breach or a request the head alone
answered other than expected, and 2 for a run it cannot judge: a base that
answered a request other than expected outside a new route, a phase whose generator
could not hold its rate, whose second half differs from its first, or that
stalled (every route's p99 over ten times its p50 at once), and a base that
fell behind the schedule.

## Latest numbers

These numbers come from the gate's run on two gateways per arm and
`ferrohealth-perf` 0.22.0, in the pull request that moved it there (#2169,
commit `df9e9004`). The runner was a 4-vCPU hosted runner, an Intel Xeon
6975P-C with 15 GiB of memory, holding 20 arrivals a second. The first
attempt judged four pairs and failed. One request of the head timed out in
three of its groups, and four of the base's timed out in the same pairs, so
the runner stalled under both arms, with p99 tails near 940 ms in the first
two pairs. A second run of the job judged four pairs and passed; its
figures follow. Each figure is the head's median over the four pairs, with
the base beside it. Both builds are the same code, so the two columns show
how close two arms on one runner come. Each group gets one arrival in
seven, about 85 samples in each half of a phase, so the p95 and p99 of a
group rest on its few largest samples. Latencies are in milliseconds.

| Group | p50 | p95 | p99 | Base p50 / p95 / p99 |
|---|---|---|---|---|
| `self-description` | 1.47 | 6.67 | 17.98 | 1.41 / 6.77 / 18.59 |
| `definition-read` | 1.77 | 2.12 | 2.42 | 1.79 / 2.18 / 2.71 |
| `population-query` | 4.43 | 9.61 | 24.86 | 4.52 / 7.28 / 20.65 |
| `patient-query` | 14.37 | 35.18 | 69.38 | 14.82 / 35.26 / 55.92 |
| `stored-query-run` | 12.01 | 14.07 | 16.71 | 12.01 / 14.02 / 15.23 |
| `contact-point-emergency` | 113.09 | 146.59 | 184.51 | 114.34 / 148.16 / 176.58 |
| `contact-point-summary` | 127.26 | 173.06 | 208.77 | 128.45 / 177.41 / 217.54 |

| Metric | Head | Base |
|---|---|---|
| Throughput | 20.0 per second | 20.0 per second |
| CPU per request | 8.26 ms | 8.31 ms |
| Database transactions per request | 1.16 | 1.16 |
| Peak memory | 78.7 MiB | 77.7 MiB |

The two gateways of one arm stayed within 8 % of each other at p50 in
every group. The judged ratio is the median of four pair ratios, so in a
group of a few dozen samples it can stand off the ratio of the two medians:
`self-description` p50 was judged at 1.33 while the medians stood at 1.47
and 1.41. The widest noise floor was 3.76, on a p95. At idle the head used
0.0 % of one core against the 2 % limit and held 53 MiB. Its database ran
0.23 transactions a second against the limit of one. The head's two stores
counted 800 emergency attempts for the 688 the head answered. With the
self-test's poller planted beside it, the database ran 18,952 transactions
a second, and the gate failed the idle phase as it should.

## Retries

Some runners stall every route for a whole job: on an AMD EPYC 9V74 the
tails reach 100 to 300 ms while the p50 holds
([FerroPIX #511](https://github.com/FerroHEALTH/FerroPIX/issues/511)). An
attempt that ends with exit 2 runs again on a fresh runner on any CPU model,
since a run that cannot be judged says nothing about the code. An attempt
that ends with exit 1 runs again only on a CPU model the perf workflow lists
in `STALL_PRONE`. An attempt job cancelled while the run itself goes on, by
a runner that shut down or a job that reached its time limit, has no exit
code and says nothing about the code either, so the next attempt runs. At
most two retries run, and `scripts/perf/verdict.sh` passes the gate when the
last attempt that ran passed. A breach on any other model fails at once, and
a run cancelled by its concurrency group or by a person retries nothing. The
job summary names each attempt's CPU model, its verdict and why a retry ran.

## Changing the plan or the tolerances

The plan is the head's: a change to `perf/plan.toml` is measured on both
gateways in the same pull request. A tolerance is the product's and moves
only in a pull request that says why.

## Running it yourself

The gate reads each gateway's CPU and memory from `/proc`, so it runs on
Linux with Docker, Compose, `curl`, `git` and `openssl`:

```sh
cargo install ferrohealth-perf --version =0.33.4 --locked
bash scripts/perf/gate.sh build origin/main
bash scripts/perf/gate.sh run
```

`bash scripts/perf/gate.sh --self-test` checks the pin reader, the plan
rendering, the registry rewrite, the base resolution with the release
base, each arm's overrides from `perf/arm.env` and from an older tree's
gate, the move of the base's services and configuration to its own
address, the base's refusals and the two plans' idle limits on any machine.

## The fixed budgets of the hot paths

The budgets are measured and enforced on PostgreSQL 19, the default. On
PostgreSQL 18, which FerroFED supports and CI's `e2e (PostgreSQL 18 store)`
job tests functionally, the budget cases run and write their figures to the
job summary without failing. This is FerroHEALTH's own design; no
specification governs it.

Beside the comparison with the base, each hot path has a fixed budget a
change cannot exceed, whatever its base did:

- **Allocations and store calls per request:** the `e2e::budget` case of
  the server's test binary, in the e2e lane. It sends the federated AQL
  query, the read of a stored query's definition, the run of that stored
  query and the document list of the FHIR face, each over `wiremock`
  members and a real PostgreSQL 19 store, five times after two warm
  requests. `allocation-counter` counts the allocations of the thread that
  polls the request, and a store call is a trace event the store sends on
  every call, counted while the request runs. The least allocations and the most store calls of
  each path are held to `BUDGETS` in
  `app/ferrofed-server/tests/it/e2e/budget.rs`. Run it with
  `FERROFED_E2E=1 cargo nextest run -p ferrofed-server -E 'test(/^e2e::budget/)'`
  where containers can run.
- **Allocations and store calls per loop run:** the `e2e::loop_budget`
  case, in the same lane, runs one iteration of each background loop five
  times after two warm runs, in the steady state its loop runs in: the
  store's sweep of expired rows, the registry reload, the PMIR
  subscription's check against a stub Patient Identity Registry and the mCSD
  directory's refresh against a stub Care Services Directory. It counts
  them as the request budget does and holds each to `BUDGETS` in
  `app/ferrofed-server/tests/it/e2e/loop_budget.rs`.
- **CPU instructions:** `scripts/perf/instructions.sh` builds the example
  `hot_path_instructions` in release, counts the in-process work of the
  AQL analysis and rewrite (`aql_rewrite`) and of the merge of two members'
  answers (`merge`) with callgrind, and holds each count to
  `perf/instructions.ceilings`. The CI job `hot path instructions
  (callgrind)` runs it whenever a change reaches the gateway; it needs
  valgrind, so it runs on Linux.

Each budget is set from the Linux CI figures. A budget is lowered in a
normal change when a path gets cheaper, and raised only with its cause
stated in the pull request; it is never loosened to let a change pass.
