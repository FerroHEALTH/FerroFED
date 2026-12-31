<!-- SPDX-FileCopyrightText: Cadasto B.V. -->
<!-- SPDX-License-Identifier: BUSL-1.1 -->

# Information sheet

Regulation (EU) 2025/327 on the European Health Data Space (the EHDS
Regulation) has every EHR system "accompanied by an information sheet that
includes concise, complete, correct and clear information that is relevant,
accessible and comprehensible to professional users" (Art 38(1)), free of
charge for the user (Art 30(1)(d)). This page is that sheet for FerroFED.
Each section answers one point of Art 38(2). The
[instructions for use](../operate/instructions-for-use.md) are the other
document Art 30(1)(d) asks for.

Art 38(3) lets a manufacturer enter the same information into the EU
database of Art 49 in place of supplying the sheet. The data that database
holds is set by a delegated act under Art 49(4) that is not adopted, so the
sheet is supplied here. Every quotation is from the Official Journal text,
vendored at
[`docs/specs/eu-ehds/reg-eu-2025-327-en.xhtml`](https://github.com/FerroHEALTH/FerroFED/blob/main/docs/specs/eu-ehds/reg-eu-2025-327-en.xhtml).

## (a) The manufacturer

Art 38(2)(a): "the identity, registered trade name or registered trademark,
and contact details of the manufacturer and, where applicable, of its
authorised representative".

| | |
|---|---|
| Manufacturer | Cadasto B.V. |
| Postal address | Comeniusstraat 2d, 1817 MS Alkmaar, The Netherlands |
| Single point of contact | [info@cadasto.com](mailto:info@cadasto.com) |
| Website | <https://www.cadasto.com/contact/> |
| Authorised representative | none: Art 31(1) asks for one only of a manufacturer "established outside of the Union" |

The running gateway names the same details in `GET {base}/`,
`OPTIONS {base}/`, its startup banner and `ferrofed --version`
([Complaints and incidents](post-market.md#the-manufacturer)).

## (b) Name, version and date of release

Art 38(2)(b): "the name and version of the EHR system and date of its
release".

The EHR system is **FerroFED**. This sheet describes FerroFED 0.0.33,
released on 2027-01-01. It ships as these forms:

- the gateway image `ghcr.io/ferrohealth/ferrofed`, for Linux on `x86_64`
  and `aarch64`;
- the gateway binary `ferrofed`, for Linux on `x86_64` and `aarch64`, on
  glibc and on musl;
- the operator console image `ghcr.io/ferrohealth/ferrofed-console`;
- the source code, under the Business Source License 1.1
  ([Licensing](licensing.md)).

Each release lists its changes in the
[changelog](https://github.com/FerroHEALTH/FerroFED/blob/main/CHANGELOG.md),
and `ferrofed --version` prints the version a binary is. The book on the
main branch also documents changes merged since the release above; the
changelog's `[Unreleased]` section lists them, and the next release carries
them. From FerroFED 0.0.10 on, the sheet of a release is this page at that
release's tag.

Each release from 0.0.10 on carries its own copy of this sheet and of the
[instructions for use](../operate/instructions-for-use.md): the Markdown
source of both pages at the tag, plain text a screen reader reads, attached
to the release on
[the releases page](https://github.com/FerroHEALTH/FerroFED/releases) as
`ferrofed-vX.Y.Z-information-sheet.md` and
`ferrofed-vX.Y.Z-instructions-for-use.md`. The gateway and console images
of the release name the download address of each copy in their labels
`eu.ferrofed.information-sheet` and `eu.ferrofed.instructions-for-use`,
which `docker image inspect` prints. The links inside a copy are relative
to this book.

Once the manufacturer issues it, a release also carries its EU declaration
of conformity (Art 39, with the content of Annex IV) as
`ferrofed-vX.Y.Z-eu-declaration-of-conformity.md`. No release carries one
yet; the
[technical documentation](technical-documentation.md#the-eu-declaration-of-conformity)
says what it holds and what it waits on.

| Release | Date |
|---|---|
| 0.0.33 | 2027-01-01 |
| 0.0.32 | 2026-12-23 |
| 0.0.31 | 2026-12-22 |
| 0.0.30 | 2026-12-21 |
| 0.0.29 | 2026-12-21 |
| 0.0.28 | 2026-12-21 |
| 0.0.27 | 2026-12-20 |
| 0.0.26 | 2026-12-12 |
| 0.0.25 | 2026-12-06 |
| 0.0.24 | 2026-12-04 |
| 0.0.23 | 2026-11-30 |
| 0.0.22 | 2026-11-27 |
| 0.0.21 | 2026-11-25 |
| 0.0.20 | 2026-11-12 |
| 0.0.19 | 2026-11-11 |
| 0.0.18 | 2026-11-10 |
| 0.0.16 | 2026-11-05 |
| 0.0.15 | 2026-10-30 |
| 0.0.14 | 2026-10-28 |
| 0.0.13 | 2026-10-25 |
| 0.0.12 | 2026-10-24 |
| 0.0.11 | 2026-10-16 |
| 0.0.10 | 2026-10-15 |
| 0.0.9 | 2026-10-05 |
| 0.0.8 | 2026-10-04 |
| 0.0.7 | 2026-10-03 |
| 0.0.6 | 2026-10-03 |
| 0.0.3 | 2026-10-02 |
| 0.0.1 | 2026-10-01 |
| 0.0.1-rc.1, a pre-release | 2026-10-01 |

## (c) Intended purpose

Art 38(2)(c): "the intended purpose of the EHR system".

FerroFED is a federation gateway intended by its manufacturer to be used by
healthcare providers when providing patient care. A clinician's application
sends it an ordinary AQL query about a patient. FerroFED resolves the
patient to a record at each openEHR clinical data repository (CDR) of a
federation, asks each CDR for its part of the answer, and returns one answer
that names the CDR each row came from. It routes the follow-up reads and
writes of that answer to the CDR that holds the record. It holds no clinical
data of its own.

The users are healthcare providers and their health professionals, through
the client applications they use in patient care, and the operator who
configures a deployment. FerroFED offers patients no access service of its
own. The full statement, and the classification as an EHR system under Art
2(2)(k), are on [Regulatory status](regulatory-status.md#intended-purpose).

## (d) The categories of data

Art 38(2)(d): "the categories of electronic health data that the EHR system
has been designed to process".

FerroFED selects no data by category: a query reaches whatever the member
CDRs hold. It is designed to intermediate personal electronic health data of
all six priority categories of Art 14(1):

| Art 14(1) | Category | Code in the access record |
|---|---|---|
| (a) | patient summaries | `Patient-Summaries` |
| (b) | electronic prescriptions | `Electronic-Prescriptions` |
| (c) | electronic dispensations | `Electronic-Dispensations` |
| (d) | medical imaging studies and related imaging reports | `Medical-Imaging` |
| (e) | medical test results, including laboratory and other diagnostic results and related reports | `Laboratory-Reports` |
| (f) | discharge reports | `Discharge-Reports` |

The codes are those of HL7 Europe's `EEHRxFDocumentPriorityCategoryCS`
(`hl7.fhir.eu.health-data-api` 1.0.0-ballot), and the record writes each
with that system. The categories a deployment declares under national law
are recorded as well, each in the system its Member State defines
([Categories](../operate/access-log.md#categories)).

### The categories received

Annex II, points 2.2 and 2.3, ask that an EHR system "be able to receive
personal electronic health data in the European electronic health record
exchange format". A client sends such a document to
`POST {fhir-base}/Bundle`, and FerroFED writes it to the one member the
deployment declares for its category
([Receiving a document](receiving-documents.md)). This release can receive
documents of three categories:

| Art 14(1) | Code | Received in the exchange format |
|---|---|---|
| (a) | `Patient-Summaries` | yes |
| (b) | `Electronic-Prescriptions` | no |
| (c) | `Electronic-Dispensations` | no |
| (d) | `Medical-Imaging` | yes |
| (e) | `Laboratory-Reports` | yes |
| (f) | `Discharge-Reports` | yes |

An imaging report is received over the HL7 Europe Imaging Report
1.0.0-ballot package closure, which the package set pins
([#1716](https://github.com/FerroHEALTH/FerroFED/issues/1716)).

An electronic dispensation, Art 14(1)(c), is received as one resource,
which the table above does not count: a client sends one
`MedicationDispense-eu-mpd` to `POST {fhir-base}/MedicationDispense`, and
FerroFED writes it to the member that owns the prescription it names, when the deployment declares
members for electronic dispensations in `[[fhir.serve]]`
([Receiving a dispensation](../integrate/prescriptions.md#receiving-a-dispensation)).
Electronic prescriptions, Art 14(1)(b), are served by search and read and
are never received.

Which of these a deployment receives is its operator's choice: each
`[[fhir.receive]]` table of the configuration names the one member that
stores a category's documents
([Configuring the face](../integrate/patient-summary.md#configuring-the-face)).
A category with no such table has no receiving member, and a document of it
is refused with a `422` `OperationOutcome` that names the category, with
nothing sent to any member. Every receipt that reached a member writes one
access record carrying the document's category and the member.

This sheet is the same for every deployment of a release, so it cannot
list one deployment's receiving members. Each deployment states its own:
`GET {fhir-base}/metadata` answers a `CapabilityStatement` whose `Bundle`
resource, present only when the deployment receives a category, names, by the codes above, the categories the deployment receives
and those it has no receiving member for, and lists the `Bundle` profile of
each category received.

## (e) Standards, formats and specifications

Art 38(2)(e): "the standards, formats and specifications supported by the
EHR system and versions of those standards, formats and specifications".

`scripts/checks/versions.sh` holds every row of this table to the pin
matrix,
[`docs/VERSIONS.md`](https://github.com/FerroHEALTH/FerroFED/blob/main/docs/VERSIONS.md),
so a version that moves there fails CI until this sheet moves with it. Each
Item names its row in the matrix exactly.

| Item | Pin | What FerroFED does with it |
|---|---|---|
| Product version | 0.0.33 | the FerroFED version this sheet describes |
| Federation Tier with AQL | 1.1.0 | the federation it implements: the façade, the rewrite per node, the merged answer with `meta.federation` and its per-row `row_endpoints[]`, follow-up routing; the release the openEHR SEC approved, with its 1.0.1 erratum to the routing of EHR-scoped version requests and the 1.1.0 additions |
| openEHR ITS-REST | 1.1.0 | the API a client calls and the API it calls at each member |
| openEHR AQL | 1.1.0 | the query language a client sends and each member answers |
| openEHR Reference Model specification source | tag Release-1.1.0 | the identifiers and versioning model routing reads, RM 1.1.0 |
| IHE PIXm FHIR package | `ihe.iti.pixm`, version 3.1.0 | identity resolution, ITI-83 |
| IHE PDQm FHIR package | `ihe.iti.pdqm`, version 3.2.0 | the demographics step ahead of resolution, ITI-78 and ITI-119 |
| IHE PMIR FHIR package | `ihe.iti.pmir`, version 1.6.0 | the identity feed, ITI-93 and ITI-94 |
| IHE mCSD FHIR package | `ihe.iti.mcsd`, version 4.0.0 | the registry read from a care services directory, ITI-90 and ITI-91 |
| IHE IUA supplement | tag 2.5 | the claims of a caller's access token, ITI-71 and ITI-72 |
| IHE ITI-20 Record Audit Event | Revision 20.2 | the audit trail sent to an Audit Record Repository |
| IHE RESTful ATNA supplement | Rev. 3.6 | the FHIR Feed of ITI-20 the audit and access records travel by |
| IHE BALP FHIR package | `ihe.iti.balp`, version 1.1.4 | the `AuditEvent` patterns of the audit trail and of the access record of Annex II, point 3.2 |
| Netherlands Generic Functions IG source | tag v0.3.0, version 0.3.0 | the Dutch binding: NVI localization, Mitz consent, LRZa addressing, Annex B of the Federation Tier |
| Nuts specifications | commit 7c0de53 | the Nuts grant of the Dutch binding, RFC003 and RFC021 |
| HL7 Europe Patient Summary | `hl7.fhir.eu.eps` 1.0.0-ballot | the patient summary document the FHIR face writes and receives, Annex II, points 2.1 to 2.3 |
| HL7 Europe Medication Prescription and Dispense | `hl7.fhir.eu.mpd` 1.0.0 | the `MedicationRequest` and `MedicationDispense` profiles the FHIR face serves prescriptions in and holds a received dispensation to, Art 14(1)(b) and (c) |
| HL7 Europe Laboratory Report | `hl7.fhir.eu.laboratory` 2.1.0 | with 2.0.0 beside it, the version the interoperability component reads: the laboratory report document the FHIR face receives, writes from a member's composition and lists, Art 14(1)(e) |
| HL7 Europe Imaging Report | `hl7.fhir.eu.imaging` 1.0.0-ballot | the medical imaging report document the FHIR face writes from a member's composition and lists, Art 14(1)(d) |
| HL7 Europe Hospital Discharge Report | `hl7.fhir.eu.hdr` 1.0.0 | the discharge report document the FHIR face receives, writes from a member's composition and lists, Art 14(1)(f) |
| HL7 Europe Base and Core | `hl7.fhir.eu.base` 2.0.1 | the EU core profiles each mapped entry of the patient summary is written to |
| HL7 Europe EU Health Data API | `hl7.fhir.eu.health-data-api` 1.0.0-ballot | the document list's `DocumentReference` profile, the Document Access Provider interactions it asks a member that serves its own laboratory, imaging or discharge reports, and the category codes of the access record |
| `eehrxf` | =0.73.1 | the European interoperability software component, Art 25(1), published from [FerroHEALTH/FerroBRIDGE](https://github.com/FerroHEALTH/FerroBRIDGE) ([its pages](https://ferrobridge.eu/docs/evaluate/interoperability-component.html)); it reads the Xt-EHR EHDS Logical Information Models 1.0.0 as its dataset model |

Beside them:

- **IHE XCPD** (ITI-55), IHE ITI Technical Framework Volume 2 Revision 20.1,
  for localizing an undirected query.
- **FHIR** R4 (4.0.1), the version every IHE and Dutch profile above
  is written for.
- **OAuth 2.0 and its extensions**, by RFC: 6749, 7523 (client assertions),
  7662 (introspection), 8414 (server metadata), 8693 (token exchange), 8705
  (mutual TLS), 9068 (access tokens), 9396 (authorization details) and 9449
  (DPoP); and the OpenID FAPI 2.0 Security Profile, Final, for the FAPI 2.0
  grant of the Dutch binding.
- **SMART on openEHR**, the scope grammar of ITS-REST 1.1.0, for the scopes
  each route requires.
- **OpenID Connect** Core 1.0, for the operator console's sign-in and the
  refresh of the operator's access token.
- **FHIRconnect** 1.0.0, the mapping language the interoperability
  component maps openEHR content to FHIR R4 and back with.
- **TLS** 1.3 and 1.2 on the gateway's listeners, with the TLS 1.2 suites
  RFC 9325 recommends (BCP 195).

The European electronic health record exchange format of Art 15 has no
adopted implementing act. The gateway serves the patient summary and
laboratory, medical imaging and discharge reports in the FHIR R4 form of
HL7 Europe's packages and receives each in the same form
([The categories received](#the-categories-received),
[Laboratory reports over FHIR](../integrate/laboratory-reports.md),
[Imaging reports over FHIR](../integrate/imaging-reports.md),
[Discharge reports over FHIR](../integrate/discharge-reports.md)). It
serves electronic prescriptions and receives electronic dispensations in the
HL7 Europe MPD profiles, through members that serve them or, in the map
mode, from their openEHR medication orders
([Prescriptions and dispensations over FHIR](../integrate/prescriptions.md)).
No other category is produced or received
([Regulatory status](regulatory-status.md#what-is-built-and-what-is-planned)).
The instructions for use list this and the other
[limitations](../operate/instructions-for-use.md#limitations).

## Support period

Art 38(2) asks for no support period. Regulation (EU) 2024/2847, the Cyber
Resilience Act, does, and it reaches every FerroFED release as a product
Cadasto B.V. places on the market
([Regulatory status](regulatory-status.md#the-cyber-resilience-act)). Its
Art 13(19) has "the end date of the support period ..., including at least
the month and the year", specified "at the time of purchase", and its Annex
II, point 7, puts "the end-date of the support period" in the information
to the user.

Only the newest release is supported: every earlier release stops
receiving fixes when a new one is published, and upgrading is free. For
every release placed on the market from 11 December 2027, the manufacturer
keeps publishing security fixes, in new releases, for at least five years,
the minimum of Art 13(8), and ships them only in the newest release
(Art 13(10)), with the end date published.
[`SECURITY.md`](https://github.com/FerroHEALTH/FerroFED/blob/main/SECURITY.md#supported-versions)
lists every release with the date until which fixes are published, five
years from its release date. For FerroFED 0.0.33 that date is 2032-01-01;
0.0.33 itself is supported while it is the newest release.
The rest of the information the Cyber Resilience Act's Annex II asks for is
on [CRA information to the user](cra-user-information.md).

## Economic operators supplied

Art 38(2) asks for no record of supply. Art 35 has the manufacturer
identify, on request and for 10 years, "any economic operator to which they
have supplied an EHR system", and the Cyber Resilience Act's Art 23 asks
for that operator's name and address. Cadasto B.V. enters every economic
operator it supplies FerroFED to under a contract in a register it keeps
outside the public repository; the register's format is public and checked
in CI. A public download is not entered, because its recipient is not known
([The register of economic operators](post-market.md#the-register-of-economic-operators)).

## Accessible formats

Recital 37 asks for the sheet and the instructions "including in accessible
formats for persons with disabilities". This sheet is HTML text with headings
and tables with header rows; no information on it is carried by an image or
by colour alone. Its source is plain Markdown in the repository,
[`website/book/src/evaluate/information-sheet.md`](https://github.com/FerroHEALTH/FerroFED/blob/main/website/book/src/evaluate/information-sheet.md),
which a screen reader or a braille display reads as text. The book's print
page renders every page as one document for printing or saving. Ask the
single point of contact above for another format.

## How the sheet is kept

Every release cut updates this sheet in its version-bump pull request
([`docs/release.md`](https://github.com/FerroHEALTH/FerroFED/blob/main/docs/release.md),
Before the tag): the version, the date of release, the release table and the
standards. `scripts/checks/versions.sh` fails while the product version or a
pin here differs from the pin matrix, or while the date of release differs
from the release's heading in `CHANGELOG.md`.
