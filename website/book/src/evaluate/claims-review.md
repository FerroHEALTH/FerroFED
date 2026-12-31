<!-- SPDX-FileCopyrightText: Cadasto B.V. -->
<!-- SPDX-License-Identifier: BUSL-1.1 -->

# Claims review

FerroFED's manufacturer reviews what its public texts claim, once per
release, against two provisions of Regulation (EU) 2025/327 on the European
Health Data Space. This page is the method, the record of each review, and
the assessment of the features that could burden access to health data.
Every quotation is from the Official Journal text, vendored at
[`docs/specs/eu-ehds/reg-eu-2025-327-en.xhtml`](https://github.com/FerroHEALTH/FerroFED/blob/main/docs/specs/eu-ehds/reg-eu-2025-327-en.xhtml).
This page is not legal advice.

## What the Regulation asks

Art 28 forbids, "in the information sheet, instructions for use or other
information accompanying EHR systems, and in the advertising of EHR systems",
any text or sign that may mislead the professional user "with regard to their
intended purpose, interoperability and security" by:

- "(a) ascribing functions and properties to the EHR system which it does
  not have;"
- "(b) failing to inform the professional user of likely limitations related
  to interoperability or security features of the EHR system in relation to
  its intended purpose;"
- "(c) suggesting uses for the EHR system other than those stated to form
  part of the intended purpose in the technical documentation."

Annex II, point 2.5: "The harmonised software components of an EHR system
shall not include features that prohibit, restrict or place an undue burden
on authorised access, personal electronic health data sharing or use of
personal electronic health data for permitted purposes." Art 7(1) gives a
person the right to have their data transmitted to another healthcare
provider "without hindrance from the healthcare provider or from the
manufacturers of the systems used by that healthcare provider".

## How a review is done

The review reads every public text: `README.md`, `SUPPORT.md`, `SECURITY.md`,
`llms.txt` and `CITATION.cff`; every page of this book; the front page at
<https://ferrofed.eu>; the README and the manifest description of each crate;
and the title, description and labels of both container images. Each
statement about FerroFED's intended purpose, interoperability or security is
held to three questions, one per point of Art 28:

1. Does a release ship it, and does a test hold it? A statement that
   ascribes more is rewritten, (a).
2. Does it leave out a limitation a professional user would need? The
   limitation goes on the [Limitations](what-ferrofed-claims.md#limitations)
   list and next to the statement, (b).
3. Does it suggest a use outside the
   [intended purpose](regulatory-status.md#intended-purpose)? It is
   rewritten, (c).

A review runs before every release cut (`docs/release.md`, Before the tag),
and adds a row to the record below, with its findings on the page of its
year. A finding that is not about a claim, such as a broken command, is
fixed in the same change.

## The record

| Release | Reviewed on | Texts read | Findings | Fixed in |
|---|---|---|---|---|
| v0.0.10 | 2026-10-06 | [see its findings](claims-review-2026.md#findings-of-2026-10-06) | [16](claims-review-2026.md#findings-of-2026-10-06) | [#674](https://github.com/FerroHEALTH/FerroFED/issues/674), except finding 16 |
| v0.0.10 | 2026-10-15 | [see its findings](claims-review-2026.md#findings-of-2026-10-15) | [17 to 30](claims-review-2026.md#findings-of-2026-10-15) | the v0.0.10 version bump, except finding 16, which stands |
| v0.0.11 | 2026-10-15 | the claims review and the clinical safety risk file | [31 and 32](claims-review-2026.md#findings-of-2026-10-15-after-the-cut) | [#962](https://github.com/FerroHEALTH/FerroFED/issues/962) |
| v0.0.11 | 2026-10-16 | [see its findings](claims-review-2026.md#findings-of-2026-10-16) | [33 to 43](claims-review-2026.md#findings-of-2026-10-16) | the v0.0.11 version bump, except finding 16, which stands |
| v0.0.12 | 2026-10-24 | [see its findings](claims-review-2026.md#findings-of-2026-10-24) | [44 to 55](claims-review-2026.md#findings-of-2026-10-24) | the v0.0.12 version bump |
| v0.0.13 | 2026-10-25 | [see its findings](claims-review-2026.md#findings-of-2026-10-25) | [56 to 63](claims-review-2026.md#findings-of-2026-10-25) | the v0.0.13 version bump |
| v0.0.14 | 2026-10-28 | [see its findings](claims-review-2026.md#findings-of-2026-10-28) | [64 to 69](claims-review-2026.md#findings-of-2026-10-28) | the v0.0.14 version bump |
| v0.0.15 | 2026-10-30 | [see its findings](claims-review-2026.md#findings-of-2026-10-30) | [70 to 74](claims-review-2026.md#findings-of-2026-10-30) | the v0.0.15 version bump |
| v0.0.16 | 2026-11-05 | [see its findings](claims-review-2026.md#findings-of-2026-11-05) | [75 to 81](claims-review-2026.md#findings-of-2026-11-05) | the v0.0.16 version bump |
| v0.0.18 | 2026-11-10 | [see its findings](claims-review-2026.md#findings-of-2026-11-09) | [82 to 91](claims-review-2026.md#findings-of-2026-11-09) | the version bump of v0.0.17, tagged and never released, re-cut as v0.0.18 |
| v0.0.19 | 2026-11-11 | [see its findings](claims-review-2026.md#findings-of-2026-11-11) | [92 to 95](claims-review-2026.md#findings-of-2026-11-11) | the v0.0.19 version bump |
| v0.0.20 | 2026-11-12 | [see its findings](claims-review-2026.md#findings-of-2026-11-12) | [96 to 100](claims-review-2026.md#findings-of-2026-11-12) | the v0.0.20 version bump |
| v0.0.21 | 2026-11-25 | [see its findings](claims-review-2026.md#findings-of-2026-11-25) | [101 to 104](claims-review-2026.md#findings-of-2026-11-25) | the v0.0.21 version bump |
| v0.0.22 | 2026-11-26 | [see its findings](claims-review-2026.md#findings-of-2026-11-26) | [105 to 107](claims-review-2026.md#findings-of-2026-11-26) | the v0.0.22 version bump |
| v0.0.23 | 2026-11-30 | [see its findings](claims-review-2026.md#findings-of-2026-11-30) | [108 and 109](claims-review-2026.md#findings-of-2026-11-30) | the v0.0.23 version bump |
| v0.0.24 | 2026-12-04 | [see its findings](claims-review-2026-12.md#findings-of-2026-12-04) | [110 and 111](claims-review-2026-12.md#findings-of-2026-12-04) | the v0.0.24 version bump |
| v0.0.25 | 2026-12-06 | [see its findings](claims-review-2026-12.md#findings-of-2026-12-06) | [112 to 114](claims-review-2026-12.md#findings-of-2026-12-06) | the v0.0.25 version bump |
| v0.0.26 | 2026-12-12 | [see its findings](claims-review-2026-12.md#findings-of-2026-12-12) | [115 and 116](claims-review-2026-12.md#findings-of-2026-12-12) | the v0.0.26 version bump |
| v0.0.27 | 2026-12-20 | [see its findings](claims-review-2026-12.md#findings-of-2026-12-20) | [117](claims-review-2026-12.md#findings-of-2026-12-20) | the v0.0.27 version bump |
| v0.0.28 | 2026-12-21 | [see its findings](claims-review-2026-12.md#findings-of-2026-12-21) | [118 and 119](claims-review-2026-12.md#findings-of-2026-12-21) | the v0.0.28 version bump |
| v0.0.29 | 2026-12-21 | [see its findings](claims-review-2026-12.md#findings-of-2026-12-21-v0029) | [120 and 121](claims-review-2026-12.md#findings-of-2026-12-21-v0029) | the v0.0.29 version bump |
| v0.0.30 | 2026-12-21 | [see its findings](claims-review-2026-12.md#findings-of-2026-12-21-v0030) | [122](claims-review-2026-12.md#findings-of-2026-12-21-v0030) | the v0.0.30 version bump |
| v0.0.31 | 2026-12-22 | [see its findings](claims-review-2026-12.md#findings-of-2026-12-22-v0031) | [123 and 124](claims-review-2026-12.md#findings-of-2026-12-22-v0031) | the v0.0.31 version bump |
| v0.0.32 | 2026-12-23 | [see its findings](claims-review-2026-12.md#findings-of-2026-12-23-v0032) | [125 to 127](claims-review-2026-12.md#findings-of-2026-12-23-v0032) | the v0.0.32 version bump |
| v0.0.33 | 2026-12-31 | [see its findings](claims-review-2026-12.md#findings-of-2026-12-31-v0033) | [128 to 130](claims-review-2026-12.md#findings-of-2026-12-31-v0033) | the v0.0.33 version bump |

## Annex II, point 2.5

Point 2.5 binds the harmonised software components, which are partly built
([Regulatory status](regulatory-status.md#what-is-built-and-what-is-planned)).
The patient summary of the FHIR face runs on the same query path, and the
rest of the interoperability component is planned on it
([#522](https://github.com/FerroHEALTH/FerroFED/issues/522)), so the features
of that path that can stop or delay an answer are assessed here, with Art
7(1), which names the manufacturers of the systems a healthcare provider
uses. The [Annex II checklist](annex-ii.md) takes its reasoning for point
2.5 from this section.

### The completeness default

A federated query is all-or-nothing by default: when a member that was asked
does not answer, the query fails `504` or `424` with no rows, and
`meta.federation` names every member with its status (§11.4, N37). A client
that accepts a partial answer asks for one per request with
`openEHR-federation-completeness: partial`, and gets the rows of the members
that answered, with every missing member named
([Completeness](../operate/queries-and-areas.md#completeness)).

**Assessment: no undue burden.** The default is the one the Federation Tier
specification requires (N37), and it keeps a clinician from reading part of a
record as the whole of it, which Annex II, point 1.1, asks of an EHR system
("does not put at risk patient safety"). Access is not withheld: the partial
answer is one header away, and both answers name what is missing. Two
settings can turn the default into a burden, and the
[instructions for use](../operate/instructions-for-use.md#configuration-for-a-deployment-in-the-eu)
say so:

- `[federation] best_effort = false` withdraws the partial answer, so one
  silent member blocks every answer. Keep the default, `true`.
- A node's consent refusal fails the query `424` until its codes are listed
  in `consent_refusal_codes` ([Consent](../operate/consent.md)). List them for
  every node that refuses on consent.

### The budgets

A member's request has `per_node_timeout` (10 seconds by default) and the
whole fan-out `overall_timeout` (25 seconds); a client may shorten the
wait, never lengthen it
([Timeouts](../operate/queries-and-areas.md#timeouts)). The gateway serves at
most `max_concurrent_requests` at once and answers `503` with `Retry-After`
past it, may rate-limit each caller with `429` and `Retry-After`, and sends a
member at most `max_in_flight_per_node` requests at once
([Overload protection](../operate/overload.md)).

**Assessment: no undue burden.** The budgets bound how long one request or
one slow member can hold the gateway, so one caller cannot take access away
from the others. Every limit is configurable, the time budget is declared in
`OPTIONS {base}/`, the per-caller rate is off by default and the same for
every caller, and a refused request gets a status and a `Retry-After` that
say when to try again. A deployment that sets the limits below what its
members need can delay access; the instructions for use give the
[sizing](../operate/instructions-for-use.md#sizing).

### The consent pre-filter

The pre-filter is optional and off by default. It leaves out a member only
where the consent service denies the request, which carries out a
restriction the person chose (Art 8). When the consent service cannot answer,
every candidate is asked and each node checks consent itself (§13.2.1, N27a)
([Consent](../operate/consent.md)).

**Assessment: no undue burden.** The pre-filter removes access only where the
person restricted it, and its outage never blocks an answer. A deployment in
the EU sets `[federation.consent] disclose = false`, so an exclusion is not
shown to the healthcare provider
([Withholding consent exclusions](../operate/consent-exclusions.md)).

### Art 7(1): transmission without hindrance

FerroFED holds no clinical data of its own: a record stays at the member CDR
that holds it. A write goes, as the client sent it, to the member that
controls the record, or for a new object to the member the client names
(§12.4, N22, N23), and a routed read comes back as the node answered. The
gateway adds no fee, no export limit and no format of its own to either.
Exporting the gateway's own state for a replacement product is Annex II,
point 2.6: an operator exports the routing state the gateway learned with
`POST /admin/identity-state/export`
([Exporting the identity state](../operate/identity-state-export.md)), and
the access records are exported from the Audit Record Repository.
