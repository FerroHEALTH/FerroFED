#!/usr/bin/env bash
# SPDX-FileCopyrightText: Cadasto B.V.
# SPDX-License-Identifier: BUSL-1.1
# scripts/vendor/fhir-packages.sh
#
# Fetches the FHIR packages the dependency closure of the HL7 Europe Patient
# Summary needs beside the packages scripts/vendor/eehrxf.sh commits: the
# FHIR R4 core package, HL7 Terminology, the HL7 extension packages, the
# HL7 Europe Base and Core version the Patient Summary names, the R5 to R4
# cross-version extensions, the International Patient Access and SMART App
# Launch, with International Patient Summary 1.1.0 and the DICOM code
# systems, which the MyHealth@EU value sets name. FerroBRIDGE's profile
# validator refuses a package set that lacks a package a manifest names,
# so a received document is validated against the whole closure (#808). Each package is the FHIR package registry's
# tarball at the exact version a dependency names, pinned by URL and sha256
# (scripts/vendor/lib/pinned.sh). They come to 58 MB, so each is kept in
# the git-ignored cache and never committed; PROVENANCE.md under
# docs/specs/fhir-packages/ records them. The testkit
# (ferrofed_testkit::fhir_packages) fetches nothing; PINNED_CACHE_ONLY=1
# fills the caches alone, writing nothing under docs/specs/ (#2240). A second corpus, docs/specs/fhir-packages-myhealth-eu/, pins the
# packages the MyHealth@EU guides and the HL7 Europe re-pins name beside
# that closure (#1306). scripts/checks/pin-freshness.sh lists this script as unwatched: each
# pin is the version a vendored manifest names, so a newer release never
# applies.
#
# Usage:
#   scripts/vendor/fhir-packages.sh
#   PINNED_CACHE_ONLY=1 scripts/vendor/fhir-packages.sh   # fill the caches only
#
# Requires: curl, shasum, awk.

set -euo pipefail

root="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
cd "$root"

# shellcheck source=scripts/vendor/lib/corpus.sh
# shellcheck disable=SC1091 # shellcheck is not run with -x; the library is checked on its own
. "$root/scripts/vendor/lib/corpus.sh"
# shellcheck source=scripts/vendor/lib/pinned.sh
# shellcheck disable=SC1091 # shellcheck is not run with -x; the library is checked on its own
. "$root/scripts/vendor/lib/pinned.sh"

corpus_require curl shasum awk
pinned_begin

registry=https://packages.fhir.org
cc0='CC0-1.0: the license of the package manifest'
cached='The registry tarball as served, kept in the cache for its size.'
read_by=$'#808 (a received document validated in full by FerroBRIDGE\x27s\n  profile validator), the testkit and the receive tests'

pin cache hl7.fhir.r4.core-4.0.1.tgz "4.0.1" "$registry/hl7.fhir.r4.core/4.0.1" \
  ebd7731df7d36b5b7d39d5fb6c9d77b44bb7fe5742f1a2e87f164738c3289d44 "$cc0" \
  "$cached Every package of the closure depends on it."
pin cache hl7.fhir.eu.base-2.0.0.tgz "2.0.0 (FHIR 4.0.1)" "$registry/hl7.fhir.eu.base/2.0.0" \
  b2858677ae11245bbc768ced2e205c5354ebf71ae8d7a7a0f2915c3eb6124999 "$cc0" \
  "$cached The version hl7.fhir.eu.eps 1.0.0-ballot and every MyHealth@EU guide of scripts/vendor/myhealth-eu.sh depend on; scripts/vendor/eehrxf.sh commits 2.0.1."
pin cache hl7.fhir.uv.extensions.r4-5.2.0.tgz "5.2.0 (FHIR 4.0.1)" "$registry/hl7.fhir.uv.extensions.r4/5.2.0" \
  b406e75575f05676559d0759770c5939d023ee72fb2ef38e0b3259328487720a "$cc0" "$cached"
