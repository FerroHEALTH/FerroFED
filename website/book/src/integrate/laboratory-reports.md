<!-- SPDX-FileCopyrightText: Cadasto B.V. -->
<!-- SPDX-License-Identifier: BUSL-1.1 -->

# Laboratory reports over FHIR

Medical test results are a priority category of Regulation (EU) 2025/327
(Art 14(1)(e)). The [document list](document-list.md#the-document-list)
names a patient's laboratory reports beside the patient summary, each at a
`Binary/{token}` URL the gateway signs for you
([Reading a member's document](document-list.md#reading-a-members-document)).

## Laboratory reports in the list

When a `[[fhir.receive]]` entry receives `Laboratory-Reports`
([A laboratory report](../evaluate/receiving-documents.md#a-laboratory-report)),
or a member serves the category at its own endpoint
([A member's own laboratory reports](#a-members-own-laboratory-reports)),
the list also names each member's laboratory reports. The gateway compiles
the laboratory mapping `eehrxf` ships against that entry's template at
start, and `config check` refuses a template it does not compile against.
A `type` of `11502-2`, `http://loinc.org|11502-2` or `http://loinc.org|`
admits them, and a `type` that admits only them lists no summary.

The gateway runs the reserved stored query
`eu.ferrofed.eehrxf::laboratory-report`, at version `1.1.0`, on every
member the patient resolves at, by each member's own `ehr_id` alone. It
selects of each laboratory composition only what the entry reads: its uid,
template id, context start and end time, language and territory. The list
names one entry per
laboratory composition, the interoperability component's description of
it: typed LOINC `11502-2` in the `Laboratory-Reports` category, its
version, language and period the composition's, its custodian the
member's organisation, its `masterIdentifier` `urn:uuid:` and the UUID of the composition's versioned object, its
`format` the `Bundle-eu-lab` profile, and its `attachment.url` a
`Binary/{token}` the gateway signs for you, naming the member, its `ehr_id`
and the composition. A composition two members hold under one version id
is listed once, from the member whose `system_id` created it. A member
that does not answer the query fails the list under all-or-nothing, `424`
or `504` naming it, and is named in an `outcome` entry under `partial`
(`fhir/receive/laboratory.rs`:
`a_members_laboratory_composition_is_listed_and_read_as_a_laboratory_report`,
`a_member_silent_at_the_laboratory_query_fails_the_list_and_is_named`).

Reading that URL asks the member alone for the composition
(`GET {base}/ehr/{ehr_id}/composition/{uid}`) and writes it as an HL7
Europe Laboratory Report 2.0.0 `Bundle-eu-lab` document: the gateway's
`Device` and the operator author it, the member's organisation is its
custodian, its
`DiagnosticReport-eu-lab` and results are the mapping's, its results are
listed in a `Laboratory studies` section, one `Provenance` names the
member, and its `Patient` is the identifier the identity binding names
behind the `ehr_id` in `fhir.receive_namespaces` (`424` when it names
none). The `Patient` carries the header the demographics binding holds, as
the patient summary's does: its names, birth date, gender, addresses and
telecoms. A name or a birth date the binding does not hold is written with
a `data-absent-reason` of `unknown`, which HL7 Europe Base
`patient-eu-core` admits in place of each (`eu-pat-1`); a binding that
cannot answer answers `502` or `504`, and one whose answer names no one
patient `422`, with no report written. The report is written on each read
and kept nowhere. Each list and read is recorded
under `Laboratory-Reports` in the access log.

### Reports recorded under the published KDS_Laborbericht

The shipped mapping maps `ferrobridge_laborbericht.v1.0.0`, which
specialises the published `KDS_Laborbericht` template with the report
composition's Comment. A member often holds laboratory reports that other
systems wrote under `KDS_Laborbericht` itself. The query lists them, since
it selects by the laboratory test result entry and names no template. To
read them as well, declare the category in a `[[fhir.report]]` entry that
names `KDS_Laborbericht` as a parent:

```toml
[[fhir.report]]
category = "Laboratory-Reports"
template = "/etc/ferrofed/templates/ferrobridge_laborbericht.opt"
parents = ["/etc/ferrofed/templates/KDS_Laborbericht.opt"]
```

- `parents` names OPT 1.4 `.opt` files of templates that `template`
  specialises and the shipped mapping declares as its parent (`eehrxf`
  `Project::parents`). The laboratory project declares `KDS_Laborbericht`
  alone, and no other category declares any.
- The gateway compiles the mapping once more against each parent
  (`Mapping::reading`), so a composition of either template is written as
  the same report. A mapping that would read a node only
  `ferrobridge_laborbericht.v1.0.0` holds is refused at start. Without the
  parent, reading a `KDS_Laborbericht` composition is refused `424`, never
  answered empty.
- `config check` refuses `parents` on any other category, a parent that is
  no `.opt`, and a parent the mapping does not declare or compile against.
- A received laboratory report is still written under
  `ferrobridge_laborbericht.v1.0.0`, the template of the `[[fhir.receive]]`
  entry.

(`ferrofed-eehrxf` `tests/it/laboratory.rs`:
`a_composition_of_kds_laborbericht_is_written_as_the_same_conforming_report`,
`without_its_parent_the_mapping_does_not_map_a_kds_laborbericht_composition`;
`fhir/receive/laboratory.rs`:
`a_members_kds_laborbericht_composition_is_listed_and_read_through_the_parent`.)

The component work behind these reports is FerroBRIDGE's, through the
published `eehrxf` crate: the
[laboratory report crosswalk](https://ferrobridge.eu/docs/evaluate/category-crosswalks.html#the-laboratory-report-crosswalk)
to the HL7 Europe Laboratory Report profiles, the
[mapping out of openEHR](https://ferrobridge.eu/docs/evaluate/laboratory-mapping.html#mapping-out-of-openehr)
the read writes the report through, and
[receiving a laboratory report](https://ferrobridge.eu/docs/evaluate/laboratory-mapping.html#receiving-a-laboratory-report)
into openEHR, which the gateway's
[receipt](../evaluate/receiving-documents.md#a-laboratory-report) uses.

## A member's own laboratory reports

A member can serve its laboratory reports itself, as an HL7 Europe EU
Health Data API Document Access Provider. Declare an `hl7-fhir-rest`
endpoint of the member with `categories = ["Laboratory-Reports"]`, the
`Bundle-eu-lab` profile and the identifier system of its `ehr_id`, as for a
[member that serves its own summary](patient-summary.md#a-member-that-serves-its-own-summary).
The gateway then asks that member at its own endpoint and leaves it out of
the laboratory report query, so no report is listed twice. It lists the
member's reports with or without a `[[fhir.receive]]` entry for the
category.

The gateway asks the member by its own `ehr_id` alone, with the
interactions the Document Access Provider capability statement makes
SHALL:

1. `GET {endpoint}/Patient?identifier={system}|{ehr_id}` for the logical id
   of the member's `Patient`. An empty `searchset` means the member holds no
   report of the patient, and nothing more is asked.
2. `GET {endpoint}/DocumentReference?patient={id}&type=http://loinc.org|11502-2`
   for its laboratory reports, each `next` page followed under its own base.

The list names each `DocumentReference` the member answers as the member
holds it, with one change: each `content.attachment.url` becomes a
`Binary/{token}` the gateway signs for you, naming the member, its
`ehr_id` and the logical id of the member's `Binary`. The member's own URL
is one you cannot reach, and a direct link would pass the gateway's access
check and access record by. Every other element keeps its value, numbers
keep the text the member wrote, and JSON member order is not kept, since
RFC 8259 gives it no meaning. Reading that URL asks the member alone for
`GET {endpoint}/Binary/{id}` and answers its bytes and media type as the
member sent them.

Before it serves a member's document the gateway checks what the exchange
needs of it:

- **Header data.** Each `DocumentReference` must conform to the MyHealth@EU
  NCPeH API profile `DocumentReference-minimal-myhealtheu`
  (`myhealth.eu.fhir.ncp-api` 9.1.1-ci): a `masterIdentifier`, `status`,
  `type`, `subject`, `date` and `description`, and an attachment on every
  `content`. Every attachment must also name its `contentType`, which the
  read checks the bytes by. A `DocumentReference` that fails is not listed,
  and an `outcome` entry names the member in `node-error` with the element
  it lacks, never a value. The profile's `required` bindings are not
  evaluated, since its package carries no expansion of the value sets.
- **Format.** A read whose bytes are a FHIR resource
  (`application/fhir+json` or `application/fhir+xml`) passes as before. An
  original must be a PDF that declares PDF/A-1a or PDF/A-1b in its XMP
  identification schema (the draft exchange-format implementing act, Art
  3(1)(a) and Annex II), a JPEG or a PNG image whose bytes open with that
  format's signature, or, for imaging, a DICOM file (Art 3(1)(d)). The read
  of any other format, or of bytes that do not match their media type,
  answers `424` and names the member in `node-error`. None of the bytes
  reach you.

An attachment URL that names no `Binary` under the member's endpoint, or a
`Patient` search that names more than one patient, makes the member one in
`node-error`. A member that does not answer fails the list under
all-or-nothing, `424` or `504` naming it, and is named in an `outcome`
entry under `partial`. Each list and read is recorded under
`Laboratory-Reports` in the access log, naming the member's own endpoint
and its `ehr_id` (`fhir/list/own_laboratory.rs`, with the checks
`a_document_reference_without_the_header_data_is_named_and_not_listed` and
`a_members_pdf_that_is_no_pdf_a_is_refused_and_its_member_named`).
