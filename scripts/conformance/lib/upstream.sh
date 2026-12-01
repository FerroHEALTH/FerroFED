# shellcheck shell=bash
# SPDX-FileCopyrightText: Cadasto B.V.
# SPDX-License-Identifier: BUSL-1.1
# The open upstream reports a conformance row may be held by, read from
# conformance/upstream.tsv (#2052); sourced by the badge renderers.
#
#   upstream_issues          every listed issue, one per line
#   upstream_held REFS       succeeds when REFS, issue references separated
#                            by spaces, names at least one issue and every
#                            one is listed
#
# No specification governs this: our own design.

readonly UPSTREAM_FILE=conformance/upstream.tsv

upstream_issues() {
  [[ -f "$UPSTREAM_FILE" ]] || return 0
  awk -F'\t' '/^#[0-9]/ { print $1; next } /^#/ || /^$/ { next } $1 == "issue" { next } { print $1 }' "$UPSTREAM_FILE"
}

upstream_held() {
  local refs="$1" ref listed any=0
  listed="$(upstream_issues)"
  for ref in $refs; do
    [[ "$ref" =~ ^#[0-9]+$ ]] || return 1
    grep -qxF -- "$ref" <<< "$listed" || return 1
    any=1
  done
  [[ "$any" -eq 1 ]]
}