pin cache hl7.fhir.uv.extensions.r4-5.3.0.tgz "5.3.0 (FHIR 4.0.1)" "$registry/hl7.fhir.uv.extensions.r4/5.3.0" \
  dfbc3ac95df91ed845cc6b60920d2875f679361fa0e16f227cee93c4a9ab2104 "$cc0" "$cached"
pin cache hl7.fhir.uv.xver-r5.r4-0.1.0.tgz "0.1.0 (FHIR 4.0.1)" "$registry/hl7.fhir.uv.xver-r5.r4/0.1.0" \
  7ee6f04d78ced803dd567559a0d178bafbd2d3b71db61bbbf6b15c796a1a664d "$cc0" "$cached"
pin cache hl7.terminology.r4-6.2.0.tgz "6.2.0 (FHIR 4.0.1)" "$registry/hl7.terminology.r4/6.2.0" \
  79404c9cc95491fc0155627cd039c401a6eb4748175328131e91b709a41300e2 "$cc0" "$cached"
pin cache hl7.terminology.r4-6.3.0.tgz "6.3.0 (FHIR 4.0.1)" "$registry/hl7.terminology.r4/6.3.0" \
  5e080e5343406f964022b086da713df374e410245c518166c5b1b93a800cdd71 "$cc0" "$cached"
pin cache hl7.terminology.r4-6.5.0.tgz "6.5.0 (FHIR 4.0.1)" "$registry/hl7.terminology.r4/6.5.0" \
  a28b638483a11df696ed92198276236d759e41c7a3a8960c9e7e7d0a1185bd06 "$cc0" "$cached"
pin cache hl7.terminology.r4-7.1.0.tgz "7.1.0 (FHIR 4.0.1)" "$registry/hl7.terminology.r4/7.1.0" \
  1cb0cd5601972925fcd04f2c175d9cc63a9ecd9346a91a6e735f1a865dc5fba1 "$cc0" "$cached"
pin cache hl7.terminology.r4-7.3.0.tgz "7.3.0 (FHIR 4.0.1)" "$registry/hl7.terminology.r4/7.3.0" \
  1a1ef2aa22ecc820341267f2bdba3b2d1f4adafb9bdddfc9e51c611cd64f3b54 "$cc0" "$cached"
pin cache hl7.fhir.uv.ipa-1.1.0.tgz "1.1.0 (FHIR 4.0.1)" "$registry/hl7.fhir.uv.ipa/1.1.0" \
  013b9f91683c496fc09eed93a8798b47dcbfb775587890fa3e11253a2409feef "$cc0" "$cached"
pin cache hl7.fhir.uv.smart-app-launch-2.0.0.tgz "2.0.0 (FHIR 4.0.1)" "$registry/hl7.fhir.uv.smart-app-launch/2.0.0" \
  627e7a64e7abe130201fbae2ee7d2cb85d7d94972458d302c4d06d59e2c7d084 \
  'CC-BY-4.0: the license of the package manifest' "$cached"
pin cache hl7.fhir.uv.ips-1.1.0.tgz "1.1.0 (FHIR 4.0.1)" "$registry/hl7.fhir.uv.ips/1.1.0" \
  403c4141101810e924f2928287985084819d8a5cc3a62e2b3840a557129840ef "$cc0" \
  "$cached The version myhealth.eu.fhir.mvc-package 9.1.0 depends on; scripts/vendor/eehrxf.sh commits 2.0.0."
pin cache hl7.terminology.r4-5.0.0.tgz "5.0.0 (FHIR 4.0.1)" "$registry/hl7.terminology.r4/5.0.0" \
  c863bef14eddb01d2884d8f14826b9b152f9fcef6b99e107025136af69ce2c18 "$cc0" "$cached"
pin cache fhir.dicom-2022.4.20221006.tgz "2022.4.20221006 (FHIR 4.0.1)" "$registry/fhir.dicom/2022.4.20221006" \
  117a6137c7f08220a92aadaec23f10e603730fc13b583d46011a777a1f23e7ed \
  'free: the license of the package manifest' "$cached The DICOM code systems hl7.fhir.uv.ips 1.1.0 depends on."
