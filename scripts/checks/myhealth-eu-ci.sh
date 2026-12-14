#!/usr/bin/env bash
# SPDX-FileCopyrightText: Cadasto B.V.
# SPDX-License-Identifier: BUSL-1.1
# The MyHealth@EU CI-line badge guard (#1952). How it checks is our own
# design: no specification governs it.
#
# It holds:
#
#   the search     conformance/myhealth-eu-search.tsv has one row for every
#                  search parameter of the resources of SEARCHED in the
#                  pinned NCPeH API's CapabilityStatementMyHealthEu, keyed by
#                  resource and parameter, with its expectation,
#                  `answered` or `refused`, and a test function of the tree
#                  as evidence;
#   the verdicts   conformance/myhealth-eu-validation.tsv holds guide,
#                  document and verdict rows, each guide core, laboratory,
#                  discharge, vaccination, eps, epd or imaging, each
#                  verdict valid or invalid, and each invalid one's cause
#                  one or more issues (#N or Owner/Repo#N) separated by one
#                  space, - for a valid one; the
#                  validator lane holds the rows to its run;
#   the badges     every badge scripts/conformance/myhealth-eu.sh renders
#                  equals its file, and each CI-line badge carries the EU
#                  emblem on EU blue;
#   the words      no badge label says certified, compliant or conformant:
#                  the badges are self-tested and confer nothing.
#
# Usage:
#   scripts/checks/myhealth-eu-ci.sh
#   scripts/checks/myhealth-eu-ci.sh --self-test
# Needs awk, grep, jq and tar. Exit 1 naming each refusal; 2 on a usage
# error; 0 otherwise.
set -euo pipefail
export LC_ALL=C
# shellcheck source=scripts/checks/badge-logos/logo.sh
source "$(dirname "${BASH_SOURCE[0]}")/badge-logos/logo.sh"

readonly SEARCH=conformance/myhealth-eu-search.tsv
readonly VALIDATION=conformance/myhealth-eu-validation.tsv
readonly NCP_API=docs/specs/ehdsi/myhealth.eu.fhir.ncp-api-10.0.0-ci.tgz
readonly RENDER=scripts/conformance/myhealth-eu.sh
# The resources whose search parameters the record holds.
readonly SEARCHED='Bundle DocumentReference Immunization MedicationRequest'
readonly BANNED='certified|compliant|conformant'

failed=0
fail() {
  echo "::error::myhealth-eu-ci: $*" >&2
  failed=1
}

# rows FILE: the data rows of FILE, without comments and its header.
rows() {
  local file="$1"
  awk -F'\t' '/^#/ || /^$/ { next } !header { header = 1; next } { print }' "$file"
}

# capability_parameters: every search parameter of a resource of SEARCHED
# in the pinned NCPeH API's server CapabilityStatement, one
# "resource<TAB>parameter" per line, sorted.
capability_parameters() {
  tar -xzOf "$NCP_API" package/CapabilityStatement-CapabilityStatementMyHealthEu.json |
    jq -r --arg searched "$SEARCHED" \
      '.rest[].resource[] | select(.type as $t | $searched | split(" ") | index($t)) | .type + "\t" + .searchParam[].name' |
    sort
}

# check_search: the search record against the CapabilityStatement and the tree.
check_search() {
  local resource parameter expectation status evidence file name
  [[ -f "$SEARCH" ]] || {
    fail "$SEARCH is missing."
    return
  }
  diff -q <(capability_parameters) <(rows "$SEARCH" | cut -f1,2 | sort) > /dev/null ||
    fail "$SEARCH does not hold exactly the search parameters of $SEARCHED in $NCP_API."
  while IFS=$'\t' read -r resource parameter expectation status evidence; do
    parameter="$resource $parameter"
    case "$status" in
    answered | refused) ;;
    *) fail "$SEARCH: $parameter has status '$status', not answered or refused." ;;
    esac
    file="${evidence%%#*}"
    name="${evidence#*#}"
    if [[ ! -f "$file" ]]; then
      fail "$SEARCH: the evidence of $parameter, $file, is no file of the tree."
    elif ! grep -Eq "fn ${name}\\(" "$file"; then
      fail "$SEARCH: the evidence of $parameter names no test function $name in $file."
    fi
    [[ -n "$expectation" ]] || fail "$SEARCH: $parameter states no expectation."
  done < <(rows "$SEARCH")
}

