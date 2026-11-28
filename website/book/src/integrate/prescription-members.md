<!-- SPDX-FileCopyrightText: Cadasto B.V. -->
<!-- SPDX-License-Identifier: BUSL-1.1 -->

# Prescription members and the map mode

This page is for the operator who declares which members serve
prescriptions and dispensations, and for the operator of a member CDR. How
a client searches, reads and dispenses is on
[Prescriptions and dispensations over FHIR](prescriptions.md). Each rule
names the test that holds it where one exists. The tests are under
`app/ferrofed-server/tests/it/` unless another path is given.

## Declaring the serving members

You declare in `[[fhir.serve]]` the members that meet
[the member contract](#the-member-contract), one entry per category:

```toml
[fhir]
base = "/fhir"
id_key_file = "/run/secrets/fhir-id-key"
receive_namespaces = ["urn:oid:2.999.1"]   # needed once dispensations are served

[[fhir.serve]]
category = "Electronic-Prescriptions"
members = ["node-a", "node-b"]             # node ids, each with its own MPD endpoint

[[fhir.serve]]
category = "Electronic-Dispensations"
members = ["node-a", "node-b"]             # each also declared for Electronic-Prescriptions
```

`receive_namespaces` names the identifier systems a dispensation's patient
is resolved in. Configuration load refuses `Electronic-Dispensations`
without it. Each member also needs an `[[endpoint]]` of connection type
`hl7-fhir-rest` whose `categories` name the category, whose `profiles`
carry its MPD profile, and whose `ehr_id_system` names the system the
member reads its `ehr_id` in.

The start and `ferrofed config check` are refused, naming the entry, for:

- a category other than `Electronic-Prescriptions` and
  `Electronic-Dispensations`, a category declared twice, an entry with no
  member, and a member named twice;
- a member of `Electronic-Dispensations` that is not also declared for
  `Electronic-Prescriptions`, because a dispensation is written only at the
  member that owns its prescription
  (`fhir/serving/start.rs`:
  `a_dispensation_member_that_serves_no_prescription_is_refused`);
- a member the registry does not hold, one with no endpoint of its own
  serving the category, an endpoint whose profiles leave out the MPD
  profile, and a face with no resolver (`fhir/serving/start.rs`:
  `a_member_the_registry_does_not_hold_refuses_the_start`,
  `a_member_with_no_endpoint_of_its_own_refuses_the_start`,
  `a_member_whose_endpoint_serves_another_category_refuses_the_start`,
  `an_endpoint_without_the_mpd_profile_refuses_the_start`).

### Translating a dispensation into the member's code systems

A national contact point sends a dispensation coded in the systems the
MyHealth@EU Master Value Sets Catalogue draws from, which the member that
owns the prescription may not record. Under
`[eehrxf.terminology] transcode = "myhealth-eu"`
([Transcoding for MyHealth@EU](terminology.md#transcoding-for-myhealtheu)),
you name the code systems a member records on its
`Electronic-Dispensations` entry:

```toml
[[fhir.serve]]
category = "Electronic-Dispensations"
members = [
  { member = "node-a", systems = ["http://snomed.info/sct"] },
  "node-b",                                # receives the body as it came
]
```

Each `CodeableConcept` of a dispensation that member owns, in the
`MedicationDispense` or a contained `Medication`, that carries a coding and
none in those systems is asked of the terminology server's
`ConceptMap/$translate` for each of them. Only an `equivalent` or `equal`
match becomes a coding, after the recorded ones, and the added codings are
the only change to the body; in the map mode the translation runs before
the mapping (`fhir/prescriptions/dispense/translated.rs`:
`a_medicine_coded_in_atc_reaches_the_owner_with_its_snomed_ct_coding`;
`fhir/prescriptions/mapped_dispense.rs`:
`a_medicine_coded_in_atc_is_translated_before_it_is_mapped`). A concept no
such match reaches refuses the dispensation `422` `code-invalid`, naming
its element path and its code systems and never a code, and a terminology
server that refuses or does not answer `502`; in both nothing reaches the
member (`a_concept_no_exact_translation_reaches_is_refused_with_nothing_sent_to_the_owner`,
`a_terminology_server_that_refuses_writes_nothing`). The start and
`config check` are refused for `systems` on another category and for
`systems` without that transcoding (`fhir/serving/start.rs`:
`code_systems_named_on_a_prescriptions_entry_are_refused`,
`code_systems_without_the_myhealth_eu_transcoding_are_refused`).

`config check` prints one `note:` line per declared category, naming its
members, and one per category declared for no member
([Running it](../operate/configuration.md#running-it)). A change to
`[fhir]` takes a restart. The rest of `[fhir]`, its base and its
authentication are described with the patient summary
([Configuring the face](patient-summary.md#configuring-the-face)).

A category no member is declared for is not served. Every route of it
answers `404` with an `OperationOutcome` of the issue type `not-supported`
that names the category, and no member is asked. The answer is never an
empty search result, which a client could read as a patient with no
prescriptions (`fhir/serving/mod.rs`:
`with_no_member_declared_every_route_answers_not_served_and_asks_no_member`,
`a_served_category_is_never_answered_as_not_served`):

| Route | Category |
|---|---|
| `GET {fhir-base}/MedicationRequest?patient.identifier=` | `Electronic-Prescriptions` |
| `GET {fhir-base}/MedicationRequest/{id}` | `Electronic-Prescriptions` |
| `POST {fhir-base}/MedicationDispense` | `Electronic-Dispensations` |
| `GET {fhir-base}/MedicationDispense/{id}` | `Electronic-Dispensations` |
| `GET {fhir-base}/MedicationRequest/{id}/_history/{vid}` | `Electronic-Prescriptions` |
| `GET {fhir-base}/MedicationDispense/{id}/_history/{vid}` | `Electronic-Dispensations` |

## The map mode

A member that serves no FHIR endpoint of its own can serve its
prescriptions from its openEHR data. You declare it as a table with
`mode = "map"` and the operational template its medication orders are
recorded in:

```toml
[fhir]
receive_namespaces = ["urn:oid:2.999.1"]   # needed once a member is in the map mode

[[fhir.serve]]
category = "Electronic-Prescriptions"
members = [
  { member = "node-a", mode = "map", template = "/etc/ferrofed/ferrobridge_medication.adlt",
    archetypes = ["/etc/ferrofed/openEHR-EHR-INSTRUCTION.medication_order.v3.adl"] },
  "node-b",                                # on its own MPD endpoint, as above
]
```

A member written by its node id alone, or with `mode = "native"`, is asked
at its own endpoint. A `template` ending in `.opt` is read as an OPT 1.4
operational template; any other is read as an ADL 2 template, built with
the `archetypes` it specialises into its operational template. The face
compiles the MPD project the
[`eehrxf`](https://crates.io/crates/eehrxf) crate ships
(`ferrobridge_eu_mpd_request.context`) against it when the configuration
is read. The start and `config check` are refused, naming the entry and
the member, when the project does not compile against the template, a
file cannot be read, a map-mode member names no template, or a member of
`Electronic-Dispensations` is in the map mode (`fhir/serving/start.rs`:
`a_map_mode_member_whose_template_the_mpd_project_does_not_map_is_refused`,
`a_map_mode_member_with_no_template_is_refused`,
`a_map_mode_member_of_dispensations_is_refused`). A map-mode member needs
no `hl7-fhir-rest` endpoint.

The search asks each map-mode member the patient resolves at the reserved
stored query `eu.ferrofed.eehrxf::medication-orders` over ITS-REST, by its
own `ehr_id` alone, beside the native members and under the same budget.
The query selects every composition holding
`openEHR-EHR-INSTRUCTION.medication_order.v3` with no `feeder_audit`. Of
what the member answers, only a composition whose uid's
`creating_system_id` is the member's own `system_id` is its prescription,
so an order another system created is never listed as this member's. Each
is mapped into `MedicationRequest-eu-mpd` with the `Medication-eu-mpd` it
references, and its patient is named by the identifier the search names
(FHIR R4 `Reference.identifier`). The `searchset` lists it with one
`Provenance` naming the member, as a native member's
(`fhir/prescriptions/mapped.rs`:
`a_map_mode_members_own_orders_are_mapped_beside_a_native_members`). A
map-mode member that does not answer, or whose composition does not map,
fails the search under all-or-nothing and is named under `partial`, as a
native member is (`a_silent_map_mode_member_fails_the_search_under_all_or_nothing`).

The id of a mapped prescription names the member's Query API endpoint, its
`ehr_id`, the composition's versioned object and the prescription's
position in it ([The locator ids](prescriptions.md#the-locator-ids)). The read asks that
member alone for that composition
(`GET {base}/ehr/{ehr_id}/composition/{uid}`), maps it again, and names
the patient as the identity binding names it behind the `ehr_id`, in the
systems `receive_namespaces` lists. A composition another system created,
or one with a `feeder_audit`, answers `404` as an id with no owner
(`a_mapped_prescription_is_read_at_its_member_by_its_composition`,
`a_mapped_id_whose_composition_another_system_created_has_no_owner`). A
patient the binding cannot name answers `424`, since a mapped prescription
names its patient (MPD `MedicationRequest.subject` 1..1).

A map-mode member that also receives dispensations is named, by its node
id, in the `Electronic-Dispensations` entry, and its table names the
`language` and `territory` each composition is written in (RM
`COMPOSITION.language` and `territory` are 1..1); `config check` refuses
such a member without them (`fhir/serving/start.rs`:
`a_map_mode_member_receiving_dispensations_with_no_language_is_refused`).
The owner of a dispensation is found as for a native member, among the
map-mode member's mapped prescriptions too, and in the map mode the
dispensation names one prescription. The face reads the owner's
medication actions with `eu.ferrofed.eehrxf::medication-actions`, and a
dispensation one of them keeps under the received one's business
identifier refuses the write `409` with nothing written. Otherwise the
dispensation is mapped into one composition of the owner's template: its
`ACTION` names the order it carries out by the `OBJECT_VERSION_ID` of the
order's composition and the order's path
(`INSTRUCTION_DETAILS.instruction_id`, activity `activities[at0001]`),
and the received dispensation is kept in its
`FEEDER_AUDIT.original_content`. The face creates it once with
`composition_create` at the owner by its `ehr_id`. A created composition
answers `201` naming the member and the version it created, with no
`Location`, since the face names no id to read it by; the owner's refusal
is `409`, its silence `504` saying the outcome is unknown
(`fhir/prescriptions/mapped_dispense.rs`:
`a_dispensation_of_a_mapped_prescription_is_one_composition_at_its_owner_naming_the_order`,
`a_dispensation_the_owner_already_keeps_is_refused_with_nothing_written`,
`the_owners_refusal_is_a_conflict_naming_it`,
`an_owner_that_does_not_answer_is_asked_once_and_the_outcome_is_unknown`).

## The member contract

FerroFED relies on each declared member for what the gateway does not
compute. The [instructions for use](../operate/instructions-for-use.md#configuration-for-a-deployment-in-the-eu)
ask the operator to confirm this with each member's operator at admission.
A member that serves `Electronic-Prescriptions`:

- is the member that created each prescription it serves, never one
  holding an imported copy;
- holds the prescriber's signature, and states each prescription's
  dispensing status and the dispensations it has left
  ([Remaining dispensations](prescriptions.md#remaining-dispensations));
- answers `GET {own}/MedicationRequest?patient.identifier={ehr_id_system}|{ehr_id}`
  with a `searchset` of `MedicationRequest-eu-mpd` resources, each with a
  logical `id`, and with `next` links under its own base URL;
- writes each prescription so that it also conforms to the MyHealth@EU
  ePrescription profile, with its narrative and its language
  ([The MyHealth@EU ePrescription profile](prescriptions.md#the-myhealtheu-eprescription-profile));
- answers the same search with `&_id={its id}` with that one prescription.

A member that also serves `Electronic-Dispensations`:

- creates a dispensation on `POST {own}/MedicationDispense` and answers
  `201` with a `Location` of the created resource, or with the resource
  and its `id` in the body;
- answers `GET {own}/MedicationDispense?patient.identifier={ehr_id_system}|{ehr_id}&_id={its id}`
  with that one dispensation;
- refuses, with a `4xx` status other than `401`, a dispensation its own
  state no longer allows, such as one beyond the remaining dispensations;
- refuses a second dispensation carrying a dispense identifier
  (`MedicationDispense.identifier`) it already holds, so a pharmacy that
  sends a dispensation again after a time-out cannot have it written twice.

The member still decides what each caller may read and write: every
request carries the onward credential, the `DPoP` proof and the signed
caller identity of the member's `openehr-rest-query` endpoint, and passes
the same outbound gate as an ITS-REST request
([A member's own exchange-format endpoint](../operate/registry.md#a-members-own-exchange-format-endpoint)).
The member's `ehr_id` and its own `id` of a resource are the only values
about the patient a request carries; no patient identifier a client sent
reaches a member (§5.4.1, N33).

Concurrent dispensations of one prescription at two pharmacies are the
member's to serialise. The gateway refuses a dispensation the owner already
holds under the same business identifier, so a dispensation sent again is
never written twice ([Receiving a dispensation](prescriptions.md#receiving-a-dispensation),
hazard I-12 of the
[clinical safety risk file](../evaluate/clinical-safety.md#the-interoperability-component)).
