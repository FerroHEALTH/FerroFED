<!-- SPDX-FileCopyrightText: Cadasto B.V. -->
<!-- SPDX-License-Identifier: BUSL-1.1 -->

# Claims review findings, 2026

The findings of each claims review held in 2026, numbered in one series
across the years. The method, and the record of each review release by
release, are on the [claims review](claims-review.md#the-record) page.
This page is not legal advice.

## Findings of 2026-10-06

Read in full: `README.md`, `SUPPORT.md`, `SECURITY.md`, `llms.txt`,
`CITATION.cff`, the landing page, the book's introduction, the Evaluate
pages written by hand, the self-description section of the client contract,
the README and manifest description of every crate, and the image labels.
Every other page of the book was searched for absolute and security words
(never, always, guarantee, certified, compliant, secure, safe, "never
learns") and each hit read in its paragraph.

Against Art 28(a), a function or property FerroFED lacks:

1. `README.md`, the book's introduction, the landing page and `llms.txt` said
   a client "never learns it was federated". A client reads every member
   with its status in `meta.federation`. Now: a client sends an ordinary
   query with no federation syntax and gets back an ordinary result set
   whose `meta.federation` names each node.
2. `README.md` and the book's introduction said no directly identifying
   identifier "travels to a node". The rule covers every request the gateway
   composes; a body the client writes reaches its node byte for byte (§5.4,
   N22). Now said that way.
3. The landing page's card "No identifier reaches a node", for the same
   reason. Now "No identifier in what the gateway sends a node", with the
   write body named.
4. The landing page credited mutual TLS to a node to v0.0.8. It shipped in
   v0.0.9 (#492).
5. The landing page said the conformance statement "scores every conformance
   point ... against FerroEHR and EHRbase". Some points are deferred with a
   recorded reason, and EHRbase is checked for the node profile only.
6. The landing page's quickstart sent a query with no access token and
   started the gateway with no signing key, so it answered `401`. It now
   writes the key and mints the token as the README does.
7. The README's quickstart sent the body `5820` in place of the query. It
   now reads the query from standard input.

Against Art 28(b), a limitation left out:

8. Nothing listed the limitations a professional user needs before deploying
   FerroFED. The claims page now carries them:
   [Limitations](what-ferrofed-claims.md#limitations).
9. `README.md` claimed ITS-REST 1.1.0 "on both faces" without saying that the
   DEMOGRAPHIC area is not federated and an unserved path answers `501`. Now
   said beside the claim.

Stale or wrong statements, which read as claims about the release a user
runs:

10. `README.md` named v0.0.7 as current and v0.0.8 as unreleased.
11. `llms.txt` named v0.0.8 as on `main`.
12. The claims page listed v0.0.9 as unreleased and its query console as
    planned.
13. The engine's and the console's READMEs listed follow-up forwarding and
    the query console as planned. Both shipped.
14. The client contract said `OPTIONS {base}/` declares no `auth.jwks_uri`
    because the gateway publishes no JWK Set. Every federating gateway
    publishes one and declares it.
15. `CITATION.cff` dated v0.0.9 2026-10-04; its tag and its changelog
    section are of 2026-10-05.

Not fixed here:

16. The `openehr-federation` README says version-identity de-duplication
    "follows in build order"; it shipped in v0.0.6. The text under-claims,
    so Art 28 is not breached. A change to that README is a change to the
    packaged crate and moves its version, which is that crate's own pull
    request.

No text suggested a use outside the intended purpose, (c).

## Findings of 2026-10-15

The review at the v0.0.10 cut. Read in full: `README.md`, `llms.txt`,
`CITATION.cff`, the landing page, the book's introduction, the Evaluate pages
written by hand, the instructions for use, the patient summary page, and the
README and manifest description of `ehds-logging`, `eehrxf` and
`openehr-federation`. Every other page of the book, `SUPPORT.md` and
`SECURITY.md` was searched for "planned" and "yet" next to an issue that is
closed, and for the words of the first review.

Against Art 28(a), a function or property FerroFED lacks: none found.

Against Art 28(b), a limitation left out:

17. The instructions for use did not say that a received document is not
    yet checked in full ([#808](https://github.com/FerroHEALTH/FerroFED/issues/808)), that the terminology rules are not yet
    applied to the summary the gateway writes ([#926](https://github.com/FerroHEALTH/FerroFED/issues/926)), or that behind
    several replicas a follow-up write that names no node can be refused
    ([#641](https://github.com/FerroHEALTH/FerroFED/issues/641)). All three are now listed.

Stale or wrong statements, which read as claims about the release a user
runs:

18. `README.md` described v0.0.10 as being built on `main` and planned the
    reporting procedure and the support period, which ship in it
    ([#762](https://github.com/FerroHEALTH/FerroFED/issues/762), [#763](https://github.com/FerroHEALTH/FerroFED/issues/763)).
19. `llms.txt` said retention by origin and category is planned and the
    gateway does not serve the interoperability component; both ship
    ([#795](https://github.com/FerroHEALTH/FerroFED/issues/795), [#809](https://github.com/FerroHEALTH/FerroFED/issues/809)).
20. The landing page named v0.0.9 as current. It now names v0.0.10 and has
    a card for it.
21. The claims page planned the re-pin to 1.0.0, the reporting procedure
    and the support period for v0.0.10 and listed no v0.0.10 section under
    Shipped.
22. The instructions for use listed the professional's identification and
    the assurance level as missing from the access record ([#742](https://github.com/FerroHEALTH/FerroFED/issues/742)).
23. The regulatory status page planned the Art 14 reporting procedure, the
    support period and the end-of-support notice ([#762](https://github.com/FerroHEALTH/FerroFED/issues/762), [#763](https://github.com/FerroHEALTH/FerroFED/issues/763),
    [#782](https://github.com/FerroHEALTH/FerroFED/issues/782)), and put the remaining EHDS work in the v0.0.10 milestone; it
    is in v0.0.11.
24. The information sheet planned the support period of each release
    ([#763](https://github.com/FerroHEALTH/FerroFED/issues/763)). It now states the end date of 0.0.10.
25. The information sheet's standards table left out the HL7 Europe
    packages, the Xt-EHR models, FHIRconnect and the TLS versions the
    release uses. They are added, held to the pin matrix where it pins
    them.
26. The data-protection page and the threat model said the records are kept
    for no period by origin and category; each record states its period
    ([#795](https://github.com/FerroHEALTH/FerroFED/issues/795)). The data-protection page also planned the serious-incident
    procedure, which is written ([#672](https://github.com/FerroHEALTH/FerroFED/issues/672)).
27. The clinical safety risk file said the gateway does not serve the
    interoperability component, and marked as planned controls that shipped
    ([#742](https://github.com/FerroHEALTH/FerroFED/issues/742), [#722](https://github.com/FerroHEALTH/FerroFED/issues/722), [#663](https://github.com/FerroHEALTH/FerroFED/issues/663), [#687](https://github.com/FerroHEALTH/FerroFED/issues/687), [#688](https://github.com/FerroHEALTH/FerroFED/issues/688), [#734](https://github.com/FerroHEALTH/FerroFED/issues/734),
    [#802](https://github.com/FerroHEALTH/FerroFED/issues/802)). Its review row for 0.0.10 records the update.
28. The patient summary page planned the FHIR Validator lane, which CI runs
    ([#688](https://github.com/FerroHEALTH/FerroFED/issues/688)).
29. This page said the harmonised components are not built; the logging
    component's access record and the interoperability component's FHIR
    face are.
30. The release notes repeated two upgrade notes and two security entries,
    and told an operator to read `GET /health/dependencies`, which v0.0.10
    no longer serves ([#751](https://github.com/FerroHEALTH/FerroFED/issues/751)). The duplicates are merged and the note
    names the operator surface.

Not fixed here: finding 16 stands, and the clinical safety file's X-01
cites server tests planned with [#689](https://github.com/FerroHEALTH/FerroFED/issues/689), which is closed without them.

No text suggested a use outside the intended purpose, (c).

## Findings of 2026-10-15, after the cut

Read against the log work that shipped: the claims review and the clinical safety
risk file.

Stale or wrong statements, which read as claims about the release a user
runs:

31. This page planned the export of the gateway's state for a replacement
    product (Annex II, point 2.6) with
    [#660](https://github.com/FerroHEALTH/FerroFED/issues/660). It shipped
    with [#798](https://github.com/FerroHEALTH/FerroFED/issues/798).
32. The clinical safety risk file held L-07 open until #660, although the
    review of the records with ITI-81 is built and tested. L-07 is re-rated
    and its review row records it.

## Findings of 2026-10-16

The review at the v0.0.11 cut. Read in full: `README.md`, `llms.txt`,
`CITATION.cff`, the landing page, the Evaluate pages written by hand, the
instructions for use, the prescriptions page, the Upgrading page, and the
assembled release notes. Every other page of the book, `SUPPORT.md`,
`SECURITY.md` and the README and manifest description of each crate was
searched for "planned", "not yet" and "v0.0.1" next to an issue that is
closed or a release that has shipped.

Against Art 28(a), a function or property FerroFED lacks:

33. The claims page listed electronic prescriptions and dispensations among
    what v0.0.10 shipped. They ship in v0.0.11 ([#1039](https://github.com/FerroHEALTH/FerroFED/issues/1039), [#1040](https://github.com/FerroHEALTH/FerroFED/issues/1040),
    [#1041](https://github.com/FerroHEALTH/FerroFED/issues/1041), [#1042](https://github.com/FerroHEALTH/FerroFED/issues/1042)), and the bullet moved to a new v0.0.11 section.
34. The instructions for use said the record of a query over many patients'
    data names no patient. Since [#819](https://github.com/FerroHEALTH/FerroFED/issues/819) it names the patients behind the
    `ehr_id`s its rows project, up to a bound, and records only its scope
    otherwise. Now said that way.

Against Art 28(b), a limitation left out:

35. The instructions for use and the claims page did not say that a member
    holding its prescriptions only as openEHR data is not served
    ([FerroHEALTH/FerroBRIDGE#1322](https://github.com/FerroHEALTH/FerroBRIDGE/issues/1322)), that the gateway offers no log access interface of its own
    ([#660](https://github.com/FerroHEALTH/FerroFED/issues/660)), or which settings stay in the file under `config.ui =
    "managed"` and that the console reads one replica at a time. All are
    now listed.

Stale or wrong statements, which read as claims about the release a user
runs:

36. `README.md` named v0.0.10 as current and planned the rest of the
    interoperability component with no word of prescriptions. It now names
    v0.0.11, what it adds, and the planned work by issue.
37. The landing page named v0.0.10 as current and v0.0.11 as planned. It
    now names v0.0.11 and has a card for it.
38. `llms.txt` said every priority category other than the patient summary
    is planned. Prescriptions and dispensations are passed through from the
    members that serve them.
39. The claims page planned for v0.0.11 work that shipped in it or moved to
    v0.0.12 and v0.0.13; the regulatory status page put the remaining EHDS
    issues in the v0.0.11 milestone, left prescriptions out of what the
    interoperability component does, and planned the Annex II checklist and
    the technical documentation, which are written. Each now says where the
    work stands.
40. The configuration page planned the export and import of a revision
    ([#579](https://github.com/FerroHEALTH/FerroFED/issues/579)), which ships.
41. The information sheet listed the HL7 Europe MPD package twice in its
    standards table. It is listed once, and the operator console's OpenID
    Connect sign-in is added beside the standards.
42. The release notes described the console's top bar, navigation and
    system theme as the styling change of [#1037](https://github.com/FerroHEALTH/FerroFED/issues/1037) left them; the new shell
    of [#1075](https://github.com/FerroHEALTH/FerroFED/issues/1075) in the same release replaced all three. The entry now
    describes the styling and points at the shell.
43. The release notes named `fhirconnect` 0.1.111 on `openehr-*` 0.0.86 as
    where the mapping engine moves ([#1028](https://github.com/FerroHEALTH/FerroFED/issues/1028)); the release ships the later
    versions of [#714](https://github.com/FerroHEALTH/FerroFED/issues/714). The entry now says so.

Not fixed here: finding 16 stands.

No text suggested a use outside the intended purpose, (c).

## Findings of 2026-10-24

The review at the v0.0.12 cut. Read in full: `README.md`, `llms.txt`,
`CITATION.cff`, the landing page, the Evaluate pages written by hand, the
instructions for use, the Upgrading page, the configuration revisions page
and the assembled release notes. Every other page of the book,
`SUPPORT.md`, `SECURITY.md` and the README of each crate was searched for
"planned", "not yet", "v0.0.1", `ferrofed-viewer`, `FERROFED_VIEWER` and
`bearer_token` next to an issue that is closed, a release that has shipped
or a name the release removes.

Against Art 28(a), a function or property FerroFED lacks:

44. The Upgrading page says a key is never renamed or removed at once and
    the old key is read for at least one release. v0.0.12 moves the issuer
    policy of `[auth]` to `[trust]`, removes every static bearer token and
    renames the console's `FERROFED_VIEWER__` overrides with no release that
    reads the old keys ([#1174](https://github.com/FerroHEALTH/FerroFED/issues/1174), [#1163](https://github.com/FerroHEALTH/FerroFED/issues/1163), [#1219](https://github.com/FerroHEALTH/FerroFED/issues/1219)). The page now says so
    under the rule, and the upgrade notes list each key.
45. The landing page said v0.0.12 brings the national contact point's
    connector. Its end-to-end test waits on a published FerroPIX image and
    moved to v0.0.13 ([#524](https://github.com/FerroHEALTH/FerroFED/issues/524), [#735](https://github.com/FerroHEALTH/FerroFED/issues/735)). The page now names what v0.0.12
    ships, and the claims page plans the connector for v0.0.13.

Against Art 28(b), a limitation left out:

46. The instructions for use and the configuration revisions page left
    `[trust]` out of the bootstrap core that stays in the file under
    `config.ui = "managed"`; the gateway holds it there beside `[auth]`. Both
    pages now list it.

Stale or wrong statements, which read as claims about the release a user
runs:

47. `README.md` named v0.0.11 as current and planned the logging
    component's log access interface ([#660](https://github.com/FerroHEALTH/FerroFED/issues/660)), which is closed: the records
    are read at the Audit Record Repository with ITI-81. It now names
    v0.0.12, what it adds, and plans the Art 36(1) re-check
    ([#799](https://github.com/FerroHEALTH/FerroFED/issues/799)).
48. The landing page named v0.0.11 as current. It now names v0.0.12 and
    has a card for it.
49. `llms.txt` named only the gateway image, called the gateway's outbound
    authentication "a static credential", and planned the logging
    component's review tools. It now names the console image, says HTTP
    Basic, and says where the records are read.
50. The claims page planned the national contact point's connector for
    v0.0.12 and the log access interface of [#660](https://github.com/FerroHEALTH/FerroFED/issues/660) for v0.0.13; the regulatory
    status page put the remaining EHDS issues in the v0.0.12 milestone,
    planned the logging component's review, retention and export, which are
    built, and listed [#526](https://github.com/FerroHEALTH/FerroFED/issues/526), which is closed. Each now says where the work
    stands, and the claims page has a v0.0.12 section.
51. The release notes described the console as each FerroUI step from
    `ferrohealth-ui` 0.1.3 to 0.3.6 left it, so an entry described a
    theme toggle in the top bar that a later entry removes and named paths
    under `app/ferrofed-viewer/`. The console entries now describe the
    console this release ships, on FerroUI 0.3.6.
52. The release notes' upgrade note for the console said the theme cookie
    keeps its name, which holds only from the first FerroUI 0.3 build on
    `main`; from v0.0.11 it moves from `ferrofed_viewer_theme` to
    `ferrofed_console_theme`, so each operator chooses the theme again. The
    note now says so.
53. The release notes' Removed entry for the Tailwind CSS pin named
    `scripts/release/viewer-tools.sh`, which the rename made
    `scripts/release/console-tools.sh`. The entry now names it.
54. The cybersecurity risk assessment said `deny.toml` holds two
    exceptions and that the console's site build runs a CSS tool. It holds
    one, `paste`, whose OpenVEX statement gives the argument, and the site
    build runs only its WebAssembly tools. Point (a) now says so, with the
    release's full scans.
55. The record held finding 16 as standing at the v0.0.10 and v0.0.11
    reviews. The `openehr-federation` README lost the "follows in build
    order" sentence in the v0.0.10 version bump (commit `ef7e3084`), so the
    finding is closed there.

No text suggested a use outside the intended purpose, (c).

## Findings of 2026-10-25

The review at the v0.0.13 cut. Read in full: `README.md`, `llms.txt`,
`CITATION.cff`, the landing page, the Evaluate pages written by hand, the
instructions for use, the Upgrading page and the assembled release notes.
Every other page of the book, `SUPPORT.md`, `SECURITY.md` and the README
of each crate was searched for "planned", "not yet", "plain gRPC" and the
issues the v0.0.13 milestone closed next to a statement that the work is
still to come.

Against Art 28(b), a limitation left out:

56. The instructions for use said a received document is not yet checked
    in full ([#808](https://github.com/FerroHEALTH/FerroFED/issues/808)), which v0.0.13 builds, and the claims page's list of
    limitations said nothing of the received document. Both now name what
    stays: a constraint the validator cannot evaluate is listed as a
    warning, not refused, and a `required` binding the packages cannot
    decide needs the terminology server.

Stale or wrong statements, which read as claims about the release a user
runs:

57. `README.md` named v0.0.12 as current and planned the national contact
    point's connector ([#524](https://github.com/FerroHEALTH/FerroFED/issues/524)), which v0.0.13 serves. It now names
    v0.0.13 and what it adds.
58. The landing page named v0.0.12 as current and said v0.0.13 continues
    the connector. It now names v0.0.13, has a card for it, and plans
    v0.0.14.
59. The claims page planned for v0.0.13 the connector and the operations
    packaging ([#735](https://github.com/FerroHEALTH/FerroFED/issues/735), [#638](https://github.com/FerroHEALTH/FerroFED/issues/638), [#644](https://github.com/FerroHEALTH/FerroFED/issues/644), [#645](https://github.com/FerroHEALTH/FerroFED/issues/645)), which shipped, beside work the
    v0.0.14 milestone holds. It now has a v0.0.13 section and plans
    v0.0.14.
60. The regulatory status page planned the national route in
    [#524](https://github.com/FerroHEALTH/FerroFED/issues/524) and put the remaining EHDS issues in the v0.0.13 milestone,
    and the rights page called the Art 7(2) route planned. Both now say
    the FHIR face serves a national connector, and the remaining issues are
    in the v0.0.14 milestone.
61. The threat model called the OTLP export plain gRPC with
    [#644](https://github.com/FerroHEALTH/FerroFED/issues/644) open, and left egress to the deployment pending
    [#638](https://github.com/FerroHEALTH/FerroFED/issues/638). An `https://` collector is now reached over TLS with mutual
    TLS on request, and the Kubernetes package's `egress` component
    restricts egress; the row and both residual risks now say so.
62. The clinical safety risk file kept I-03 open on [#808](https://github.com/FerroHEALTH/FerroFED/issues/808) and
    [#1213](https://github.com/FerroHEALTH/FerroFED/issues/1213), both closed by v0.0.13. The release's review row names what
    keeps it open: the medical alert and the functional status, which no
    openEHR content feeds yet.
63. `llms.txt` did not name the national connector the FHIR face serves.
    It now does.

No text suggested a use outside the intended purpose, (c).

## Findings of 2026-10-28

The review at the v0.0.14 cut. Read in full: `README.md`, `llms.txt`,
`CITATION.cff`, the landing page, the Evaluate pages written by hand, the
instructions for use, the Upgrading page and the assembled release notes.
Every other page of the book, `SUPPORT.md`, `SECURITY.md` and the README
of each crate was searched for "planned", "v0.0.14", "cross-reference" and
the issues the v0.0.14 milestone closed next to a statement that the work
is still to come.

Stale or wrong statements, which read as claims about the release a user
runs:

64. `README.md` named v0.0.13 as current. It now names v0.0.14.
65. The landing page named v0.0.13 as current and said v0.0.14 brings
    prescriptions from openEHR medication data
    ([FerroHEALTH/FerroBRIDGE#1322](https://github.com/FerroHEALTH/FerroBRIDGE/issues/1322)), which
    this release does not ship. It now names v0.0.14, has a card for what
    it ships, and plans no prescription mapping in FerroFED.
66. The claims page planned for v0.0.14 the other priority categories and
    the prescription mapping, which move to FerroBRIDGE with the
    interoperability component
    ([#813](https://github.com/FerroHEALTH/FerroFED/issues/813)). It now has
    a v0.0.14 section, says where that work is built, and lists the
    re-checks that wait on the EU apart.
67. The regulatory status page put the remaining EHDS issues in the
    v0.0.14 milestone. It now says which wait on an adopted act and that
    the prescription mapping moves to FerroBRIDGE.
68. `llms.txt` planned the further categories without saying where, and
    did not say the gateway keeps no patient index
    ([#1377](https://github.com/FerroHEALTH/FerroFED/issues/1377)). It now
    says both.

Against Art 28(b), a limitation left out:

69. A draft EU declaration of conformity carried the Annex IV point 4
    statement of conformity under a banner that said only "Not issued".
    The draft now says it claims no conformity, that no conformity
    assessment has been carried out and that the Article 40 testing
    environment does not exist yet
    ([#940](https://github.com/FerroHEALTH/FerroFED/issues/940)).

No text suggested a use outside the intended purpose, (c).

## Findings of 2026-10-30

The review at the v0.0.15 cut. Read in full: `README.md`, `llms.txt`,
`CITATION.cff`, the landing page, the Evaluate pages written by hand, the
instructions for use, the Upgrading page and the assembled release notes.
Every other page of the book, `SUPPORT.md`, `SECURITY.md` and the README
of each crate was searched for "planned", "v0.0.15", "v0.0.16", the
configuration keys and health routes the release renames, and the issues
the v0.0.15 milestone closed next to a statement that the work is still to
come.

Stale or wrong statements, which read as claims about the release a user
runs:

70. `README.md` named v0.0.14 as current. It now names v0.0.15.
71. The landing page named v0.0.14 as current. It now names v0.0.15 and has
    a card for what it ships.
72. The claims page planned the rest of the conformity work for v0.0.15,
    which the v0.0.16 milestone holds
    ([#525](https://github.com/FerroHEALTH/FerroFED/issues/525), [#940](https://github.com/FerroHEALTH/FerroFED/issues/940)). It now has a v0.0.15 section and plans
    v0.0.16, with the gateway half of the categories FerroBRIDGE maps
    ([#1403](https://github.com/FerroHEALTH/FerroFED/issues/1403) to [#1406](https://github.com/FerroHEALTH/FerroFED/issues/1406)).
73. The claims page's v0.0.14 section gave no release date. It now says
    2026-10-28.

Against Art 28(b), a limitation left out:

74. The instructions for use did not say that the gateway keys this
    release moves out of `[server]` are read for one release only. Their
    maintenance table now says FerroFED 0.0.16 refuses them, and the
    Upgrading page has notes for v0.0.15
    ([#1408](https://github.com/FerroHEALTH/FerroFED/issues/1408)).

No text suggested a use outside the intended purpose, (c).

## Findings of 2026-11-05

The review at the v0.0.16 cut. Read in full: `README.md`, `llms.txt`,
`CITATION.cff`, the landing page, the Evaluate pages written by hand, the
instructions for use, the Upgrading page, the new Laboratory reports over
FHIR page and the assembled release notes. Every other page of the book,
`SUPPORT.md`, `SECURITY.md` and the README of each crate was searched for
"planned", "v0.0.16", "v0.0.17", the laboratory report, the map mode, the
configuration keys the release refuses, and the issues the v0.0.16
milestone closed next to a statement that the work is still to come.

Stale or wrong statements, which read as claims about the release a user
runs:

75. `README.md` named v0.0.15 as current. It now names v0.0.16.
76. The landing page named v0.0.15 as current. It now names v0.0.16 and has
    a card for what it ships.
77. The claims page planned discharge reports and imaging for v0.0.16,
    which the v0.0.17 milestone holds
    ([#1405](https://github.com/FerroHEALTH/FerroFED/issues/1405), [#1406](https://github.com/FerroHEALTH/FerroFED/issues/1406)). It now has a v0.0.16 section and
    plans them for v0.0.17.
78. The information sheet named `eehrxf` `=0.1.142`, and the pin matrix
    named `eehrxf`, `fhirconnect`, `openehr-mapping-core` and
    `ferrobridge-validator` at the versions before #1551 and #1590, behind
    the root `Cargo.toml`. Both now name the pins the release builds with.
79. The information sheet had no row for the HL7 Europe Laboratory Report
    package and said the gateway serves only the patient summary and
    serves prescriptions only through members that serve them. It now lists
    the package, says the gateway serves laboratory reports, and names the
    map mode.

Against Art 28(b), a limitation left out:

80. The instructions for use did not say that a console whose `[oidc]`
    names `issuer` alone needs the identity provider reachable at its
    start. Their maintenance table now says so, and the Upgrading page has
    the note for v0.0.16 ([#1504](https://github.com/FerroHEALTH/FerroFED/issues/1504)).
81. The instructions for use described the laboratory reports the gateway
    writes and not the reports a member serves itself, which are listed as
    the member holds them. Their limitations now link the new page
    ([#1404](https://github.com/FerroHEALTH/FerroFED/issues/1404)).

No text suggested a use outside the intended purpose, (c).

## Findings of 2026-11-09

The review at the v0.0.17 cut. Read in full: `README.md`, `llms.txt`,
`CITATION.cff`, the landing page, the Evaluate pages written by hand, the
instructions for use, the Upgrading page, the Discharge reports and Imaging
reports over FHIR pages and the assembled release notes. Every other page of
the book, `SUPPORT.md`, `SECURITY.md` and the README of each crate was
searched for "planned", "v0.0.17", "v0.0.18", the discharge and imaging
reports, the national contact point, the configuration keys the release
refuses, and the issues the v0.0.17 milestone closed next to a statement
that the work is still to come.

Stale or wrong statements, which read as claims about the release a user
runs:

82. `README.md` and the landing page named v0.0.16 as current. Both now
    name v0.0.17, and the landing page has a card for what it ships.
83. The release notes, the information sheet and the Receiving a document
    page said the gateway receives imaging reports. The component maps
    them, but a `Medical-Imaging` `[[fhir.receive]]` entry refuses the start
    until the gateway's package set holds the imaging package's dependency
    closure ([#1716](https://github.com/FerroHEALTH/FerroFED/issues/1716)). The notes, the sheet's table of the categories
    received and the page now say so, and the Annex II checklist's point
    2.2 no longer counts imaging.
84. The claims page planned discharge reports and imaging for v0.0.17 and
    cited their closed issues as remaining work. It now has a v0.0.17
    section and plans the receipt of an imaging report for v0.0.18.
85. The regulatory status page, the rights page and the Chapter III record
    named discharge reports and imaging as a gap with no interface, citing
    #1405 and #1406, both closed. They now say what is served and received,
    and cite [#1716](https://github.com/FerroHEALTH/FerroFED/issues/1716) and [#1794](https://github.com/FerroHEALTH/FerroFED/issues/1794).
86. The MyHealth@EU self-assessment rows 08 and 08.01 said the face serves
    no laboratory, discharge or imaging document. They are marked
    `not-assessed` until they are read again against the catalogue
    ([#1795](https://github.com/FerroHEALTH/FerroFED/issues/1795)).
87. The pin matrix named `ihe-atna` and `ehds-logging` at 0.4.0, behind the
    root `Cargo.toml` at 0.8.0. It now names the pins the release builds
    with, and the information sheet adds the HL7 Europe Imaging Report and
    Hospital Discharge Report packages.
88. The Receiving a document page and the clinical safety review of
    2026-11-06 left the rating of a received discharge or imaging report's
    lost content to #1405 and #1406, which closed with the served reports
    rated and the received ones not. The page and the release's review row
    now say the rating is open ([#1794](https://github.com/FerroHEALTH/FerroFED/issues/1794)).

Against Art 28(b), a limitation left out:

89. The instructions for use said imaging and discharge reports are neither
    produced nor received. Their limitations now say what the gateway
    writes, lists and receives of each, with hazards I-19 and I-20 and the
    imaging receipt that waits.
90. The instructions for use did not name the keys 0.0.17 refuses. Their
    maintenance table now does, with the Upgrading page's notes for v0.0.17.
91. The instructions for use did not name the backup of FerroFED's own
    store or the rotation of a node grant's private key, both new with this
    release. Their maintenance table now names both.

No text suggested a use outside the intended purpose, (c).

## Findings of 2026-11-11

The review at the v0.0.19 cut. Read in full: `README.md`, `CITATION.cff`,
the information sheet, the claims page, the instructions for use, the
Upgrading page, the clinical safety risk file's hazards I-20 to I-22 and
the assembled release notes. Every other page of the book and `README.md`
was searched for "planned", "v0.0.18", "v0.0.19", the imaging report's
receipt, the FerroPIX and `ferrohealth-smart` versions and the keys the
release moves, next to a statement that the work is still to come.

Stale or wrong statements, which read as claims about the release a user
runs:

92. The information sheet said the gateway receives each category but the
    imaging report. It now says each is received, as its table of the
    categories received already did
    ([#1716](https://github.com/FerroHEALTH/FerroFED/issues/1716)).
93. The claims page had no section for the release. It now has one for
    v0.0.19.
94. Hazard I-22 named the declaration of what a received imaging report
    loses as planned. The risk file now names it as a control in place,
    every loss declared to the sender, and keeps the hazard open at S4, P3
    because no reader of the member's record is told
    ([#1827](https://github.com/FerroHEALTH/FerroFED/issues/1827), [#1838](https://github.com/FerroHEALTH/FerroFED/issues/1838)).

Against Art 28(b), a limitation left out:

95. The instructions for use did not name the keys 0.0.19 moves, or that
    the keys 0.0.18 refused by name are now refused as unknown keys. Their
    maintenance table now does, with the Upgrading page's notes for
    v0.0.19.

No text suggested a use outside the intended purpose, (c).

## Findings of 2026-11-12

The review at the v0.0.20 cut. Read in full: `README.md`, `CITATION.cff`,
the information sheet, the claims page, the instructions for use, the
Upgrading page, the page on receiving documents, the onward credentials
page, the clinical safety risk file's hazards I-21 and I-22 and L-03 and
L-04, and the assembled release notes. Every other page of the book and
`README.md` was searched for "planned", "v0.0.19", "v0.0.20", FerroEHR
5.6, a Basic user at a node, the IUA extension and `authorization_details`,
the performing organization, the `eehrxf`, `ehds-logging`, FerroPIX and
`ferrohealth-smart` versions and the keys the release removes, next to a
statement that the work is still to come.

Stale or wrong statements, which read as claims about the release a user
runs:

96. The information sheet named the interoperability component as `eehrxf`
    0.3.2, and seven rows of `docs/VERSIONS.md` named the component and
    audit crates of releases ago. Both now name the root `Cargo.toml`
    requirements, `eehrxf` 0.7.0 among them, and `scripts/checks/versions.sh`
    fails when one drifts again
    ([#1874](https://github.com/FerroHEALTH/FerroFED/issues/1874)).
97. The instructions for use and the page on receiving documents said a
    received imaging report keeps its performing organization only in the
    original document, and that the answer names none of a received
    report's losses. Both now say the organization reaches the member's
    composition and each loss is declared to the sender and told to no
    reader of the member's record
    ([#1827](https://github.com/FerroHEALTH/FerroFED/issues/1827), [#1860](https://github.com/FerroHEALTH/FerroFED/issues/1860)).
98. The release notes said a deployment adds a FerroEHR node's `persons`
    issuers "from this release" without naming the release. They and the
    onward credentials page now name v0.0.20 as the first FerroFED release
    that reaches a FerroEHR node under the caller
    ([#1615](https://github.com/FerroHEALTH/FerroFED/issues/1615)).
99. The claims page had no section for the release. It now has one for
    v0.0.20.

Against Art 28(b), a limitation left out:

100. The instructions for use did not name the `[auth.issuer.<name>.attributes]` table
     a purpose-of-use issuer needs from 0.0.20, the imaging template it
     needs, or that the keys 0.0.19 refused by name are now refused as
     unknown keys. Their maintenance table now does, with the Upgrading
     page's notes for v0.0.20.

No text suggested a use outside the intended purpose, (c).

## Findings of 2026-11-25

The review at the v0.0.21 cut. Read in full: `README.md`, `CITATION.cff`,
the information sheet, the claims page, the instructions for use, the
Upgrading page, the client authentication, Behind FerroSMART, patient
grants, onward credentials, receiving documents and store pages, and the
assembled release notes. Every other page of the book and `README.md` was
searched for "persons", "patients", "machines", "preset",
`first_party_clients`, `delegates`, `act_represents_patient`, "PostgreSQL
18", "v0.0.20" and "v0.0.21", next to a statement that the work is still to
come.

Stale or wrong statements, which read as claims about the release a user
runs:

101. The client authentication, Behind FerroSMART, patient grants, onward
     credentials, production and consent pages, the configuration examples
     and compose described the issuer kinds, presets and client lists the
     one-registry `ferrohealth-smart` 0.34 removed. They now describe an
     issuer table naming only its `issuer`, with `kind = "federation"` for
     another party's issuer
     ([#1946](https://github.com/FerroHEALTH/FerroFED/issues/1946)).
102. The pending upgrade notes and the Upgrading page told an operator to
     rename `profile` to `preset` and move the client lists into the profile
     table, steps the same release then removed. They now say to delete
     them ([#1946](https://github.com/FerroHEALTH/FerroFED/issues/1946)).
103. The store page and `docs/VERSIONS.md` named PostgreSQL 18 for
     FerroFED's own store. Both now name PostgreSQL 19, which its tests run
     ([#1941](https://github.com/FerroHEALTH/FerroFED/issues/1941)).
104. The claims page had no section for the release. It now has one for
     v0.0.21.

Against Art 28(b), no limitation was left out: the instructions for use
name the keys 0.0.21 removes, the audit spool to drain before the upgrade
and PostgreSQL 19 for the store in their maintenance table, with the
Upgrading page's notes for v0.0.21.

No text suggested a use outside the intended purpose, (c).

## Findings of 2026-11-26

The review at the v0.0.22 cut. Read in full: `README.md`, `CITATION.cff`,
the information sheet, the claims page, the instructions for use, the
Upgrading page, the MyHealth@EU self-assessment, the patient summary,
discharge report and vaccination history pages, the store page and the
assembled release notes. Every other page of the book and `README.md` was
searched for "v0.0.21", "9.1.1", "Core 1.0.0", "FerroPIX 0.0.", "PostgreSQL
18", "partly met", "not yet" and the FerroPIX issuer keys the quickstart
dropped, next to a statement that the work is still to come.

Stale or wrong statements, which read as claims about the release a user
runs:

105. The claims page had no section for the release. It now has one for
     v0.0.22.
106. The pending upgrade notes did not say that a written discharge report
     now needs the terminology server of `[eehrxf.terminology]`, without
     which each is listed unavailable. The release notes, the Upgrading
     page and the instructions for use now say so
     ([#1962](https://github.com/FerroHEALTH/FerroFED/issues/1962)).
107. The Upgrading page had no notes for v0.0.22. It now gives the id key
     the FHIR face requires, the libpq `options` a pooler must pass on and
     the terminology server of finding 106
     ([#1976](https://github.com/FerroHEALTH/FerroFED/issues/1976), [#2004](https://github.com/FerroHEALTH/FerroFED/issues/2004)).

Against Art 28(b), no limitation was left out: the MyHealth@EU
self-assessment names the five binding rows still partly met, and the
instructions for use name the key, the pooler setting and the terminology
server 0.0.22 asks for in their maintenance table, with the Upgrading
page's notes for v0.0.22.

No text suggested a use outside the intended purpose, (c).

## Findings of 2026-11-30

The review at the v0.0.23 cut. Read in full: `README.md`, `CITATION.cff`,
the information sheet, the claims page, the instructions for use, the
Upgrading page, the receiving-documents page, the laboratory reports page
and the assembled release notes. Every other page of the book, `SUPPORT.md`,
`SECURITY.md`, `llms.txt` and `README.md` was searched for "v0.0.22", the
hazards I-16, I-18, I-21 and I-22 next to "open" or "not offered", the
component pins of earlier releases (`eehrxf` 0.45 to 0.54, `fhir-types` 0.2
to 0.5, `openehr-*` 0.5.0 to 0.5.2, `jiff` 0.2, `ferrohealth-smart` 0.30 to
0.38), "not yet offered", "stays open" and "still open".

Stale or wrong statements, which read as claims about the release a user
runs:

108. The claims page said hazard I-16 of the clinical safety risk file was
     open. #2139 closed it at S4, P1, with each element a received
     laboratory report's composition does not carry named in its Comment.
     The page now says I-16 and I-18 are closed
     ([#2139](https://github.com/FerroHEALTH/FerroFED/issues/2139)).
109. The Upgrading page had no notes for v0.0.23. It now gives the four
     upgrade notes of the release: the terminology server a map-mode
     prescription member needs, the discharge report template v1.1.0, the
     laboratory report template the receiving member needs, and the
     revocation service a root of `trust_roots_file` needs
     ([#2035](https://github.com/FerroHEALTH/FerroFED/issues/2035), [#2124](https://github.com/FerroHEALTH/FerroFED/issues/2124)).

Against Art 28(b), no limitation was left out:
- The instructions for use and the claims page say that the logging
  component's records are kept and limited to their readers at your Audit
  Record Repository (Annex II, points 3.3 and 3.4), the deployment control
  hazard L-07 rests on. The clinical safety risk file and point 1.1 of the
  Annex II checklist say its residual risk awaits the owner's acceptance.
- The MyHealth@EU self-assessment names each row still partly met, eight
  of them pending a reading of the catalogue
  ([#2161](https://github.com/FerroHEALTH/FerroFED/issues/2161)) and row
  15.01 on an upstream report, and the imaging report the MyHealth@EU
  imaging guide cannot hold valid, its DiagnosticReport profile slicing one
  extension twice
  ([#2246](https://github.com/FerroHEALTH/FerroFED/issues/2246)).
- The laboratory reports page says a member's `KDS_Laborbericht` composition
  is read only with that template named as a parent.

No text suggested a use outside the intended purpose, (c).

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
