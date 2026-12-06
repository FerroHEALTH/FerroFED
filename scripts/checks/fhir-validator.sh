#!/usr/bin/env bash
# SPDX-FileCopyrightText: Cadasto B.V.
# SPDX-License-Identifier: BUSL-1.1
# The exchange-format validator lane (#688; no specification governs the
# lane: our own design). The tests that write an exchange-format document
# and hold it to the vendored profiles also write it to the directory
# FERROFED_EMIT_DIR names; this script runs HL7's FHIR Validator
# (validator_cli.jar of hapifhir/org.hl7.fhir.core) over every one of them,
# the patient summaries against IGS and each other category against
# EEHRXF_CHECKS (#2098), and fails on an error. It is evidence for the technical documentation and
# is never shipped.
#
# The validator runs offline: no terminology server (-tx n/a), no HTTP access
# at all (-no-http-access), and every package it reads comes from a package
# cache this script fills before the run:
#
#   - the vendored packages under docs/specs/: the two that hold every profile
#     the documents claim, hl7.fhir.eu.eps 1.0.0-ballot and hl7.fhir.eu.base
#     2.0.1, and the MyHealth@EU value sets those profiles bind are loaded
#     with -ig, and the vendored packages their dependencies name are put in
#     the cache beside them;
#   - the packages their dependencies name that the repository does not
#     vendor (the FHIR R4 core, HL7 Terminology, the HL7 extension packages,
#     IPS 1.1.0, IPA, SMART App Launch and DICOM), each fetched from the
#     FHIR package registry at the exact version a dependency names and
#     checked against the sha256 in REGISTRY_PACKAGES below. They are the
#     validator's inputs, pinned like the jar, and are never committed.
#
# A run fails on an issue of severity error or fatal, on a document the
# output names no outcome for, and on a claimed profile the validator could
# not find (VALIDATION_VAL_PROFILE_UNKNOWN and its kin, whatever severity it
# reports them at), so a claim is never left unchecked. Warnings and
# information never fail a run: among them are the terminology messages of an
# offline run, a code or value set no loaded package defines, which the
# validator cannot check without a terminology server. Every issue is listed
# in summary.tsv and counted in summary.md, so none is hidden. Example URLs
# are admitted (-allow-example-urls true) because the test documents name
# their entries under gateway.example.org, a name RFC 6761 section 6.5
# reserves for examples.
#
# Usage:
#   FHIR_VALIDATOR_VERSION=x.y.z FHIR_VALIDATOR_SHA256=<hex> \
#     scripts/checks/fhir-validator.sh DOCUMENTS OUT
#   scripts/checks/fhir-validator.sh --judge OUTPUT DOCUMENTS OUT
#   scripts/checks/fhir-validator.sh --self-test
#   FHIR_VALIDATOR_VERSION=x.y.z FHIR_VALIDATOR_SHA256=<hex> \
#     scripts/checks/fhir-validator.sh --cache-key
#
# DOCUMENTS is the directory the tests wrote (FERROFED_EMIT_DIR), OUT the
# directory the results go to: validation.json (the validator's
# OperationOutcome output), validation.html, validator.log, summary.tsv and
# summary.md. FHIR_VALIDATOR_JAR names a local copy of the jar in place of a
# download; it is held to the same sha256. Every download is retried with
# backoff, and the CI job caches the downloads directory under the key
# --cache-key prints, so a run with the cache warm fetches nothing. --judge
# reads an existing validator output alone. Needs java 17 or later, curl, jq, tar and
# sha256sum or shasum. Exit 1 naming each failure; 0 otherwise.
set -euo pipefail
cd "$(dirname "$0")/../.."

readonly REGISTRY=https://packages.fhir.org
readonly RELEASES=https://github.com/hapifhir/org.hl7.fhir.core/releases/download

# The vendored packages loaded with -ig: the ones holding the profiles the
# documents claim (bundle-eu-eps, composition-eu-eps, patient-eu-eps and the
# EU core profile a mapped section writes to), and the MyHealth@EU Master
# Value Sets Catalogue at its CI build (#1951), whose value sets those
# profiles bind (such as eHDSIAllergenNoDrug), so the bindings are checked
# offline.
readonly IGS="\
docs/specs/eu-hl7-eps/hl7.fhir.eu.eps-1.0.0-ballot.tgz
docs/specs/eu-hl7-base/hl7.fhir.eu.base-2.0.1.tgz
docs/specs/ehdsi-mvc/myhealth.eu.fhir.mvc-package-10.1.0.tgz"

# The vendored packages the dependencies of IGS name, put in the cache.
readonly VENDORED="\
docs/specs/hl7-ips/hl7.fhir.uv.ips-2.0.0.tgz
docs/specs/eu-hl7-extensions/hl7.fhir.eu.extensions.r4-1.3.0.tgz
docs/specs/eu-hl7-extensions/hl7.fhir.eu.extensions.r4-1.3.1.tgz
docs/specs/ihe-pharm-mpd/ihe.pharm.mpd.r4-1.0.0-comment-2.tgz"