pinned_corpus fhir-packages "FHIR package closure of the Patient Summary" \
  "the FHIR packages of the HL7 Europe Patient Summary's dependency closure" \
  "The FHIR packages the manifests of the committed HL7 Europe packages name
and this repository does not commit, each the tarball of
\`packages.fhir.org\` at the exact version a manifest names. Every one
declares CC0-1.0 in its manifest except SMART App Launch, which declares
CC-BY-4.0, and the DICOM code systems, which declare \`free\`; they are kept
in the cache only for their size (58 MB)." "" "$read_by"

# The packages the manifests of the MyHealth@EU guides and of the HL7 Europe
# re-pins name that neither corpus above nor a committed one holds (#1306).
# A corpus of their own, so the Patient Summary's set stays the closure the
# receive tests validate against.
read_by_myhealth=$'#1306 (the dependency closure of the MyHealth@EU guides of\n  #1290), and the testkit\x27s myhealth_eu tests'
pin cache hl7.terminology.r4-7.2.0.tgz "7.2.0 (FHIR 4.0.1)" "$registry/hl7.terminology.r4/7.2.0" \
  f8c33fd30f8daf78f7496540a841e3fd20585279c0e785fb97394e44d6f24fee "$cc0" \
  "$cached The version the MyHealth@EU Patient Summary, ePrescription and eDispensation and Vaccination guides depend on."
pin cache hl7.terminology.r4-7.4.0.tgz "7.4.0 (FHIR 4.0.1)" "$registry/hl7.terminology.r4/7.4.0" \
  1dc558c204f5ee1f2b96ab9a8cd83d0811475b08a4e06a7c2bcea55d1ab116ed "$cc0" \
  "$cached The version hl7.fhir.eu.laboratory 2.1.0 and hl7.fhir.eu.hdr 1.0.0 depend on."
pin cache hl7.terminology.r4-7.5.0.tgz "7.5.0 (FHIR 4.0.1)" "$registry/hl7.terminology.r4/7.5.0" \
  1da3004587602c3f5120061abc2309fef1f96668a477a9964354fa9af6fa6e60 "$cc0" \
  "$cached The version the MyHealth@EU Core 1.0.1, Laboratory Report 9.2.0 and Hospital Discharge Report 9.2.0 CI builds depend on."
pin cache hl7.fhir.uv.extensions.r4-5.4.0.tgz "5.4.0 (FHIR 4.0.1)" "$registry/hl7.fhir.uv.extensions.r4/5.4.0" \
  e93eb1ece7d14e6b3dfaa7af5ac510577957cb5fd2b61ef95cdcfbbdca81c96d "$cc0" \
  "$cached The version the MyHealth@EU MVC package 10.1.0 depends on."
pin cache hl7.fhir.uv.extensions.r4-5.4.1.tgz "5.4.1 (FHIR 4.0.1)" "$registry/hl7.fhir.uv.extensions.r4/5.4.1" \
  6f8d9d176d3d84c7579892e3100fef8b51345e0f501bd6a85335a49ae4c761ac "$cc0" \
  "$cached The version the MyHealth@EU Core 1.0.1 and Laboratory Report 9.2.0 CI builds of 2026-12-02 and the Hospital Discharge Report 9.2.0 CI build of 2026-12-07 depend on."
pin cache hl7.fhir.uv.xver-r5.r4-0.0.1-snapshot-2.tgz "0.0.1-snapshot-2 (FHIR 4.0.1)" \
  "$registry/hl7.fhir.uv.xver-r5.r4/0.0.1-snapshot-2" \
  e28ec496b04c9fa681b4c4971afb4fefc56f4dc45f2680c2935b589656731946 "$cc0" \
  "$cached The version the MyHealth@EU NCPeH API and Medical Imaging Report guides depend on."
pinned_corpus fhir-packages-myhealth-eu "FHIR package closure of the MyHealth@EU guides" \
  "the FHIR packages the MyHealth@EU guides and the HL7 Europe re-pins name beside the Patient Summary's closure" \
  "The FHIR packages the manifests of the MyHealth@EU guides, of HL7 Europe
Laboratory Report 2.1.0 and of Hospital Discharge Report 1.0.0 name that
neither the Patient Summary's closure nor a committed package holds, each
the tarball of \`packages.fhir.org\` at the exact version a manifest names.
Every one declares CC0-1.0 in its manifest; they are kept in the cache only
for their size (19 MB)." "" "$read_by_myhealth"

# The packages the HL7 Europe Imaging Report 1.0.0-ballot manifest and its
# dependencies name that no corpus above nor a committed package holds
# (#1716, #1785). A corpus of its own, so each closure above stays the one
# its tests validate against.
read_by_imaging=$'#1785 (the imaging report the gateway writes, held to\n  BundleReportEuImaging), #1716, and the testkit\x27s imaging closure'
cc_by='CC-BY-4.0: the license of the package manifest'
pin cache hl7.fhir.eu.base-2.0.0-ballot.tgz "2.0.0-ballot (FHIR 4.0.1)" "$registry/hl7.fhir.eu.base/2.0.0-ballot" \
  8fce7bef955e58cb677721e5ce9f1c7716e45f336f2f02cd4fb76edc6922eb31 "$cc0" \
  "$cached The version hl7.fhir.eu.imaging 1.0.0-ballot and hl7.fhir.eu.health-data-api 1.0.0-ballot depend on."
pin cache hl7.fhir.eu.extensions.r4-1.2.0.tgz "1.2.0 (FHIR 4.0.1)" "$registry/hl7.fhir.eu.extensions.r4/1.2.0" \
  74ade1e941c1972d7adaceaad54c709ff1dc3226b3d6a180ab700bf869945377 "$cc0" \
  "$cached The version hl7.fhir.eu.imaging 1.0.0-ballot and hl7.fhir.eu.base 2.0.0-ballot depend on."
pin cache hl7.terminology.r4-7.0.1.tgz "7.0.1 (FHIR 4.0.1)" "$registry/hl7.terminology.r4/7.0.1" \
  7e88619af8d6ec06f0f521a64800da7d8197ceb1c451c293ec1b796efce3840e "$cc0" \
  "$cached The version hl7.fhir.eu.base 2.0.0-ballot and hl7.fhir.eu.extensions.r4 1.2.0 depend on."
pin cache fhir.dicom-2025.3.20250714.tgz "2025.3.20250714 (FHIR 4.0.1)" "$registry/fhir.dicom/2025.3.20250714" \
  f101876ed4463ac7b814ba0e38c97cc2a8b15aecaee66916f4644946443ba303 \
  'free: the license of the package manifest' "$cached The DICOM code systems hl7.fhir.eu.imaging 1.0.0-ballot depends on."
pin cache ihe.iti.mhd-4.2.3.tgz "4.2.3 (FHIR 4.0.1)" "$registry/ihe.iti.mhd/4.2.3" \
  0a11808dd94c9eac87e4ee56f0f08c2e782f022df9554acf31a3bb64a2624f2e "$cc_by" \
  "$cached The version hl7.fhir.eu.imaging 1.0.0-ballot depends on, which meets the 4.2.x of hl7.fhir.eu.health-data-api 1.0.0-ballot."
pin cache ihe.iti.pdqm-3.2.0.tgz "3.2.0 (FHIR 4.0.1)" "$registry/ihe.iti.pdqm/3.2.0" \
  61e09fbee991ff7c131b6ba5474921001e07782209961f3e85cee5f3ebcaedc2 "$cc_by" \
  "$cached The newest release of the 3.2.x hl7.fhir.eu.health-data-api 1.0.0-ballot depends on."
pin cache ihe.iti.balp-1.1.4.tgz "1.1.4 (FHIR 4.0.1)" "$registry/ihe.iti.balp/1.1.4" \
  be46dda3088ee9d486d7163458dc5a4d7192e8a1c587fd47e2beb70e4bcefa90 "$cc_by" \
  "$cached The version ihe.iti.mhd 4.2.3 depends on, which meets the 1.1.x of ihe.iti.pdqm 3.2.0."
pin cache ihe.formatcode.fhir-1.4.0.tgz "1.4.0 (FHIR 4.0.1)" "$registry/ihe.formatcode.fhir/1.4.0" \
  d803d12f3b51940ae44f8a72372918cc409052e072d7e22bc968de58e301a34c "$cc_by" \
  "$cached The only release of the 1.4.x ihe.iti.mhd 4.2.3 depends on."
pinned_corpus fhir-packages-imaging "FHIR package closure of the Imaging Report" \
  "the FHIR packages the HL7 Europe Imaging Report's dependency closure names beside the closures above" \
  "The FHIR packages the manifests of HL7 Europe Imaging Report 1.0.0-ballot,
HL7 Europe Health Data API 1.0.0-ballot and their dependencies name that
neither closure above nor a committed package holds, each the tarball of
\`packages.fhir.org\` at the exact version a manifest names, or the newest
release of the patch range it names. The HL7 packages declare CC0-1.0, the
IHE packages CC-BY-4.0 and the DICOM code systems \`free\`; they are kept in
the cache only, as the closures above are (7 MB)." "" "$read_by_imaging"

# The packages the MyHealth@EU NCPeH API 9.1.1-ci closure names through
# ihe.iti.mhd 4.2.2 that no corpus above nor a committed package holds
# (#1949). A corpus of its own, so each closure above stays the one its
# tests validate against.
read_by_ncp_api=$'#1949 (each list entry the gateway writes, held to\n  DocumentReference-minimal), and the testkit\x27s NCPeH API closure'
pin cache hl7.terminology.r4-5.5.0.tgz "5.5.0 (FHIR 4.0.1)" "$registry/hl7.terminology.r4/5.5.0" \
  0bc96d49e4892a91e2b087e4c8b90c3ba307e1a18dc32dca6967a0f10adb2e28 "$cc0" \
  "$cached The version ihe.iti.mhd 4.2.2 depends on."
pin cache hl7.fhir.uv.extensions.r4-5.1.0.tgz "5.1.0 (FHIR 4.0.1)" "$registry/hl7.fhir.uv.extensions.r4/5.1.0" \
  f96eec24d8ad2c043cf295acdfab46b01e0e1fcc568740aab3fd1acee4cb0456 "$cc0" \
  "$cached The version ihe.iti.mhd 4.2.2 depends on."
pin cache ihe.formatcode.fhir-1.2.0.tgz "1.2.0 (FHIR 4.0.1)" "$registry/ihe.formatcode.fhir/1.2.0" \
  46a669d09c435e71296677dfbb9676d177eb74fa69e4c7a4ddb562552e050ff3 "$cc_by" \
  "$cached The only release of the 1.2.x ihe.iti.mhd 4.2.2 depends on."
pin cache hl7.terminology.r4-5.3.0.tgz "5.3.0 (FHIR 4.0.1)" "$registry/hl7.terminology.r4/5.3.0" \
  c5bc37a30763994de424fadfde536ee9d492aab8fa5ccdbe8eb4f2912fe3248a "$cc0" \
  "$cached The version ihe.formatcode.fhir 1.2.0 depends on."
pin cache hl7.fhir.uv.extensions.r4-1.0.0.tgz "1.0.0 (FHIR 4.0.1)" "$registry/hl7.fhir.uv.extensions.r4/1.0.0" \
  b270eb5b0ea3d015398a5af6c86cab2718070cbb850e366ef050ce6d6eb4a9d3 "$cc0" \
  "$cached The version ihe.formatcode.fhir 1.2.0 depends on."
pinned_corpus fhir-packages-ncp-api "FHIR package closure of the NCPeH API" \
  "the FHIR packages the MyHealth@EU NCPeH API's dependency closure names beside the closures above" \
  "The FHIR packages the manifests of \`myhealth.eu.fhir.ncp-api\` 9.1.1-ci,
\`ihe.iti.mhd\` 4.2.2 and their dependencies name that no closure above nor
a committed package holds, each the tarball of \`packages.fhir.org\` at the
exact version a manifest names, or the newest release of the patch range it
names. The HL7 packages declare CC0-1.0 and the IHE package CC-BY-4.0; they
are kept in the cache only, as the closures above are (15 MB)." "" "$read_by_ncp_api"

say "done"
