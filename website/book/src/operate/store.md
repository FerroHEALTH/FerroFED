<!-- SPDX-FileCopyrightText: Cadasto B.V. -->
<!-- SPDX-License-Identifier: BUSL-1.1 -->

# FerroFED's own store

`[store]` connects FerroFED to one PostgreSQL database of its own. The
store holds the state that must both survive a restart and be one on every
replica. No specification governs the store: it is FerroFED's own design.
**Audience:** operators. [What the gateway keeps](deployment-shape.md#what-the-gateway-keeps)
lists every store a gateway can have; this page is the PostgreSQL one.

## When you need it

You need `[store]` in two cases:

- an issuer is declared a national contact point
  (`[[federation.contact_point]]`,
  [Client authentication](authentication.md));
- the stored-query registry uses `backend = "postgres"`
  ([Stored queries](queries-and-areas.md#several-replicas-postgres)).

A configuration in either case that sets no `[store]` refuses to start, and
`config check` refuses it too, naming the key that needs the store and
`[store]`:

```text
federation.contact_point[0] needs FerroFED's own PostgreSQL store, and the configuration sets no [store]; add [store] with url or url_file
```

In every other case FerroFED runs with no PostgreSQL database. The embedded
`redb` file of the default stored-query backend and the read-only `files`
backend are unchanged.

## The database and its role

Give FerroFED a database and a login role of its own. Never point `[store]`
at a member CDR's database or role, and never at a schema inside a FerroEHR
cluster's database, so a gateway credential never reaches clinical data.
The tables live in the schema `ferrofed`. The role needs `CREATE` on the
database to make the schema, or a `ferrofed` schema made for it on which it
holds `CREATE` and `USAGE`. The store runs on PostgreSQL 18 or newer and
is tested against PostgreSQL 19.0, the default, and 18.7; it refuses an
older server before it migrates, and so does the shared revision store.
The performance budgets are measured and enforced on 19; on 18 they are
reported and not enforced (FerroHEALTH's own design).

## What it holds

The store holds only state that must outlive the process and be shared by
every replica:

| Table | What a row holds | When it goes |
|---|---|---|
| `ferrofed.stored_query_definition` | a stored-query definition of the `postgres` backend: name, version, the instant it was stored, its parameterised AQL (§12.7, N44) | never: a stored version is immutable |
| `ferrofed.emergency_access` | the emergency accesses granted to one health professional a national contact point relays, keyed by a SHA-256 digest of the professional's identity: the instants granted inside the window, and the end of that window ([The emergency access limit](../integrate/national-contact-point.md#the-emergency-access-limit)) | at `expires_at`, the end of the window of the last access granted, by the sweep |
| `ferrofed.dpop_proof` | one `DPoP` proof the gateway accepted, by the SHA-256 of its `jti` alone, never the value, so a replay to any replica is refused (RFC 9449 §11.1; [`DPoP`](authentication.md#dpop)) | at `expires_at`, the end of the window the proof is accepted in, by the sweep |
| `ferrofed.contact_point_dispensation` | who dispensed one dispensation a national contact point wrote, keyed by the SHA-256 of the gateway's id of it: the identity assertion's `organization-id` and the facility identifier the dispensation names on `performer.actor`, so its discard is held to that dispenser on every replica ([Dispensations and their discard](../integrate/national-contact-point.md#dispensations-and-their-discard)) | at `expires_at`, 24 hours after the dispensation, by the sweep; no discard is admitted after it |
| `ferrofed.contact_point_requests` | the requests national contact points relay, counted per anomaly rule, keyed by the rule and a SHA-256 digest of what it counts by (the patient, the point of care, or all requests): the requests in the current window and its end ([Anomaly detection](../integrate/national-contact-point.md#anomaly-detection)) | at `expires_at`, the end of the window, by the sweep |
| `ferrofed.face_id` | the patient identifier one stable id of the FHIR face stands for, a patient's or a listed document's, sealed with AES-256-GCM under a key derived from `fhir.id_key` and bound to the id, so the table alone shows no identifier ([Looking a patient up](../integrate/patient-summary.md#looking-a-patient-up), [Reading a listed document](../integrate/document-list.md#reading-a-listed-document)) | at `expires_at`, `fhir.id_lifetime` after the last answer that named the id, by the sweep |
| `ferrofed.store_migration` | one migration applied, and when | never |

These stay out of the store: caches (revocation and OCSP answers, issuer
keys), audit records (the audit spool), configuration (the revisions of
`[config]` keep their own store) and clinical data. A patient identifier
is kept only sealed, and only for the window of `ferrofed.face_id`. A table that a later
release adds meets the same rule.

## The keys

```toml
[store]
url_file = "/run/secrets/ferrofed/store-url"   # or url = "...": the connection string, a secret
max_connections = 4                            # 1 to 64
timeout = "10s"                             # one connection, or one statement
sweep_interval = "1min"                          # how often expired rows are deleted
```

| Key | Default | What it sets |
|---|---|---|
| `url`, `url_file` | none, one is required | the connection string, a URL (`postgres://ferrofed@db.example.org:5432/ferrofed?sslmode=verify-full&sslrootcert=/etc/ferrofed/store-ca.pem`) or libpq key/value pairs; a secret, read at boot and trimmed when it comes from the file, never both |
| `max_connections` | `4` | how many connections the gateway opens, 1 to 64 |
| `timeout` | `10s` | how long one connection, or one statement, may take, on the gateway and on the server alike; zero is refused |
| `sweep_interval` | `1min` | how often the rows past their window are deleted; zero is refused |

Give the credentials with `url_file`: write the whole connection string,
password included, to a secret file only the gateway's user reads, and
keep `url` for a connection string that carries no password.

A key the table does not have refuses the configuration, naming it. A
connection string that does not parse is refused naming its key, never
quoting the string. The startup banner, the log and `ferrofed report` never
show the string. Changing `[store]` needs a restart.

## The server is verified

A store on a host on the network is reached over TLS with the server's
certificate and host name verified, under every profile, the development
profile included. The connection string sets `sslmode=verify-full` and
`sslrootcert`, the PEM file of the CA certificates the database's
certificate chains to, or `system` for the platform's roots:

```text
postgres://ferrofed@db.example.org:5432/ferrofed?sslmode=verify-full&sslrootcert=/etc/ferrofed/store-ca.pem
host=db.example.org user=ferrofed dbname=ferrofed sslmode=verify-full sslrootcert=system
```

`require` encrypts but verifies nothing in libpq's terms, so a man in the
middle who presents any certificate passes it (PostgreSQL 19
documentation, section 32.19, Table 32.1). A string to a host on the
network that leaves `sslmode` unset or sets `disable`, `prefer` or
`require` is refused by `config check`, the start and a reload, naming
`store.url` or `store.url_file` and the mode:

```text
store.url names sslmode=require, which does not verify the server's certificate and host name; a host on the network asks for sslmode=verify-full (PostgreSQL 19 documentation, section 32.19, Table 32.1)
```

`verify-full` without `sslrootcert`, and an `sslrootcert` file that cannot
be read or holds no PEM certificate, are refused the same way. `allow` and
`verify-ca` are refused as a string the gateway does not read: its TLS,
rustls, verifies a chain whenever it runs. A loopback host (`localhost`,
`127.0.0.1`, `::1`) or a Unix socket crosses no network, so any `sslmode`
is accepted for it. The rule and its message are the FerroHEALTH family's
(`ferrohealth-config`); FerroFED applies it to the store under every
profile and offers no escape hatch, so no switch accepts an unverified
connection to a host on the network.

`sslrootcert` names the CA. `store.ca_file`, which 0.0.25 retired, is an
unknown key from 0.0.26 on, and the strict load refuses it as one.

## The session each connection opens

Each connection opens with these settings, set in one place, after any
`options` your connection string names, so they take precedence:

| Setting | Value | Why |
|---|---|---|
| `statement_timeout` | `timeout` | a statement the gateway stopped waiting for stops on the server too, so it holds no lock and no backend past the budget |
| `lock_timeout` | `timeout` | a statement waiting on a lock gives up within the budget, never after it |
| `idle_in_transaction_session_timeout` | `timeout` | a session left inside a transaction ends, releasing its locks |
| `application_name` | `ferrofed` | `pg_stat_activity` names the gateway's sessions |

They are sent as the libpq `options` startup parameter, so the gateway
connects to PostgreSQL itself, or to a pooler that passes `options` on.
The settings come from the PostgreSQL 19 documentation of client connection
defaults (`statement_timeout`, `lock_timeout`,
`idle_in_transaction_session_timeout`) and of `application_name`.

The rest of the connection is chosen too:

- **Pool:** `max_connections` connections, 4 by default and at most 64,
  each on a thread of its own, opened at start, so a database that cannot
  be reached refuses the start. A call waits for the next free connection.
- **Lifetime:** a connection lives as long as the process and is reopened
  when it closes, or when a statement on it ran past the budget. The
  migrations run each time a connection opens.
- **Statements:** each statement is prepared and run on its connection as
  it is sent, with no statement cache, so the gateway keeps no server-side
  state between calls.
- **TLS:** required, as the next section says.

## Migrations

The migrations are part of the binary. At start, and each time a connection
opens, the gateway takes a PostgreSQL advisory lock in one transaction,
creates the schema `ferrofed` when it is absent, and applies each migration
`ferrofed.store_migration` does not record, in order. Two replicas that
boot together over one empty database apply each migration once: the second
waits for the lock and then finds every migration recorded. A database that
records a migration this release does not have was migrated by a newer
FerroFED: the start is refused, naming both numbers, and the database is
left as it was ([Rollback](rollback.md)). Migrations only move forward, and
a released migration never changes.

## Readiness and failure

The store has its own readiness indicator, `store`, which is down while the
database does not answer a statement within the readiness check's two
seconds ([Health probes](health.md)). A down indicator takes the replica out
of rotation.

Every probe asks the database, but the log tells you only what changed. The
first probe that finds the store down logs the warning `the store does not
answer` with the cause. While it stays down, `the store still does not
answer` repeats at most once every five minutes, with `down_for_s`. The
first probe that finds it answering again logs `the store answers again`, with
how long it was down. The five minutes are FerroFED's own choice.

A database that cannot be reached at start, or within `timeout`, refuses
the start. Once running, a request that needs the store while the database
does not answer is refused, and is never answered from memory: a stored
query read or `PUT` answers `500`, names nothing in the body, and the log
names the failure.

## Expired rows

A table whose rows expire carries the end of each row's window in a column
`expires_at`. Every `sweep_interval`, the gateway deletes each row past
its window from every such table of the schema `ferrofed`, so the store
keeps a row no longer than its rule needs. The stored-query definitions have
no window and are never swept.