# The documents the tests write beside the patient summaries, one
# "directory<TAB>packages" record per line: a directory under DOCUMENTS and
# the space-separated vendored packages holding every profile its documents
# claim, each loaded with -ig (#2098). Their dependency closures are in the
# cache with the packages below. A laboratory report is held to HL7 Europe
# Laboratory 2.1.0: the 2.0.0 DiagnosticReport-eu-lab names the subject
# profile patient-animal-eu-core, which hl7.fhir.eu.base 2.0.0, its declared
# dependency, does not define, and 2.1.0 no longer names it.
readonly EEHRXF_CHECKS="\
myhealth-eu/laboratory	docs/specs/eu-hl7-laboratory/hl7.fhir.eu.laboratory-2.1.0.tgz
myhealth-eu/discharge	docs/specs/eu-hl7-hdr/hl7.fhir.eu.hdr-1.0.0.tgz docs/specs/ehdsi-hdr/myhealth.eu.fhir.hdr-9.2.0.tgz docs/specs/ehdsi-core/myhealth.eu.fhir.core-1.0.1.tgz
myhealth-eu/vaccination	docs/specs/ehdsi-euvac/myhealth.eu.fhir.euvac-10.0.0-preview.tgz docs/specs/ehdsi-core/myhealth.eu.fhir.core-1.0.1.tgz
myhealth-eu/imaging	docs/specs/eu-hl7-imaging/hl7.fhir.eu.imaging-1.0.0-ballot.tgz
myhealth-eu/prescription	docs/specs/eu-hl7-mpd/hl7.fhir.eu.mpd-1.0.0.tgz"

# The MyHealth@EU guides each document the tests write is held to (#1952,
# #2041), one "guide<TAB>tarball<TAB>profile<TAB>documents" record per line:
# the guide's package, the profile every document is validated against with
# -profile, and the documents, a directory under DOCUMENTS or `patients`
# for the Patient of every document. The Patient Summary guide reads the
# summaries written with `[eehrxf.terminology] transcode = "myhealth-eu"`
# (#2039). The guides and the vendored packages of their closure are put in
# the cache beside the packages above.
readonly MYHEALTH_EU_CHECKS="\
core	docs/specs/ehdsi-core/myhealth.eu.fhir.core-1.0.1.tgz	http://fhir.ehdsi.eu/core/StructureDefinition/patient-myhealtheu-core	patients
eps	docs/specs/ehdsi-eps/myhealth.eu.fhir.eps-1.0.0-poc.tgz	http://fhir.ehdsi.eu/eps/StructureDefinition/bundle-eps-myhealtheu	myhealth-eu/summary
epd	docs/specs/ehdsi-epd/myhealth.eu.fhir.epd-1.0.0-poc.tgz	http://fhir.ehdsi.eu/epd/StructureDefinition/MedicationRequest-myhealtheu-epd	myhealth-eu/prescription
imaging	docs/specs/ehdsi-imaging/myhealth.eu.fhir.imaging-9.1.1.tgz	http://fhir.ehdsi.eu/imaging/StructureDefinition/bundle-img-myhealtheu	myhealth-eu/imaging
laboratory	docs/specs/ehdsi-laboratory/myhealth.eu.fhir.laboratory-9.2.0.tgz	http://fhir.ehdsi.eu/laboratory/StructureDefinition/Bundle-lab-myhealtheu	myhealth-eu/laboratory
discharge	docs/specs/ehdsi-hdr/myhealth.eu.fhir.hdr-9.2.0.tgz	http://fhir.ehdsi.eu/hdr/StructureDefinition/bundle-hdr-myhealtheu	myhealth-eu/discharge
vaccination	docs/specs/ehdsi-euvac/myhealth.eu.fhir.euvac-10.0.0-preview.tgz	http://fhir.ehdsi.eu/euvac/StructureDefinition/bundle-euvac-myhealtheu	myhealth-eu/vaccination"
readonly MYHEALTH_EU_VENDORED="\
docs/specs/ehdsi-core/myhealth.eu.fhir.core-1.0.1.tgz
docs/specs/ehdsi-laboratory/myhealth.eu.fhir.laboratory-9.2.0.tgz
docs/specs/ehdsi-hdr/myhealth.eu.fhir.hdr-9.2.0.tgz
docs/specs/ehdsi-euvac/myhealth.eu.fhir.euvac-10.0.0-preview.tgz
docs/specs/ehdsi-eps/myhealth.eu.fhir.eps-1.0.0-poc.tgz
docs/specs/ehdsi-epd/myhealth.eu.fhir.epd-1.0.0-poc.tgz
docs/specs/ehdsi-imaging/myhealth.eu.fhir.imaging-9.1.1.tgz
docs/specs/ehdsi-mvc/myhealth.eu.fhir.mvc-package-9.1.0.tgz
docs/specs/eu-hl7-mpd/hl7.fhir.eu.mpd-1.0.0.tgz
docs/specs/eu-hl7-imaging/hl7.fhir.eu.imaging-1.0.0-alpha.tgz
docs/specs/eu-hl7-base/hl7.fhir.eu.base-2.0.0-gamma.tgz
docs/specs/eu-hl7-imaging/hl7.fhir.eu.imaging-1.0.0-ballot.tgz
docs/specs/eu-hl7-health-data-api/hl7.fhir.eu.health-data-api-1.0.0-ballot.tgz
docs/specs/eu-hl7-laboratory/hl7.fhir.eu.laboratory-2.1.0.tgz
docs/specs/eu-hl7-hdr/hl7.fhir.eu.hdr-1.0.0.tgz
docs/specs/eu-xtehr-models/xtehr.eu.ehds.models-1.0.0.tgz
docs/specs/hl7-ips/hl7.fhir.uv.ips-2.0.1.tgz"