# check_verdicts [RECORD]: the rows of the verdict record RECORD, by default
# the committed one.
check_verdicts() {
  local record="${1:-$VALIDATION}" guide document verdict cause
  [[ -f "$record" ]] || {
    fail "$record is missing."
    return
  }
  while IFS=$'\t' read -r guide document verdict cause; do
    case "$guide" in core | laboratory | discharge | vaccination | eps | epd | imaging) ;; *) fail "$record: '$guide' is no MyHealth@EU guide the lane checks." ;; esac
    case "$verdict" in
    valid) [[ "$cause" == - ]] || fail "$record: valid $document names the cause '$cause', not -." ;;
    invalid) [[ "$cause" =~ ^(([A-Za-z0-9_.-]+/[A-Za-z0-9_.-]+)?#[0-9]+)( ([A-Za-z0-9_.-]+/[A-Za-z0-9_.-]+)?#[0-9]+)*$ ]] || fail "$record: invalid $document names no issue as its cause ('$cause')." ;;
    *) fail "$record: $document has verdict '$verdict', not valid or invalid." ;;
    esac
    [[ "$document" == *.json ]] || fail "$record: '$document' is no emitted document."
  done < <(rows "$record")
}

# check_badges: every badge file against a fresh rendering, and its words.
check_badges() {
  local name file fresh
  fresh="$(mktemp)"
  for name in $(bash "$RENDER" --badge-names); do
    file="$(bash "$RENDER" --badge-file "$name")"
    if ! bash "$RENDER" --badge "$name" > "$fresh" 2> /dev/null; then
      fail "$RENDER could not render the $name badge."
    elif ! diff -q "$fresh" "$file" > /dev/null 2>&1; then
      fail "$file is stale (run $RENDER --write)."
    fi
  done
  rm -f -- "$fresh"
  check_emblem conformance/myhealth-eu/*.json
  check_words conformance/myhealth-eu-badge.json conformance/myhealth-eu/*.json conformance/badges/*.json
}

# check_emblem FILE...: every badge FILE carries the EU emblem on EU blue.
check_emblem() {
  local file
  badge_logo_check "$@" || fail "a MyHealth@EU badge carries no logo."
  for file in "$@"; do
    jq -e '.namedLogo == "europeanunion" and .labelColor == "#003399"' "$file" > /dev/null 2>&1 ||
      fail "$file carries no EU emblem on EU blue."
  done
}

# check_words FILE...: no badge label of FILE says a banned word.
check_words() {
  local file
  for file in "$@"; do
    [[ -f "$file" ]] || continue
    if grep -Eiq "$BANNED" < <(jq -r '.label // ""' "$file"); then
      fail "the label of $file says certified, compliant or conformant; a self-tested badge confers nothing."
    fi
  done
}

self_test() {
  local work status
  work="$(mktemp -d)"
  # shellcheck disable=SC2064 # the path is fixed now, on purpose
  trap "rm -rf -- '$work'" EXIT
  printf '{"label":"MyHealth@EU Core 1.0.1 (CI)","message":"1/1 valid"}\n' > "$work/plain.json"
  printf '{"label":"MyHealth@EU Laboratory certified","message":"1/1"}\n' > "$work/certified.json"
  printf '{"label":"MyHealth@EU HDR Conformant","message":"1/1"}\n' > "$work/conformant.json"
  status=0
  (check_words "$work/plain.json" && [[ "$failed" -eq 0 ]]) > /dev/null 2>&1 || status=1
  [[ "$status" -eq 0 ]] || {
    echo "myhealth-eu-ci: self-test failed: a plain label was refused" >&2
    exit 1
  }
  for file in certified conformant; do
    failed=0
    check_words "$work/$file.json" 2> /dev/null
    [[ "$failed" -eq 1 ]] || {
      echo "myhealth-eu-ci: self-test failed: a $file label passed" >&2
      exit 1
    }
  done
  printf '{"label":"MyHealth@EU Core 1.0.1 (CI)","message":"1/1","labelColor":"#003399","namedLogo":"europeanunion","logoColor":"#FFCC00"}\n' > "$work/emblem.json"
  failed=0
  check_emblem "$work/emblem.json" 2> /dev/null
  [[ "$failed" -eq 0 ]] || {
    echo "myhealth-eu-ci: self-test failed: a badge with the EU emblem was refused" >&2
    exit 1
  }
  check_emblem "$work/plain.json" 2> /dev/null
  [[ "$failed" -eq 1 ]] || {
    echo "myhealth-eu-ci: self-test failed: a badge without a logo passed" >&2
    exit 1
  }
  failed=0
  printf 'guide\tdocument\tverdict\tcause\neps\ta.json\tvalid\t-\nimaging\tb.json\tinvalid\tFerroHEALTH/FerroFED#212\n' > "$work/caused.tsv"
  check_verdicts "$work/caused.tsv" 2> /dev/null
  [[ "$failed" -eq 0 ]] || {
    echo "myhealth-eu-ci: self-test failed: verdicts with their causes were refused" >&2
    exit 1
  }
  printf 'guide\tdocument\tverdict\tcause\nimaging\tb.json\tinvalid\t#2134 FerroHEALTH/FerroFED#212\n' > "$work/two-causes.tsv"
  check_verdicts "$work/two-causes.tsv" 2> /dev/null
  [[ "$failed" -eq 0 ]] || {
    echo "myhealth-eu-ci: self-test failed: an invalid verdict naming two issues was refused" >&2
    exit 1
  }
  printf 'guide\tdocument\tverdict\tcause\neps\ta.json\tinvalid\t-\n' > "$work/uncaused.tsv"
  check_verdicts "$work/uncaused.tsv" 2> /dev/null
  [[ "$failed" -eq 1 ]] || {
    echo "myhealth-eu-ci: self-test failed: an invalid verdict naming no issue passed" >&2
    exit 1
  }
  failed=0
  for cause in '#2134,#2221' '#2134  #2221' '#2134 ' 'see #2134'; do
    printf 'guide\tdocument\tverdict\tcause\nimaging\tb.json\tinvalid\t%s\n' "$cause" > "$work/miscaused.tsv"
    check_verdicts "$work/miscaused.tsv" 2> /dev/null
    [[ "$failed" -eq 1 ]] || {
      echo "myhealth-eu-ci: self-test failed: the cause '$cause' passed" >&2
      exit 1
    }
    failed=0
  done
  echo "myhealth-eu-ci: self-test OK."
}

cd "$(dirname "$0")/../.."
case "${1:-}" in
--self-test) self_test ;;
'')
  check_search
  check_verdicts
  check_badges
  [[ "$failed" -eq 0 ]] && echo "myhealth-eu-ci: the search record, the verdicts and the badges hold."
  ;;
*)
  echo "usage: $0 [--self-test]" >&2
  exit 2
  ;;
esac
exit "$failed"
