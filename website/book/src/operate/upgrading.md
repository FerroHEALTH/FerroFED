<!-- SPDX-FileCopyrightText: Cadasto B.V. -->
<!-- SPDX-License-Identifier: BUSL-1.1 -->

# Upgrading

**Audience:** operators. This page says how to move a gateway to a newer
release, what the current release asks you to change, and which configuration changes FerroFED makes without
notice and which it never does. [Rollback](rollback.md) says how to go back.
No specification governs this page: our own design.

## Before you upgrade

1. Read the release's **Upgrade notes**, the first section of its
   [changelog](https://github.com/FerroHEALTH/FerroFED/blob/main/CHANGELOG.md)
   entry. They list every change you must make: a key that became
   mandatory, a value that is now refused, a key renamed, a file to move.
   The notes of the current release are below.
2. Keep a copy of the configuration you run now, `ferrofed.toml` and the
   registry document, and note the image digest or binary version. A
   rollback needs both.
3. Back up the stored-query store when `[stored_queries]` is set, and
   FerroFED's own store when `[store]` is set: copy the `redb` file while no
   gateway has it open, or dump the `ferrofed` schema of the PostgreSQL
   database (`pg_dump --schema=ferrofed`). The new release may migrate a
   store, and an older release refuses a store a newer one migrated.
4. Run the new binary's `config check` over the configuration, with the
   upgrade notes applied. It reads every file and secret as `serve` does,
   binds no socket, and exits `78` naming each key it refuses. With the
   image:

   ```text
   docker run --rm --volume ./ferrofed.toml:/etc/ferrofed/ferrofed.toml:ro \
     --volume ./secrets:/run/secrets/ferrofed:ro \
     ghcr.io/ferrohealth/ferrofed:<new version> config check
   ```

   A key the new release renamed or removed is refused by name, with the
   key that replaces it, so fix each one the upgrade notes list before you
   roll out.

Then roll the new release out: `docker compose up --wait` with the new
`compose.yaml`, or a rolling update of the StatefulSet. Readiness answers
`503` until the new process has loaded the configuration and the store.

## Several replicas on one PostgreSQL store

A replica migrates FerroFED's own store ([`[store]`](store.md#migrations))
when it starts, under an advisory lock, so replicas starting together apply
each migration once. Once one replica of a release that brings a new
migration has started, a replica of the older release refuses its next
connection to the store ([Rollback](rollback.md#the-stored-query-store)).
When the upgrade notes name a new migration, upgrade every replica in one
rollout and expect the routes of the old replicas that need the store to
answer `500` until they are replaced. A release whose notes name none can be
rolled out replica by replica.

## The compatibility policy

FerroFED has not released 1.0. Until it does, any release can change the
configuration, and these rules bound how.

- **A change that stops a configuration the last release accepted is in
  the Upgrade notes.** A key made mandatory, a value now refused, a table
  moved: each is listed with what to set instead. CI runs the new build's
  `config check` over the example configuration the last release attached,
  and refuses a change it rejects unless an upgrade note is pending.
- **A key can be renamed or removed in any release.** Before 1.0 there is
  no deprecation release: the release that renames or removes a key stops
  reading the old one. It refuses the old key at start-up and in `config
  check`, in the file and as a `FERROFED__` override: a renamed or moved
  key naming the key that replaces it, and a key removed with nothing in its
  place by its name. Its upgrade notes give the step. That refusal lives
  for the one release that renames or removes the key; from the next
  release on, the key is refused as any unknown key is, and the upgrade
  notes of the release that removed it stay the record.
- **A new key is optional, or the Upgrade notes say otherwise.** A release
  that adds a key gives it a default that keeps the behaviour of the
  release before, unless the change is a security fix that cannot keep it.
- **An older release refuses a key it does not know.** Every table refuses
  unknown keys, so a gateway rolled back to an earlier release refuses a key
  added since. Remove the keys the newer release added before rolling back
  ([Rollback](rollback.md#the-configuration)).
- **The environment follows the file.** A `FERROFED__` override names the
  same key as the file, so a rename applies to it too, and the refusal
  names the dotted key.
- **Stored data migrates forward only.** A stored-query store records its
  schema version, is migrated forward in order when the gateway starts, and
  is never migrated back. A release refuses to start over a store a newer
  release migrated.

Only the newest release is supported. When a new release is published,
every earlier release stops receiving fixes: there are no maintenance
branches, no long-term-support line and no backports. A security fix ships
as a patch release of the newest release, with the fix alone or the reason
a functional change ships with it stated in the notes, and a published release is never changed, so upgrade to the newest release
to get the fix; upgrading is free
([`SECURITY.md`](https://github.com/FerroHEALTH/FerroFED/blob/main/SECURITY.md#supported-versions)).

## Upgrade notes by release

### To v0.0.33, from v0.0.32

**From v0.0.10 to v0.0.32 the FHIR face could answer "nothing" for a patient who has records.** This concerns you if `federation.node_selection` is `"localized"`. When the service that finds a patient's members did not answer, the patient summary, the document list, the prescription and immunisation searches, the patient lookup, `Patient/$match` and a dispensation answered `404` or an empty `searchset`, which reads as "this patient has nothing". They answer `424` with `localization-unavailable` now. Have every app that reads the FHIR face say that the records could not be searched ([#2581](https://github.com/FerroHEALTH/FerroFED/issues/2581)).

**Look back at what was decided on such an answer.** Do this before you upgrade, while you have the logs. Search the gateway's log for `the localizer did not answer`, `the demographics service did not answer` and `the localization exchange could not be audited`. Each line has the time and the `request_id`, and the request's own line has the route. The gateway keeps no record of the patient, because no member was asked: find in the app that asked which patients it looked up at those times, and search for them again. Tell the clinicians who were shown "nothing".

A configuration that 0.0.32 accepts starts 0.0.33 unchanged, and no store is migrated. Read these before you upgrade:

- **If you collect the operator console's log.** It goes to standard output now, one JSON object for each line in the image (`LOG_FORMAT=text` gives text). A line names the template of a route and no longer the path. `LOG_CHANNEL` is no longer read, and neither are the `OTEL_*` variables, so the console exports no traces. Change what parses the log, and any alert or dashboard on those traces. `LOG_LEVEL` and `RUST_LOG` keep their meaning ([#2563](https://github.com/FerroHEALTH/FerroFED/issues/2563)).
- **If a member writes times without an offset.** Give it `time_zone` in the registry, such as `time_zone = "Europe/Amsterdam"`. From v0.0.6 to v0.0.32 an `ORDER BY` with a `LIMIT` over several members could leave newer results out without a word, and the answer said `complete: true`. Without the key the answer now says so in `meta.federation.order`, and is not `complete` when a row may be missing ([#2582](https://github.com/FerroHEALTH/FerroFED/issues/2582)). If an app shows "the latest" from such a query, run it again after the upgrade. The access records in your Audit Record Repository, written from v0.0.10 on, hold each query with its patient and its members. The gateway's query log does not help: it keeps 24 hours and is empty after a restart.
- **If a proxy that ends TLS stands in front of the console.** Name it in the console's new `[server] trusted_proxies`. Without it a refused form does not go back to its own page. The list is empty by default. Have the proxy set `X-Forwarded-For` and `X-Forwarded-Proto` itself ([#2562](https://github.com/FerroHEALTH/FerroFED/issues/2562)).
- **If the access record should name the operator's address,** and not the console's, list the console in the gateway's `[server] trusted_proxies` with `forwarded_header = "x-forwarded-for"` ([#2564](https://github.com/FerroHEALTH/FerroFED/issues/2564)).
- **If you ran the quickstart on a machine with other users,** make a new signing key: they could read the old one. An upgrade does not do it for you. [The container page](container.md#the-quickstart) gives the commands.
- **Look at the logs you kept.** They can hold an `ehr_id` in the address of a member. Search for `for url (`; a line with `/ehr/` in the address is patient data. Find out who could read it, and delete it or limit who can.

**Known faults in this release:**

- **A patient with two EHRs at one member cannot be read across the federation.** This happens after a merge, when the patient index names two `ehr_id`s for the patient at one hospital. Every query and document read of that patient that includes this member is refused with `424`, so what the other members hold is not shown either, and a received document is not written. The clinician sees a refusal and no record. The gateway does not choose between the two, so it never shows a wrong record or half of one as the whole. The answer names the member `not-resolved` and gives the same reason as when the patient index fails, but trying again does not help. Where `[federation] best_effort` is `true`, the default, a client that sends `openEHR-federation-completeness: partial` gets what the other members hold, in an answer that says it is not complete. The two records at that member can be read only in that member's own system until this is solved ([#2602](https://github.com/FerroHEALTH/FerroFED/issues/2602)).
- **The gateway asks only for `c` of `composition-*` when a `CONTRIBUTION` changes or deletes something.** FerroEHR from 6.0.0-rc19 on asks for `u` and `d` itself. A member with another CDR, or an older FerroEHR, may store it: do not rely on the gateway to refuse it ([#2609](https://github.com/FerroHEALTH/FerroFED/issues/2609)).
- **A member declared in the FHIR form, an mCSD directory or `[registry.members]` has no place for `time_zone`,** so an order over its times without an offset is reported as uncertain ([#2586](https://github.com/FerroHEALTH/FerroFED/issues/2586)).
- **The console's Topology page opens with part of the organisations below its edge.** Move the drawing to see them ([#2589](https://github.com/FerroHEALTH/FerroFED/issues/2589)).

### To v0.0.32, from v0.0.31

A configuration that 0.0.31 accepts starts 0.0.32 unchanged. Two things to
check once:

- **The members you edited in the console** from v0.0.27 up to and
  including v0.0.31. Saving an organisation put its suspended endpoints back
  in service, and adding a node with an id that existed replaced that node.
  Open Revisions and read what each revision saved in the console since
  v0.0.27 changed: an endpoint whose `status` went from `suspended` to
  `active`, and a node that lost endpoints
  ([#2546](https://github.com/FerroHEALTH/FerroFED/issues/2546),
  [#2547](https://github.com/FerroHEALTH/FerroFED/issues/2547)).
- **The volume and the backups of `config.secrets_dir`.** The console said
  in those releases that a secret you type is stored encrypted. The gateway
  writes it as it is to a file only its own account can read, so encrypt
  the volume and its backups
  ([#2554](https://github.com/FerroHEALTH/FerroFED/issues/2554)).

### To v0.0.31, from v0.0.30

A configuration that 0.0.30 accepts starts 0.0.31 unchanged: the release
has no upgrade notes. It changes how the operator console draws its
topology and its tables, and no configuration key. A TLS listener now picks
the key exchange group by its own rank, a post-quantum group first.

### To v0.0.30, from v0.0.29

A configuration that 0.0.29 accepts starts 0.0.30 unchanged: the release
has no upgrade notes. It changes how the operator console's lists and
charts draw, and no configuration key.

### To v0.0.29, from v0.0.28

A configuration that 0.0.28 accepts starts 0.0.29 unchanged: the release
has no upgrade notes. It changes the operator console's pages on a phone
and the dates it writes, and no configuration key.

### To v0.0.28, from v0.0.27

A configuration that 0.0.27 accepts starts 0.0.28 unchanged: the release
has no upgrade notes. v0.0.27 published its crates and no binary, image or
console, so a deployment that runs 0.0.26 follows the notes below for
0.0.27 and then starts 0.0.28.

### To v0.0.27, from v0.0.26

A gateway configuration that 0.0.26 accepts starts 0.0.27 unchanged. The
operator console is a new application, so change its deployment before you
upgrade it:

- Give the console `APP_KEY`, the key Laravel for Rust encrypts its session
  and its pages' history with, for example from `secrets/console.env`
  ([The operator console](operator-console.md)).
- Remove the console's `[server]` and `[admin]` sections from its
  configuration: the console no longer reads them.
- A client of `GET {base}/operator/stored-queries` reads who holds each
  version from `owner` (`store`, `file` or `gateway`), which replaces the
  `read_only` flag (#2459).
- `DocumentReference` searches refuse `bodysite` with a `400`; send IHE
  MADO's `anatomical-region` (#2405).

### Earlier releases

The upgrade notes of every earlier release are the "Upgrade notes" of its
section in the
[changelog](https://github.com/FerroHEALTH/FerroFED/blob/main/CHANGELOG.md).
Move one release at a time, and run each release's `config check` over the
configuration before you start it.

### Unreleased

The pending notes are the `*.upgrade.md` files under
[`changelog.d/`](https://github.com/FerroHEALTH/FerroFED/tree/main/changelog.d),
which the next release lists under its Upgrade notes.