# The verdicts the MyHealth@EU checks recorded, which a run must reproduce.
readonly MYHEALTH_EU_RECORD=conformance/myhealth-eu-validation.tsv

# The rest of the dependency closure of IGS and of the MyHealth@EU guides,
# one "id<TAB>version<TAB>sha256" record per line, each the registry tarball
# at the version a dependency names, or the newest release of the patch
# range it names. Below them are the packages the validator loads by itself:
# hl7.fhir.xver-extensions, and hl7.terminology and hl7.fhir.uv.extensions,
# which it asks for at their newest version and, with no HTTP access, takes
# at the newest the cache holds; they are pinned at the versions the vendored
# manifests name for the R4 forms, with their own dependencies. A newer
# release of one of these never applies; a re-pin of a vendored package or
# of the validator re-derives the list.
readonly REGISTRY_PACKAGES="\
hl7.fhir.r4.core	4.0.1	ebd7731df7d36b5b7d39d5fb6c9d77b44bb7fe5742f1a2e87f164738c3289d44
hl7.fhir.eu.base	2.0.0	b2858677ae11245bbc768ced2e205c5354ebf71ae8d7a7a0f2915c3eb6124999
hl7.fhir.uv.extensions.r4	5.2.0	b406e75575f05676559d0759770c5939d023ee72fb2ef38e0b3259328487720a
hl7.fhir.uv.extensions.r4	5.3.0	dfbc3ac95df91ed845cc6b60920d2875f679361fa0e16f227cee93c4a9ab2104
hl7.fhir.uv.xver-r5.r4	0.1.0	7ee6f04d78ced803dd567559a0d178bafbd2d3b71db61bbbf6b15c796a1a664d
hl7.terminology.r4	6.2.0	79404c9cc95491fc0155627cd039c401a6eb4748175328131e91b709a41300e2
hl7.terminology.r4	6.3.0	5e080e5343406f964022b086da713df374e410245c518166c5b1b93a800cdd71
hl7.terminology.r4	6.5.0	a28b638483a11df696ed92198276236d759e41c7a3a8960c9e7e7d0a1185bd06
hl7.terminology.r4	7.1.0	1cb0cd5601972925fcd04f2c175d9cc63a9ecd9346a91a6e735f1a865dc5fba1
hl7.terminology.r4	7.3.0	1a1ef2aa22ecc820341267f2bdba3b2d1f4adafb9bdddfc9e51c611cd64f3b54
hl7.terminology.r4	7.5.0	1da3004587602c3f5120061abc2309fef1f96668a477a9964354fa9af6fa6e60
hl7.terminology.r4	7.2.0	f8c33fd30f8daf78f7496540a841e3fd20585279c0e785fb97394e44d6f24fee
hl7.terminology.r4	7.4.0	1dc558c204f5ee1f2b96ab9a8cd83d0811475b08a4e06a7c2bcea55d1ab116ed
hl7.fhir.uv.extensions.r4	5.4.0	e93eb1ece7d14e6b3dfaa7af5ac510577957cb5fd2b61ef95cdcfbbdca81c96d
hl7.fhir.uv.extensions.r4	5.4.1	6f8d9d176d3d84c7579892e3100fef8b51345e0f501bd6a85335a49ae4c761ac
hl7.fhir.uv.ipa	1.1.0	013b9f91683c496fc09eed93a8798b47dcbfb775587890fa3e11253a2409feef
hl7.fhir.uv.smart-app-launch	2.0.0	627e7a64e7abe130201fbae2ee7d2cb85d7d94972458d302c4d06d59e2c7d084
hl7.fhir.uv.ips	1.1.0	403c4141101810e924f2928287985084819d8a5cc3a62e2b3840a557129840ef
hl7.terminology.r4	5.0.0	c863bef14eddb01d2884d8f14826b9b152f9fcef6b99e107025136af69ce2c18
fhir.dicom	2022.4.20221006	117a6137c7f08220a92aadaec23f10e603730fc13b583d46011a777a1f23e7ed
hl7.fhir.xver-extensions	0.1.0	f3bb9fa2083402e88a02b41f433655274e8a1cca563211c8f7ba6fd0badf537a
hl7.terminology	7.3.0	8318f87cdcb44a6dfc5c197ca569c9b0499b06f45522324bfc4b4b810d51d4b9
hl7.fhir.uv.extensions	5.3.0	6e3a3f9929e05d2b813a3f98fa1ad2f5122fb6b2819fa73e6c5520002fb2c5b0
hl7.fhir.r5.core	5.0.0	74b27cd1bfce9e80eaceac431edf230b0945a443564fbf5512f82e5fa50a80d4
hl7.fhir.uv.extensions.r5	5.2.0	e02fc6eff0f37c1611a35aa93ef9aaa3b55ab7371a5c96f4d2a5834106a13170
hl7.fhir.uv.extensions.r5	5.3.0	f1039cac888d79ebd29878d7debe5e647ffe7ed962a9033da095258a03a06105
hl7.terminology.r5	7.1.0	473303108b5607aad7b910581739e8bbf3e61a625ed9e739c66e0ca597d4aefe
myhealth.eu.fhir.core	1.0.0	d40b9979dd971a76fc39452aee4091a5f79a9d46192ece7c28e70b4d429a9270
xtehr.eu.ehds.models	0.3.0	f2cb6b0b5b35cab33e9b618b38c54797ece61f5e2dda59982c952ecd9398865b
hl7.terminology.r5	7.0.1	f2de7264bd4a9c6771f211ee96b9952d32ab866e8b5d657884f8c375a34ffb87
hl7.terminology.r4	7.0.1	7e88619af8d6ec06f0f521a64800da7d8197ceb1c451c293ec1b796efce3840e
hl7.fhir.eu.extensions.r4	1.2.0	74ade1e941c1972d7adaceaad54c709ff1dc3226b3d6a180ab700bf869945377
hl7.fhir.uv.xver-r5.r4	0.0.1-snapshot-2	e28ec496b04c9fa681b4c4971afb4fefc56f4dc45f2680c2935b589656731946
ihe.iti.mhd	4.2.3	0a11808dd94c9eac87e4ee56f0f08c2e782f022df9554acf31a3bb64a2624f2e
ihe.iti.balp	1.1.4	be46dda3088ee9d486d7163458dc5a4d7192e8a1c587fd47e2beb70e4bcefa90
ihe.formatcode.fhir	1.4.0	d803d12f3b51940ae44f8a72372918cc409052e072d7e22bc968de58e301a34c
fhir.dicom	2025.3.20250714	f101876ed4463ac7b814ba0e38c97cc2a8b15aecaee66916f4644946443ba303
hl7.fhir.eu.base	2.0.0-ballot	8fce7bef955e58cb677721e5ce9f1c7716e45f336f2f02cd4fb76edc6922eb31
ihe.iti.pdqm	3.2.0	61e09fbee991ff7c131b6ba5474921001e07782209961f3e85cee5f3ebcaedc2"

