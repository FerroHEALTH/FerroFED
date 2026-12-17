<!-- This file describes vendored third-party material; the bytes beside it
     keep their upstream licence, not the licence of this repository. -->

# Provenance: FerroBRIDGE's medication template

Vendored by `scripts/vendor/ferrobridge-medication.sh`, each artefact pinned by its
URL and the sha256 of its bytes. Never edit a file here: change the pins in
the script and the pin-set digest in docs/VERSIONS.md, and re-run the script.

- Pin-set digest (sha256 over the sorted `mode  file  url  sha256` lines of
  the pins): `3c94aebe8e0c2608da32bb2f44561ab57f07eb178928b058bcfed90e21e55af3`
- Fetched: 2026-12-17, with the User-Agent `ferrofed-vendor (scripts/vendor)`
- Artefacts: 14 committed, 0 cache only, 0 needing
  manual retrieval
- Files in this directory: 14 besides this one, each verbatim as the
  publisher serves it
- Tree digest (sha256 over the sorted per-file `sha256  path` listing,
  `PROVENANCE.md` excluded): `ca5efaf8beb487f33ef59855b24fa121940c5317c215e9e99dfe16e2d7359ae3`
- Read by: #1560 (the map mode of the prescription face) and #1551 (the
  patient summary's placement by template section), app/ferrofed-eehrxf

FerroBRIDGE's ADL 2 medication template,
`openEHR-EHR-COMPOSITION.ferrobridge_medication.v1.0.0`: an encounter
`COMPOSITION` holding one `openEHR-EHR-INSTRUCTION.medication_order.v3`
and one `openEHR-EHR-ACTION.medication.v1`, whose template overlays fill
the medication, therapeutic direction, dosage and daily timing slots. The
HL7 Europe MPD project the `eehrxf` crate ships (`mappings::MPD`) maps
over this template. Beside it is FerroBRIDGE's ADL 2 patient summary template,
`openEHR-EHR-COMPOSITION.ferrobridge_patient_summary.v1.0.0`, whose ad hoc
sections hold the problem or diagnosis, the adverse reaction risk, the
medication order and action, the device summary and the procedure, and whose
vaccination list section holds the medication action, the placement
`eehrxf` reads in `crosswalk::patient_summary::SOURCES`, and the twelve
published or in-development archetypes of the openEHR international Clinical
Knowledge Manager the two specialise that
`docs/specs/openehr-ckm-medication/` does not hold, from the CKM mirror <https://github.com/openEHR/CKM-mirror>; the
other five come from there. The templates are the Licensor's own, under
MIT OR Apache-2.0. Each archetype declares
the Creative Commons Attribution-ShareAlike 4.0 International License in its
own `licence` field, with the openEHR Foundation as custodian, and is
committed verbatim with attribution, as CC BY-SA permits.

## Artefacts

### `ferrobridge_medication.adlt` (committed)

- Source: <https://raw.githubusercontent.com/FerroHEALTH/FerroBRIDGE/c32621593fcb4be8b358c19d83f2273487864a69/crates/eehrxf/templates/ferrobridge_medication.adlt>
- Version: FerroHEALTH/FerroBRIDGE commit c326215 (eehrxf 0.73.0), template openEHR-EHR-COMPOSITION.ferrobridge_medication.v1.0.0
- sha256: `8f6550bfac476e931e2912a4f0210c85b1262ecc1b6e718e62516fc7bd281ea8`
- Licence: MIT OR Apache-2.0, the licence the Licensor, Cadasto B.V., publishes FerroBRIDGE's library crates under (the file's own SPDX header)
- Note: The ADL 2 template with its template overlays.

### `ferrobridge_patient_summary.adlt` (committed)

- Source: <https://raw.githubusercontent.com/FerroHEALTH/FerroBRIDGE/c32621593fcb4be8b358c19d83f2273487864a69/crates/eehrxf/templates/ferrobridge_patient_summary.adlt>
- Version: FerroHEALTH/FerroBRIDGE commit c326215 (eehrxf 0.73.0), template openEHR-EHR-COMPOSITION.ferrobridge_patient_summary.v1.0.0
- sha256: `20311cf672f44e4dc57180be1fdf5f17069a3116e6a904b92fff65a919c47644`
- Licence: MIT OR Apache-2.0, the licence the Licensor, Cadasto B.V., publishes FerroBRIDGE's library crates under (the file's own SPDX header)
- Note: The ADL 2 patient summary template, whose sections place the component's entries.

### `openEHR-EHR-EVALUATION.problem_diagnosis.v1.adl` (committed)

