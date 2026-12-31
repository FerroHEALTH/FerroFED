<!-- SPDX-FileCopyrightText: Cadasto B.V. -->
<!-- SPDX-License-Identifier: BUSL-1.1 -->

# Claims review findings, December 2026

The findings of each claims review held in December 2026, numbered on from
the [findings of October and November](claims-review-2026.md). The method,
and the record of each review release by release, are on the
[claims review](claims-review.md#the-record) page. This page is not legal
advice.

## Findings of 2026-12-04

The review at the v0.0.24 cut. Read in full: `README.md`, `CITATION.cff`,
the information sheet, the claims page, the instructions for use, the
Upgrading page, the audit trail page and the assembled release notes.
Every other page of the book, `SUPPORT.md`, `SECURITY.md`, `llms.txt` and
`README.md` was searched for "v0.0.23", hazard L-07 next to "owner",
"judgement" or "acceptance", the component pins of earlier releases
(`eehrxf` 0.55 to 0.58, `ferrohealth-smart` 0.39, `openehr-*` 0.5),
the Federation Tier release 1.0.1, "not yet offered", "stays open" and
"still open".

Stale or wrong statements, which read as claims about the release a user
runs:

110. The claims page said the access records are kept by your Audit Record
     Repository and named no check of them. The release reads them back
     and pages when one is missing, relabelled or kept for another period,
     which brings hazard L-07 to S3, P1. The page now says so, and that
     who may read a record by its labels stays the repository's alone
     ([#2252](https://github.com/FerroHEALTH/FerroFED/issues/2252)).
111. The Upgrading page had no notes for v0.0.24. It now gives the two
     upgrade notes of the release: the read-back ledger
     `[audit.repository] ledger_file` and the ITI-81 search its credential
     must allow, and version `1.1.0` of the four report stored queries
     ([#2252](https://github.com/FerroHEALTH/FerroFED/issues/2252), [#2192](https://github.com/FerroHEALTH/FerroFED/issues/2192)).

Against Art 28(b), no limitation was left out:
- The instructions for use say the gateway cannot read back whether the
  repository lets only the readers a record's labels allow read it, and
  that you set and check those rules (Annex II, point 3.4).
- The Annex II checklist names points 1.4 and 3.4 as partial, with their
  issues ([#675](https://github.com/FerroHEALTH/FerroFED/issues/675),
  [#799](https://github.com/FerroHEALTH/FerroFED/issues/799)).

No text suggested a use outside the intended purpose, (c).

## Findings of 2026-12-06

The review at the v0.0.25 cut. Read in full: `README.md`, `CITATION.cff`,
the information sheet, the instructions for use, the Upgrading page, the
store page, the hardening checklist and the assembled release notes. Every
other page of the book, `SUPPORT.md`, `SECURITY.md`, `llms.txt` and
`README.md` was searched for "v0.0.24", `sslmode=require`, `ca_file`, the
component pins of earlier releases (`eehrxf` 0.59 to 0.64,
`ferrohealth-smart` 0.40, `openehr-*` 0.6, `fhir-types` 0.7 and 0.8),
`nilknown` and the discharge report's procedure binding.

Stale or wrong statements, which read as claims about the release a user
runs:

112. The Upgrading page had no notes for v0.0.25. It now gives the two
     upgrade notes of the release: `sslmode=verify-full` with
     `sslrootcert` on every PostgreSQL connection string to a host on the
     network, and `[store] ca_file` removed in favour of `sslrootcert`
     ([#2324](https://github.com/FerroHEALTH/FerroFED/issues/2324)).
113. The hardening checklist said the gateway refuses a database
     connection to a host on the network short of `sslmode=verify-full`
     outside the development profile. FerroFED's own store refuses one
     under every profile; the checklist now says so
     ([#2324](https://github.com/FerroHEALTH/FerroFED/issues/2324)).
114. The instructions for use named no maintenance step for the database
     CA. A connection the gateway verifies fails once the database's
     certificate chains to a CA its `sslrootcert` file does not hold, so
     the maintenance table now lists keeping that file current.

Against Art 28(b), no limitation was left out:
- The store page says a loopback host or a Unix socket keeps any
  `sslmode`, because it crosses no network.
- The release notes say the macOS verifier refuses ML-DSA and the Windows
  verifier is untested, and that neither is a release target.

No text suggested a use outside the intended purpose, (c).

## Findings of 2026-12-12

The review at the v0.0.26 cut. Read in full: `README.md`, `CITATION.cff`,
the information sheet, the instructions for use, the Upgrading page, the
store page and the assembled release notes. Every other page of the book,
`SUPPORT.md`, `SECURITY.md`, `llms.txt` and `README.md` was searched for
"v0.0.25", `ca_file`, "PostgreSQL 19", `P-384` and the component pins of
earlier releases (`eehrxf` 0.65, `ferrohealth-smart` 0.41, `openehr-*` 0.8,
`ehds-logging` 0.43 to 0.47).

Stale or wrong statements, which read as claims about the release a user
runs:

115. The Upgrading page gave the notes of v0.0.25 alone. It now says a
     configuration 0.0.25 accepts starts 0.0.26 unchanged, that
     `[store] ca_file` is refused as an unknown key, and that the stores
     run on PostgreSQL 18 as well as 19
     ([#2349](https://github.com/FerroHEALTH/FerroFED/issues/2349),
     [#2373](https://github.com/FerroHEALTH/FerroFED/issues/2373)).
116. The deployment shape page said FerroFED's own store is a schema of a
     PostgreSQL 19 database. The store runs on 18 as well; the page now
     says 18 or 19
     ([#2373](https://github.com/FerroHEALTH/FerroFED/issues/2373)).

Against Art 28(b), no limitation was left out:
- The store page says the store is tested against PostgreSQL 19.0 and
  18.7 and refuses an older server.
- The release notes say the hot-path and loop budgets are enforced on
  PostgreSQL 19 alone, and only reported on 18.

No text suggested a use outside the intended purpose, (c).

## Findings of 2026-12-20

The review at the v0.0.27 cut. Read in full: `README.md`, `CITATION.cff`,
the information sheet, the Upgrading page, the operator console page and
the assembled release notes. Every other page of the book, `SUPPORT.md`,
`SECURITY.md`, `llms.txt` and `README.md` was searched for "v0.0.26",
"FerroUI 0.6", "server-drawn", the console's `[server]` and `[admin]`
sections, and the component pins of earlier releases (`eehrxf` 0.66 to
0.72, `ferrohealth-smart` 0.42 to 0.44, `openehr-*` 0.11).

Stale or wrong statements, which read as claims about the release a user
runs:

117. The Upgrading page gave the notes of v0.0.26 alone. It now says a
     gateway configuration 0.0.26 accepts starts 0.0.27 unchanged, that
     the rebuilt console needs `APP_KEY` and has dropped its
     `[server]` and `[admin]` sections, that the stored-query listing
     names `owner` in place of `read_only`, and that `bodysite` is refused
     ([#2438](https://github.com/FerroHEALTH/FerroFED/issues/2438),
     [#2459](https://github.com/FerroHEALTH/FerroFED/issues/2459),
     [#2405](https://github.com/FerroHEALTH/FerroFED/issues/2405)).

Against Art 28(b), no limitation was left out:
- The README and the operator console page say which console pages are
  built and that the others are planned (#2436).

No text suggested a use outside the intended purpose, (c).

## Findings of 2026-12-21

The review at the v0.0.28 cut. Read in full: `README.md`, `CITATION.cff`,
the information sheet, the Upgrading page, the operator console page, the
performance gate page and the assembled release notes. Every other page of
the book, `SUPPORT.md`, `SECURITY.md`, `llms.txt` and `README.md` was
searched for "v0.0.27", "topology" and the `ferrohealth-perf` pin of earlier
releases (0.26).

Stale or wrong statements, which read as claims about the release a user
runs:

118. The Upgrading page gave the notes of v0.0.27 alone, a release that
     published no binary, image or console. It now says a configuration
     0.0.27 accepts starts 0.0.28 unchanged, and that a deployment on
     0.0.26 follows the notes for 0.0.27 first
     ([#2497](https://github.com/FerroHEALTH/FerroFED/issues/2497)).
119. The performance gate page installed `ferrohealth-perf` 0.26.1 and said
     a request the base answered other than expected is a note. It installs
     0.33.3, under which such a run cannot be judged
     ([#2496](https://github.com/FerroHEALTH/FerroFED/issues/2496)).

Against Art 28(b), no limitation was left out:
- The README and the operator console page say which console pages are
  built and that the others are planned (#2436), and the topology page
  says it draws only what the gateway reports.

No text suggested a use outside the intended purpose, (c).

## Findings of 2026-12-21, v0.0.29

The review at the v0.0.29 cut. Read in full: `README.md`, `CITATION.cff`,
the information sheet, the Upgrading page, the operator console page, the
performance gate page and the assembled release notes. Every other page of
the book, `SUPPORT.md`, `SECURITY.md`, `llms.txt` and `README.md` was
searched for "v0.0.28", the `ferrohealth-perf` pin of the last release
(0.33.3) and the console's dates written in the 12-hour form.

Stale or wrong statements, which read as claims about the release a user
runs:

120. The operator console page said the organisations list shows each
     organisation's median answer time, which a phone no longer draws. It
     now says what each list and the revision history keep on a phone
     ([#2444](https://github.com/FerroHEALTH/FerroFED/issues/2444),
     [#2502](https://github.com/FerroHEALTH/FerroFED/issues/2502)).
121. The performance gate page installed `ferrohealth-perf` 0.33.3 and said
     every base failure leaves a run unjudged. It installs 0.33.4 and says a
     group the base answered only 404 is judged as a new route
     ([#2504](https://github.com/FerroHEALTH/FerroFED/issues/2504)).

Against Art 28(b), no limitation was left out:
- The README and the operator console page say which console pages are
  built and that the others are planned (#2436).

No text suggested a use outside the intended purpose, (c).

## Findings of 2026-12-21, v0.0.30

The review at the v0.0.30 cut. Read in full: `README.md`, `CITATION.cff`,
the information sheet, the Upgrading page, the operator console page and
the assembled release notes. Every other page of the book, `SUPPORT.md`,
`SECURITY.md`, `llms.txt` and `README.md` was searched for "v0.0.29", the
`@ferrohealth/ui` pins of the last two releases (0.24.0 and 0.25.0) and
what a list keeps on a phone.

Stale or wrong statements, which read as claims about the release a user
runs:

122. The operator console page said only the organisations, nodes and
     revisions lists fit a phone, each in its own way. It now says how every
     list fits a phone and what a phone leaves to each item's own page
     ([#2508](https://github.com/FerroHEALTH/FerroFED/issues/2508)).

Against Art 28(b), no limitation was left out:
- The operator console page says a phone leaves some figures to each
  item's own page, and that the console draws only what the gateway reports.

No text suggested a use outside the intended purpose, (c).

## Findings of 2026-12-22, v0.0.31

The review at the v0.0.31 cut. Read in full: `README.md`, `CITATION.cff`,
the information sheet's sections on the manufacturer, the version and the
intended purpose, the Upgrading page's note for the release, the operator
console page and the assembled release notes. Every other page of the book,
`SUPPORT.md`, `SECURITY.md`, `llms.txt` and `README.md` was searched for
"v0.0.30", the `@ferrohealth/ui` pins since the last release (0.26.0 to
0.34.4) and the TLS key exchange groups.

Stale or wrong statements, which read as claims about the release a user
runs:

123. The hardening page said the gateway's listeners fall back to X25519,
     P-256 or P-384, in that order. A listener on rustls 0.23.49 picks by
     its own rank, so the page now says which group a listener takes and
     which its clients leave to the server
     ([#2523](https://github.com/FerroHEALTH/FerroFED/issues/2523)).

124. The operator console page said every list fits a phone and not what
     happens to a table wider than its place. It now says that names wrap,
     that the header row stays in view and that a wider table scrolls
     sideways ([#2537](https://github.com/FerroHEALTH/FerroFED/issues/2537)).

Against Art 28(b), no limitation was left out:
- The operator console page says when a table scrolls sideways, and that
  the console draws only what the gateway reports.

No text suggested a use outside the intended purpose, (c).

## Findings of 2026-12-23, v0.0.32

The review at the v0.0.32 cut. Read in full: `README.md`, `CITATION.cff`,
the information sheet's sections on the manufacturer and the version, the
Upgrading page's note for the release, the operator console page and the
assembled release notes. The whole book, `docs/`, `README.md` and the
console's texts in both languages were searched for a claim that a secret is
encrypted, and the book for the limits of the incident and stored query
lists.

Stale or wrong statements, which read as claims about the release a user
runs:

125. The console's credentials form said that a secret an operator types is
     stored encrypted, from v0.0.27 on. The gateway writes it as it is to a
     file only its own account can read. The form now says that, and the
     hardening and configuration revisions pages ask for an encrypted volume
     and backups
     ([#2554](https://github.com/FerroHEALTH/FerroFED/issues/2554)).

126. The operator console page named no way to change a member, and said
     that every list, table and secret is changed by an import. It now
     describes the forms for members and binding sections
     ([#2548](https://github.com/FerroHEALTH/FerroFED/issues/2548)).

127. The operator console page listed the open incidents without their
     limit. It now says that a replica keeps the last 20 of each kind
     ([#2549](https://github.com/FerroHEALTH/FerroFED/issues/2549)).

Against Art 28(b), two limitations were left out and are now stated: the
unencrypted secret files, and the incidents a replica no longer lists.

No text suggested a use outside the intended purpose, (c).

## Findings of 2026-12-31, v0.0.33

The review at the v0.0.33 cut. Read: the text of the front page,
the changes of the book since v0.0.32, the Limitations sections, the
Upgrading page's note for the release and the assembled release notes. The
whole book and `README.md` were searched for a claim about what a log line
holds and about a patient with more than one EHR at a member.

Stale or wrong statements, which read as claims about the release a user
runs:

128. The integration pages described the FHIR face without the case in which
     nobody could be asked. Up to v0.0.32 it answered `404` or an empty
     list then. They now name the `424` and what an app has to show
     ([#2581](https://github.com/FerroHEALTH/FerroFED/issues/2581)).

129. No page said that an order over times without an offset can be wrong
     when several members answer. The client contract now says it, and the
     registry page names the key that settles it
     ([#2582](https://github.com/FerroHEALTH/FerroFED/issues/2582)).

130. No limitation said that a patient with two EHRs at one member cannot
     be read. The Limitations now do
     ([#2602](https://github.com/FerroHEALTH/FerroFED/issues/2602)).

Against Art 28(b), the last two were limitations left out, and are now
stated.

No text suggested a use outside the intended purpose, (c).