fail=0
bad() {
  local message="$1"
  echo "::error::$message" >&2
  fail=1
}

# sha256 FILE: the hex SHA-256 of FILE.
sha256() {
  local file="$1"
  if command -v sha256sum > /dev/null 2>&1; then
    sha256sum "$file" | awk '{ print $1 }'
  else
    shasum -a 256 "$file" | awk '{ print $1 }'
  fi
}

# The attempts fetch makes at one URL, and the delay before the second in
# seconds, doubled before each one after it.
readonly FETCH_ATTEMPTS=5
FETCH_DELAY=2

# download URL FILE: downloads URL to FILE in up to FETCH_ATTEMPTS attempts,
# backing off between them. curl's own --retry leaves a failed name lookup
# (exit 6) alone, which is the failure a registry outage shows, so every
# failure is retried here; the last one is named with the host it came from.
download() {
  local url="$1" file="$2" attempt=1 delay="$FETCH_DELAY" code=0 host
  host="${url#*://}"
  host="${host%%/*}"
  while :; do
    code=0
    curl -sSfL -o "$file.part" "$url" || code=$?
    if [[ "$code" -eq 0 ]]; then
      mv "$file.part" "$file"
      return 0
    fi
    rm -f "$file.part"
    if [[ "$attempt" -ge "$FETCH_ATTEMPTS" ]]; then
      echo "::error::$host did not serve $url in $attempt attempts (curl exit $code on the last); the package registry or the release host is unreachable, re-run once it answers" >&2
      return 1
    fi
    echo "fetch: $host: curl exit $code on attempt $attempt, retrying in ${delay}s" >&2
    sleep "$delay"
    attempt=$((attempt + 1))
    delay=$((delay * 2))
  done
}

# fetch URL FILE SHA256: downloads URL to FILE unless it is there, from the
# cache the CI job restores into the downloads directory, and holds it to
# SHA256.
fetch() {
  local url="$1" file="$2" want="$3" got
  if [[ ! -f "$file" ]]; then
    download "$url" "$file" || return 1
  fi
  got="$(sha256 "$file")"
  if [[ "$got" != "$want" ]]; then
    echo "::error::$url has sha256 $got, pinned $want" >&2
    rm -f "$file"
    return 1
  fi
}

# cache_package CACHE TARBALL: unpacks TARBALL into the package cache CACHE
# under the id#version its own manifest names, the layout the FHIR package
# cache uses.
cache_package() {
  local cache="$1" tarball="$2" name
  name="$(tar -xzOf "$tarball" package/package.json | jq -r '"\(.name)#\(.version)"')"
  case "$name" in
  *'#'*) ;;
  *)
    echo "::error::$tarball has no package/package.json naming its id and version" >&2
    return 1
    ;;
  esac
  rm -rf "${cache:?}/$name"
  mkdir -p "$cache/$name"
  tar -xzf "$tarball" -C "$cache/$name"
  [[ -f "$cache/$name/package/package.json" ]] || {
    echo "::error::$tarball did not unpack to package/" >&2
    return 1
  }
  echo "cached $name"
}