- Source: <https://raw.githubusercontent.com/openEHR/CKM-mirror/c3fdc43dcf0eb7ef0cfe60f548fcdebc24c70094/local/archetypes/entry/evaluation/openEHR-EHR-EVALUATION.problem_diagnosis.v1.adl>
- Version: CKM mirror commit c3fdc43, revision 1.7.4, PUBLISHED
- sha256: `8462a3b811a440c2b01451f0da48c7d297d53b5dc4d45c4722b13321e645ce1f`
- Licence: "This work is licensed under the Creative Commons Attribution-ShareAlike 4.0 International License. To view a copy of this license, visit http://creativecommons.org/licenses/by-sa/4.0/." (the archetype's licence field)
- Note: The archetype in ADL 1.4.

### `openEHR-EHR-EVALUATION.adverse_reaction_risk.v2.adl` (committed)

- Source: <https://raw.githubusercontent.com/openEHR/CKM-mirror/c3fdc43dcf0eb7ef0cfe60f548fcdebc24c70094/local/archetypes/entry/evaluation/openEHR-EHR-EVALUATION.adverse_reaction_risk.v2.adl>
- Version: CKM mirror commit c3fdc43, revision 2.0.2, PUBLISHED
- sha256: `661df61e13bd0f4ecfacd62349c175519c25a4c1ffd388f8ed81aa77249c1a1c`
- Licence: "This work is licensed under the Creative Commons Attribution-ShareAlike 4.0 International License. To view a copy of this license, visit http://creativecommons.org/licenses/by-sa/4.0/." (the archetype's licence field)
- Note: The archetype in ADL 1.4.

### `openEHR-EHR-EVALUATION.device_summary.v0.adl` (committed)

- Source: <https://raw.githubusercontent.com/openEHR/CKM-mirror/c3fdc43dcf0eb7ef0cfe60f548fcdebc24c70094/local/archetypes/entry/evaluation/openEHR-EHR-EVALUATION.device_summary.v0.adl>
- Version: CKM mirror commit c3fdc43, revision 0.0.1-alpha, in development
- sha256: `c3acc311a00cdf34db6fc43bff23456732001ea6671118b35169518a5bdab646`
- Licence: "This work is licensed under the Creative Commons Attribution-ShareAlike 4.0 International License. To view a copy of this license, visit http://creativecommons.org/licenses/by-sa/4.0/." (the archetype's licence field)
- Note: The archetype in ADL 1.4.

### `openEHR-EHR-ACTION.procedure.v1.adl` (committed)

- Source: <https://raw.githubusercontent.com/openEHR/CKM-mirror/c3fdc43dcf0eb7ef0cfe60f548fcdebc24c70094/local/archetypes/entry/action/openEHR-EHR-ACTION.procedure.v1.adl>
- Version: CKM mirror commit c3fdc43, revision 1.5.3, PUBLISHED
- sha256: `a913b4ef4121bfd0e2c4fa975205fd588c01322cb1526eae128eced1bb1ddf11`
- Licence: "This work is licensed under the Creative Commons Attribution-ShareAlike 4.0 International License. To view a copy of this license, visit http://creativecommons.org/licenses/by-sa/4.0/." (the archetype's licence field)
- Note: The archetype in ADL 1.4.

### `openEHR-EHR-COMPOSITION.health_summary.v1.adl` (committed)

- Source: <https://raw.githubusercontent.com/openEHR/CKM-mirror/c3fdc43dcf0eb7ef0cfe60f548fcdebc24c70094/local/archetypes/composition/openEHR-EHR-COMPOSITION.health_summary.v1.adl>
- Version: CKM mirror commit c3fdc43, revision 1.0.3, PUBLISHED
- sha256: `ee0a386326ef43d549751da6201885fd027da655963ff8292f277eda1c5ebfc9`
- Licence: "This work is licensed under the Creative Commons Attribution-ShareAlike 4.0 International License. To view a copy of this license, visit http://creativecommons.org/licenses/by-sa/4.0/." (the archetype's licence field)
- Note: The archetype in ADL 1.4.

### `openEHR-EHR-SECTION.adhoc.v1.adl` (committed)

- Source: <https://raw.githubusercontent.com/openEHR/CKM-mirror/c3fdc43dcf0eb7ef0cfe60f548fcdebc24c70094/local/archetypes/section/openEHR-EHR-SECTION.adhoc.v1.adl>
- Version: CKM mirror commit c3fdc43, revision 1.0.12, PUBLISHED
- sha256: `a9feab12d11919aceb73465afdf67604427668f76d458f6172b5ecb3cd2d2299`
- Licence: "This work is licensed under the Creative Commons Attribution-ShareAlike 4.0 International License. To view a copy of this license, visit http://creativecommons.org/licenses/by-sa/4.0/." (the archetype's licence field)
- Note: The archetype in ADL 1.4.

### `openEHR-EHR-SECTION.immunisation_list.v0.adl` (committed)

- Source: <https://raw.githubusercontent.com/openEHR/CKM-mirror/c3fdc43dcf0eb7ef0cfe60f548fcdebc24c70094/local/archetypes/section/openEHR-EHR-SECTION.immunisation_list.v0.adl>
- Version: CKM mirror commit c3fdc43, revision 0.0.1-alpha, in development
- sha256: `3a38a177aff6c290019e0a4c22fb00408ca44f3cd8dc54d29a138f625c875b3e`
- Licence: "This work is licensed under the Creative Commons Attribution-ShareAlike 4.0 International License. To view a copy of this license, visit http://creativecommons.org/licenses/by-sa/4.0/." (the archetype's licence field)
- Note: The archetype in ADL 1.4.

### `openEHR-EHR-COMPOSITION.encounter.v1.adl` (committed)

- Source: <https://raw.githubusercontent.com/openEHR/CKM-mirror/c3fdc43dcf0eb7ef0cfe60f548fcdebc24c70094/local/archetypes/composition/openEHR-EHR-COMPOSITION.encounter.v1.adl>
- Version: CKM mirror commit c3fdc43, revision 1.0.12, PUBLISHED
- sha256: `f334e2d3b7238c634cf753d19ab6e7900e8ffc4baa4b0c9614be4d55168d866c`
- Licence: "This work is licensed under the Creative Commons Attribution-ShareAlike 4.0 International License. To view a copy of this license, visit http://creativecommons.org/licenses/by-sa/4.0/." (the archetype's licence field)
- Note: The archetype in ADL 1.4.

### `openEHR-EHR-CLUSTER.medication.v2.adl` (committed)

- Source: <https://raw.githubusercontent.com/openEHR/CKM-mirror/c3fdc43dcf0eb7ef0cfe60f548fcdebc24c70094/local/archetypes/cluster/openEHR-EHR-CLUSTER.medication.v2.adl>
- Version: CKM mirror commit c3fdc43, revision 2.0.6, PUBLISHED
- sha256: `8ea80b21e16b8f7dbbd7d9215b55619bf5c3670813ffa3cd07198745cb9a5bb9`
- Licence: "This work is licensed under the Creative Commons Attribution-ShareAlike 4.0 International License. To view a copy of this license, visit http://creativecommons.org/licenses/by-sa/4.0/." (the archetype's licence field)
- Note: The archetype in ADL 1.4.

### `openEHR-EHR-CLUSTER.therapeutic_direction.v1.adl` (committed)

- Source: <https://raw.githubusercontent.com/openEHR/CKM-mirror/c3fdc43dcf0eb7ef0cfe60f548fcdebc24c70094/local/archetypes/cluster/openEHR-EHR-CLUSTER.therapeutic_direction.v1.adl>
- Version: CKM mirror commit c3fdc43, revision 1.4.2, PUBLISHED
- sha256: `d507ee1d0458c6b3089c9108c66a20e33dc78eb437f002e6bf69855ce406e86a`
- Licence: "This work is licensed under the Creative Commons Attribution-ShareAlike 4.0 International License. To view a copy of this license, visit http://creativecommons.org/licenses/by-sa/4.0/." (the archetype's licence field)
- Note: The archetype in ADL 1.4.

### `openEHR-EHR-CLUSTER.dosage.v2.adl` (committed)

- Source: <https://raw.githubusercontent.com/openEHR/CKM-mirror/c3fdc43dcf0eb7ef0cfe60f548fcdebc24c70094/local/archetypes/cluster/openEHR-EHR-CLUSTER.dosage.v2.adl>
- Version: CKM mirror commit c3fdc43, revision 2.0.3, PUBLISHED
- sha256: `5b497db6b93eceffe4589d01c8a2771c6dd00fa3a3768b11e2a4a94d99982db9`
- Licence: "This work is licensed under the Creative Commons Attribution-ShareAlike 4.0 International License. To view a copy of this license, visit http://creativecommons.org/licenses/by-sa/4.0/." (the archetype's licence field)
- Note: The archetype in ADL 1.4.

### `openEHR-EHR-CLUSTER.timing_daily.v1.adl` (committed)

- Source: <https://raw.githubusercontent.com/openEHR/CKM-mirror/c3fdc43dcf0eb7ef0cfe60f548fcdebc24c70094/local/archetypes/cluster/openEHR-EHR-CLUSTER.timing_daily.v1.adl>
- Version: CKM mirror commit c3fdc43, revision 1.0.2, PUBLISHED
- sha256: `b2ac788c50c76dcf641f59c8dcf75874557df8640712631fcc988197ba39605b`
- Licence: "This work is licensed under the Creative Commons Attribution-ShareAlike 4.0 International License. To view a copy of this license, visit http://creativecommons.org/licenses/by-sa/4.0/." (the archetype's licence field)
- Note: The archetype in ADL 1.4.