# issues OUTPUT: one "file<TAB>severity<TAB>message-id<TAB>where<TAB>text"
# line per issue of the validator output OUTPUT, a single OperationOutcome or
# a Bundle of them, each naming its file in the operationoutcome-file
# extension. The file is its base name.
issues() {
  local output="$1"
  jq -r '
    def ext($name): (.extension // []) | map(select((.url // "") | endswith("/" + $name))) | .[0];
    (if .resourceType == "Bundle" then [.entry[]?.resource] else [.] end)[]
    | (ext("operationoutcome-file") | .valueString // "") as $file
    | ($file | split("/") | last) as $base
    | .issue[]?
    | [ $base,
        (.severity // ""),
        (ext("operationoutcome-message-id") | (.valueCode // .valueString // "")),
        (((.expression // .location // []) | .[0]) // ""),
        ((.details.text // .diagnostics // "") | gsub("[\t\r\n]"; " "))
      ]
    | @tsv' "$output"
}

# outcome_files OUTPUT: the base name of every file the validator output
# OUTPUT holds an outcome for, one per line.
outcome_files() {
  local output="$1"
  jq -r '
    (if .resourceType == "Bundle" then [.entry[]?.resource] else [.] end)[]
    | (.extension // []) | map(select((.url // "") | endswith("/operationoutcome-file"))) | .[0].valueString // empty
    | split("/") | last' "$output"
}

# judge OUTPUT DOCUMENTS OUT: holds the validator output OUTPUT for the
# documents in DOCUMENTS to the rules in the header, writes summary.tsv and
# summary.md to OUT, and returns 1 when a run fails.
judge() {
  local output="$1" documents="$2" out="$3" status=0 doc base n=0 outcomes failing
  mkdir -p "$out"
  if ! jq -e '.resourceType == "Bundle" or .resourceType == "OperationOutcome"' "$output" > /dev/null 2>&1; then
    echo "::error::$output is no OperationOutcome and no Bundle of them" >&2
    return 1
  fi
  {
    printf 'file\tseverity\tmessage-id\twhere\ttext\n'
    issues "$output"
  } > "$out/summary.tsv"
  outcomes="$(outcome_files "$output" | sort -u)"
  for doc in "$documents"/*.json; do
    [[ -f "$doc" ]] || continue
    n=$((n + 1))
    base="${doc##*/}"
    # A single OperationOutcome may carry no file extension: it is the one
    # document's outcome.
    if [[ -z "$outcomes" ]] && jq -e '.resourceType == "OperationOutcome"' "$output" > /dev/null; then
      continue
    fi
    if ! grep -qxF "$base" <<< "$outcomes"; then
      echo "::error::the validator output names no outcome for $base" >&2
      status=1
    fi
  done
  if [[ "$n" -eq 0 ]]; then
    echo "::error::$documents holds no document: did the tests run with FERROFED_EMIT_DIR set?" >&2
    status=1
  fi
  failing="$(awk -F '\t' '
    NR > 1 {
      unknown = ($3 ~ /^(VALIDATION_VAL_PROFILE_UNKNOWN|Validation_VAL_Profile_Unknown|Validation_VAL_Unknown_Profile|VALIDATION_VAL_GLOBAL_PROFILE_UNKNOWN)/) \
        || ($5 ~ /has not been checked because it could not be found/)
      if ($2 == "error" || $2 == "fatal" || unknown) print
    }' "$out/summary.tsv")"
  if [[ -n "$failing" ]]; then
    while IFS=$'\t' read -r file severity id where text; do
      echo "::error::$file: $severity ${id:+[$id] }at ${where:-?}: $text" >&2
    done <<< "$failing"
    status=1
  fi
  {
    echo "## HL7 FHIR Validator over the exchange-format documents"
    echo
    echo "$n document(s); a run fails on an error, a fatal issue or an unchecked profile claim."
    echo
    echo "| Document | fatal | error | warning | information |"
    echo "|---|---|---|---|---|"
    awk -F '\t' '
      NR > 1 { c[$1 SUBSEP $2]++; f[$1] = 1 }
      END {
        for (file in f) {
          printf "| %s | %d | %d | %d | %d |\n", file, c[file SUBSEP "fatal"], c[file SUBSEP "error"], c[file SUBSEP "warning"], c[file SUBSEP "information"]
        }
      }' "$out/summary.tsv" | sort
    echo
    echo "### Warnings by message id"
    echo
    awk -F '\t' 'NR > 1 && $2 == "warning" { c[($3 == "" ? "(none)" : $3)]++ } END { for (id in c) printf "- %s: %d\n", id, c[id] }' "$out/summary.tsv" | sort
    if [[ -n "$failing" ]]; then
      echo
      echo "### Failing issues"
      echo
      while IFS=$'\t' read -r file severity id where text; do
        echo "- \`$file\` $severity ${id:+\`$id\` }at \`${where:-?}\`: $text"
      done <<< "$failing"
    fi
  } > "$out/summary.md"
  cat "$out/summary.md"
  return "$status"
}

# run DOCUMENTS OUT: fills the package cache, fetches the jar, runs the
# validator offline over every document in DOCUMENTS and judges its output.
# prepare: fills the package cache at $home/.fhir/packages with every
# package of the two closures and fetches the jar; sets jar and home.
prepare() {
  : "${FHIR_VALIDATOR_VERSION:?the validator version to run}"
  : "${FHIR_VALIDATOR_SHA256:?the sha256 of validator_cli.jar at that version}"
  command -v java > /dev/null 2>&1 || {
    echo "::error::java is not on PATH; the validator needs Java 17 or later" >&2
    return 1
  }
  local work="${RUNNER_TEMP:-${TMPDIR:-/tmp}}/fhir-validator"
  home="$work/home"
  local downloads="$work/downloads"
  local cache="$home/.fhir/packages"
  mkdir -p "$downloads" "$out"
  rm -rf "$home"
  mkdir -p "$home"

  jar="${FHIR_VALIDATOR_JAR:-$downloads/validator_cli-$FHIR_VALIDATOR_VERSION.jar}"
  fetch "$RELEASES/$FHIR_VALIDATOR_VERSION/validator_cli.jar" "$jar" "$FHIR_VALIDATOR_SHA256"

  # The validator writes the packages.ini of its own cache version into an
  # empty cache and clears a cache whose packages.ini it does not accept, so
  # it creates the cache first; each package then goes in an id#version
  # folder holding the unpacked tarball.
  java -Duser.home="$home" -jar "$jar" -help > "$work/init.log" 2>&1 || true
  if [[ ! -f "$cache/packages.ini" ]]; then
    cat "$work/init.log" >&2
    echo "::error::the validator created no package cache at $cache" >&2
    return 1
  fi

  local id version digest tarball
  while IFS=$'\t' read -r id version digest; do
    [[ -n "$id" ]] || continue
    tarball="$downloads/$id-$version.tgz"
    fetch "$REGISTRY/$id/$version" "$tarball" "$digest"
    cache_package "$cache" "$tarball"
  done <<< "$REGISTRY_PACKAGES"
  while IFS= read -r tarball; do
    [[ -n "$tarball" ]] || continue
    cache_package "$cache" "$tarball"
  done <<< "$IGS
$VENDORED
$MYHEALTH_EU_VENDORED"
}

# check_set OUT DOCDIR IGLIST DOC...: runs the validator over each DOC with
# every package of the whitespace-separated IGLIST loaded with -ig, writes its
# output under OUT, and judges it, every document of DOCDIR needing an
# outcome.
check_set() {
  local out="$1" docdir="$2" iglist="$3"
  shift 3
  local docs=() doc tarball igs=() code=0
  for doc in "$@"; do
    [[ -f "$doc" ]] && docs+=("$doc")
  done
  if [[ "${#docs[@]}" -eq 0 ]]; then
    echo "::error::$docdir holds no document: did the tests run with FERROFED_EMIT_DIR set?" >&2
    return 1
  fi
  for tarball in $iglist; do
    igs+=(-ig "$tarball")
  done
  mkdir -p "$out"
  java -Xmx6g -Duser.home="$home" -jar "$jar" \
    ${docs[@]+"${docs[@]}"} \
    -version 4.0.1 \
    -tx n/a \
    -no-http-access \
    -allow-example-urls true \
    ${igs[@]+"${igs[@]}"} \
    -output "$out/validation.json" \
    -html-output "$out/validation.html" \
    > "$out/validator.log" 2>&1 || code=$?
  tail -n 40 "$out/validator.log"
  if [[ ! -f "$out/validation.json" ]]; then
    echo "::error::the validator wrote no output for $docdir (exit $code); see $out/validator.log" >&2
    return 1
  fi
  cp ${docs[@]+"${docs[@]}"} "$out/"
  judge "$out/validation.json" "$docdir" "$out"
}

# run DOCUMENTS OUT: the patient summaries at the top of DOCUMENTS and under
# myhealth-eu/summary against IGS, then each category of EEHRXF_CHECKS
# against its own packages, every summary appended to OUT/summary.md.
run() {
  local documents="$1" out="$2" jar home status=0 from iglist dir
  prepare || return 1
  check_set "$out" "$documents" "$IGS" "$documents"/*.json "$documents"/myhealth-eu/summary/*.json || status=1
  while IFS=$'\t' read -r from iglist; do
    [[ -n "$from" ]] || continue
    dir="$out/eehrxf/${from##*/}"
    check_set "$dir" "$documents/$from" "$iglist" "$documents/$from"/*.json || status=1
    [[ -f "$dir/summary.md" ]] && cat "$dir/summary.md" >> "$out/summary.md"
  done <<< "$EEHRXF_CHECKS"
  return "$status"
}

# verdicts OUTPUT GUIDE DIR: one "guide<TAB>document<TAB>verdict" record per
# document of DIR, `invalid` when the validator output OUTPUT carries an
# error, a fatal issue or an unchecked profile for it, `valid` otherwise. A
# single OperationOutcome that names no file is the one document's outcome.
verdicts() {
  local output="$1" guide="$2" dir="$3"
  local bases="$dir.bases"
  (cd "$dir" && ls -1 -- *.json) > "$bases"
  issues "$output" | awk -F '\t' -v guide="$guide" -v bases="$bases" '
    BEGIN { while ((getline line < bases) > 0) doc[++n] = line }
    {
      unknown = ($3 ~ /^(VALIDATION_VAL_PROFILE_UNKNOWN|Validation_VAL_Profile_Unknown|Validation_VAL_Unknown_Profile|VALIDATION_VAL_GLOBAL_PROFILE_UNKNOWN)/) \
        || ($5 ~ /has not been checked because it could not be found/)
      file = ($1 == "" && n == 1) ? doc[1] : $1
      if ($2 == "error" || $2 == "fatal" || unknown) bad[file] = 1
    }
    END { for (i = 1; i <= n; i++) printf "%s\t%s\t%s\n", guide, doc[i], (doc[i] in bad ? "invalid" : "valid") }'
  rm -f "$bases"
}

# myhealth_eu DOCUMENTS OUT: validates each document category against its
# MyHealth@EU guide and the Patient of every document against MyHealth@EU
# Core, writes the verdicts to OUT/myhealth-eu-validation.tsv and fails when
# they differ from the first three columns of MYHEALTH_EU_RECORD, so a change
# of any verdict is recorded on purpose. A guide whose dependency closure
# names a package no registry publishes cannot be loaded offline, and each of
# its documents is then invalid; any other run that writes no output fails
# (no specification governs this: our own design, #1952, #2041).
myhealth_eu() {
  local documents="$1" out="$2" jar home
  prepare || return 1
  local guide tarball profile from dir docs doc status=0 code unresolved
  local found="$out/myhealth-eu-validation.tsv"
  : > "$found.unsorted"
  while IFS=$'\t' read -r guide tarball profile from; do
    [[ -n "$guide" ]] || continue
    dir="$out/myhealth-eu/$guide"
    rm -rf "$dir"
    mkdir -p "$dir"
    if [[ "$from" == patients ]]; then
      for doc in "$documents"/*.json "$documents"/myhealth-eu/*/*.json; do
        [[ -f "$doc" ]] || continue
        jq '[.entry[]?.resource | select(.resourceType == "Patient")][0] // empty' "$doc" > "$dir/${doc##*/}"
        [[ -s "$dir/${doc##*/}" ]] || rm -f "$dir/${doc##*/}"
      done
    else
      for doc in "$documents/$from"/*.json; do
        [[ -f "$doc" ]] && cp "$doc" "$dir/"
      done
    fi
    docs=()
    for doc in "$dir"/*.json; do
      [[ -f "$doc" ]] && docs+=("$doc")
    done
    if [[ "${#docs[@]}" -eq 0 ]]; then
      echo "::error::no document to hold to MyHealth@EU $guide: did the tests run with FERROFED_EMIT_DIR set?" >&2
      status=1
      continue
    fi
    code=0
    java -Xmx6g -Duser.home="$home" -jar "$jar" \
      ${docs[@]+"${docs[@]}"} \
      -version 4.0.1 \
      -tx n/a \
      -no-http-access \
      -allow-example-urls true \
      -ig "$tarball" \
      -profile "$profile" \
      -output "$dir.json" \
      > "$dir.log" 2>&1 || code=$?
    if [[ ! -f "$dir.json" ]] && unresolved="$(grep -o -m 1 'Unable to resolve package id [^ ]*' "$dir.log")"; then
      echo "::warning::MyHealth@EU $guide cannot be loaded offline ($unresolved): each of its documents is invalid" >&2
      (cd "$dir" && ls -1 -- *.json) | awk -v guide="$guide" '{ printf "%s\t%s\tinvalid\n", guide, $0 }' >> "$found.unsorted"
      continue
    fi
    if [[ ! -f "$dir.json" ]]; then
      tail -n 40 "$dir.log" >&2
      echo "::error::the validator wrote no output for MyHealth@EU $guide (exit $code)" >&2
      status=1
      continue
    fi
    verdicts "$dir.json" "$guide" "$dir" >> "$found.unsorted"
  done <<< "$MYHEALTH_EU_CHECKS"
  {
    printf 'guide\tdocument\tverdict\n'
    LC_ALL=C sort "$found.unsorted"
  } > "$found"
  rm -f "$found.unsorted"
  if ! diff -u <(grep -v '^#' "$MYHEALTH_EU_RECORD" | cut -f 1-3) "$found" > "$out/myhealth-eu-validation.diff"; then
    cat "$out/myhealth-eu-validation.diff" >&2
    echo "::error::the MyHealth@EU verdicts differ from $MYHEALTH_EU_RECORD; record the run's $found below its comment header on purpose" >&2
    status=1
  fi
  {
    echo "## MyHealth@EU CI builds"
    echo
    echo "| Guide | Valid | Checked |"
    echo "|---|---|---|"
    awk -F '\t' 'NR > 1 { n[$1]++; if ($3 == "valid") v[$1]++ } END { for (g in n) printf "| %s | %d | %d |\n", g, v[g], n[g] }' "$found" | sort
  } >> "$out/summary.md"
  return "$status"
}

# cache_key: the key of the CI cache of the downloads directory, a digest of
# everything fetched into it: the jar's version and sha256 and every registry
# package with its version and sha256. A re-pin changes the key, and fetch
# holds each restored file to its sha256 all the same.
cache_key() {
  local list="${RUNNER_TEMP:-${TMPDIR:-/tmp}}/fhir-validator-cache-key"
  printf '%s\t%s\n%s\n' "$FHIR_VALIDATOR_VERSION" "$FHIR_VALIDATOR_SHA256" "$REGISTRY_PACKAGES" > "$list"
  echo "fhir-validator-$(sha256 "$list")"
  rm -f "$list"
}

# self_test: holds judge to its rules over synthetic validator outputs, and
# download to its retries over a URL that never answers.
self_test() {
  local scratch
  scratch="$(mktemp -d)"
  # shellcheck disable=SC2064 # the path is fixed now, on purpose
  trap "rm -rf '$scratch'" EXIT
  mkdir -p "$scratch/docs"
  echo '{}' > "$scratch/docs/a.json"
  echo '{}' > "$scratch/docs/b.json"
  local file='http://hl7.org/fhir/StructureDefinition/operationoutcome-file'
  local mid='http://hl7.org/fhir/StructureDefinition/operationoutcome-message-id'
  outcome() {
    local name="$1" severity="$2" id="$3"
    printf '{"resourceType":"OperationOutcome","extension":[{"url":"%s","valueString":"/x/%s"}],"issue":[{"extension":[{"url":"%s","valueString":"%s"}],"severity":"%s","code":"processing","details":{"text":"t"},"expression":["Bundle"]}]}' \
      "$file" "$name" "$mid" "$id" "$severity"
  }
  bundle() {
    printf '{"resourceType":"Bundle","type":"collection","entry":[{"resource":%s},{"resource":%s}]}' "$1" "$2"
  }
  local cases=0 wrong=0
  check() {
    local label="$1" want="$2" json="$3" got=0
    printf '%s' "$json" > "$scratch/out.json"
    judge "$scratch/out.json" "$scratch/docs" "$scratch/result" > /dev/null 2>&1 || got=1
    cases=$((cases + 1))
    if [[ "$got" != "$want" ]]; then
      echo "::error::self-test: $label: judged $got, expected $want" >&2
      wrong=1
    fi
  }
  check "information alone passes" 0 \
    "$(bundle "$(outcome a.json information All_OK)" "$(outcome b.json information All_OK)")"
  check "a warning passes" 0 \
    "$(bundle "$(outcome a.json warning UNKNOWN_CODESYSTEM)" "$(outcome b.json information All_OK)")"
  check "an error fails" 1 \
    "$(bundle "$(outcome a.json error Validation_VAL_Profile_Minimum)" "$(outcome b.json information All_OK)")"
  check "a fatal issue fails" 1 \
    "$(bundle "$(outcome a.json fatal Error_parsing_JSON)" "$(outcome b.json information All_OK)")"
  check "an unknown profile fails at any severity" 1 \
    "$(bundle "$(outcome a.json warning VALIDATION_VAL_PROFILE_UNKNOWN_NOT_POLICY)" "$(outcome b.json information All_OK)")"
  check "a document with no outcome fails" 1 \
    "$(bundle "$(outcome a.json information All_OK)" "$(outcome c.json information All_OK)")"
  check "no validator output fails" 1 '{"resourceType":"Parameters"}'
  rm -f "$scratch/docs/"*.json
  check "no document fails" 1 '{"resourceType":"OperationOutcome","issue":[]}'
  local said
  cases=$((cases + 1))
  if said="$(FETCH_DELAY=0 download "file://$scratch/absent.tgz" "$scratch/absent.tgz" 2>&1)"; then
    echo "::error::self-test: a URL that never answers was downloaded" >&2
    wrong=1
  elif [[ "$(grep -c 'retrying' <<< "$said")" -ne $((FETCH_ATTEMPTS - 1)) ]] ||
    ! grep -q "in $FETCH_ATTEMPTS attempts" <<< "$said"; then
    echo "::error::self-test: a URL that never answers was not retried $FETCH_ATTEMPTS times: $said" >&2
    wrong=1
  fi
  if [[ "$wrong" -ne 0 ]]; then
    return 1
  fi
  echo "self-test: $cases cases judged as expected"
}

case "${1:-}" in
--self-test)
  self_test
  ;;
--cache-key)
  : "${FHIR_VALIDATOR_VERSION:?the validator version to run}"
  : "${FHIR_VALIDATOR_SHA256:?the sha256 of validator_cli.jar at that version}"
  cache_key
  ;;
--myhealth-eu)
  if [[ "$#" -ne 3 ]]; then
    echo "usage: $0 --myhealth-eu DOCUMENTS OUT" >&2
    exit 2
  fi
  myhealth_eu "$2" "$3"
  ;;
--judge)
  [[ "$#" -eq 4 ]] || {
    echo "usage: $0 --judge OUTPUT DOCUMENTS OUT" >&2
    exit 2
  }
  judge "$2" "$3" "$4"
  ;;
-* | '')
  echo "usage: $0 DOCUMENTS OUT | --judge OUTPUT DOCUMENTS OUT | --self-test | --cache-key" >&2
  exit 2
  ;;
*)
  [[ "$#" -eq 2 ]] || {
    echo "usage: $0 DOCUMENTS OUT" >&2
    exit 2
  }
  run "$1" "$2"
  ;;
esac
[[ "$fail" -eq 0 ]] || exit 1
