#!/usr/bin/env bash
# SPDX-FileCopyrightText: Cadasto B.V.
# SPDX-License-Identifier: BUSL-1.1
# Version-drift guard: the pin matrix, docs/VERSIONS.md, is the single source
# of truth (no specification governs this: our own design).
#
# Every file that repeats a pin must agree with the matrix. A check whose
# subject file is absent SKIPS LOUDLY with a printed reason, and gains teeth
# the moment the file appears, except a file the release ships or builds its
# images from (the container images check, 9), whose absence FAILS.
#
#   1. specification pins  the Federation Tier with AQL, openEHR ITS-REST and
#                          openEHR AQL rows of the docs/architecture.md pin
#                          table against docs/VERSIONS.md, and each row against
#                          the crate constant it names (`FEDERATION_SPEC`,
#                          `ITS_REST`, `AQL`).
#   2. model crates        openehr-query and openehr-its across
#                          docs/architecture.md, docs/VERSIONS.md, and the root
#                          Cargo.toml [workspace.dependencies] requirement,
#                          and every family row against the crate constant
#                          it names (`OPENEHR_FAMILY`).
#   3. toolchain          rust-toolchain.toml channel, plus the root
#                          Cargo.toml edition, rust-version and resolver.
#   4. product version     CITATION.cff version against the docs/VERSIONS.md
#                          product-version row, and against the root Cargo.toml
#                          [workspace.package] version; the release the
#                          README.md status line names ("is at vX.Y.Z") is
#                          not older than the product version.
#   5. CI tool pins        the zizmor, actionlint, shellcheck, hadolint, cargo-deny,
#                          kubeconform, lychee, promtool and validator_cli
#                          versions .github/workflows/ci.yml installs, the
#                          Kubernetes release and the schema
#                          commit kubeconform validates against, and the
#                          cargo-auditable, cargo-cyclonedx and syft versions
#                          the release workflows install.
#   6. docs toolchain      the mdBook, mdbook-toc and mdbook-mermaid defaults of
#                          .github/actions/docs-toolchain/action.yml.
#   7. testkit images      the PinnedImage constants of the testkit container
#                          harness against the docs/VERSIONS.md image rows,
#                          and the reference commit and manifest digest the
#                          differential run builds against the reference
#                          implementation row and its provenance.
#   8. vendored corpora    every docs/specs/*/PROVENANCE.md names the commit,
#                          tag or pin-set digest its docs/VERSIONS.md corpus
#                          row pins, and the federation specification's
#                          provenance declares the version the specification
#                          row pins; every docs/VERSIONS.md row that names a
#                          docs/specs/*/PROVENANCE.md is one this check reads.
#   9. container images    the FROM of docker/Dockerfile against the base-image
#                          row, every digest-pinned compose.yaml image against
#                          a row naming the same reference, and the
#                          compose.yaml gateway tag default, the gateway and
#                          console images of the release asset
#                          deploy/compose/compose.yaml and
#                          the image tags of deploy/kubernetes/base/statefulset.yaml
#                          and deploy/kubernetes/components/console/deployment.yaml
#                          against the product version.
#  10. licence             LICENSE is the Business Source License 1.1 and no
#                          first-party file claims MIT or Apache-2.0 as its
#                          own.
#  11. landing release     website/landing/index.html types no
#                          "vX.Y.Z released" and carries the
#                          {{version:ferrofed}} marker the assembly renders
#                          from the root Cargo.toml.
#  12. book pins           every row of the pin table on the book pages
#                          website/book/src/evaluate/versions.md and
#                          website/book/src/evaluate/information-sheet.md
#                          restates the docs/VERSIONS.md rows its Item cell
#                          names, and the information sheet's "FerroFED
#                          X.Y.Z, released on YYYY-MM-DD" names the product
#                          version and its CHANGELOG.md release date.
#  13. metrics crates      the opentelemetry group moves as one, and each of
#                          its rows, the tracing-opentelemetry row and the
#                          tonic row
#                          matches the root
#                          Cargo.toml [workspace.dependencies] requirement.
#  14. console toolchain    the FerroUI row against the root Cargo.toml
#                          requirement, the
#                          thirtyfour row against the root Cargo.toml and the
#                          Chrome for Testing row against the chrome-version
#                          ci.yml installs.
#  15. support periods     every `## [x.y.z]` release of CHANGELOG.md, a
#                          pre-release aside, has one row in the SECURITY.md
#                          support table, with its release date and the end
#                          of its support period five years on (Regulation
#                          (EU) 2024/2847 Art 13(8)).
#  16. component crates    the rows of the interoperability component, its
#                          engine and the audit crates match the root
#                          Cargo.toml [workspace.dependencies] requirement,
#                          and the clinical safety risk file reviews the
#                          pinned `eehrxf`.
#
# The container images check (9) holds docker/console/Dockerfile to the same
# base-image row as docker/Dockerfile.
#
# FerroFED's own database image gets a check of its own in the change that adds
# its first pin row.
#
# Usage:
#   scripts/checks/versions.sh
#   scripts/checks/versions.sh --root <dir>
#       Checks the checkout at <dir>, such as a git worktree, with this script.
#   scripts/checks/versions.sh --self-test
#       Drives the specification-constant, landing-release, README-status,
#       book-pin, release-date, support-period, Kubernetes manifest,
#       component-crate and risk-file review checks against fixtures: an agreeing input passes and each drift,
#       a missing manifest among them, fails.
#   Any other argument prints this usage and exits 2.
#
# Exit 0 = every present check agrees (skips are fine). Exit 1 = a real drift
# or a missing shipped file.
#
# No specification governs this file; it is FerroFED's own design.

set -euo pipefail

script_dir="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
root="$(cd "$script_dir/../.." && pwd)"
if [[ "${1:-}" == "--root" && $# -eq 2 ]]; then
  root="$(cd "$2" && pwd)"
  shift 2
fi
cd "$root"

matrix=docs/VERSIONS.md

fail=0
note() { printf '  %s\n' "$*"; }
# line_count TEXT: the number of lines TEXT holds, as bare digits.
line_count() {
  local text="$1"
  printf '%s\n' "$text" | wc -l | tr -d '[:space:]'
}
bad() {
  printf '  DRIFT: %s\n' "$*" >&2
  fail=1
}

if [[ ! -f "$matrix" ]]; then
  echo "versions: $matrix is missing, and it is the source of truth" >&2
  exit 1
fi

# The first whitespace-separated token of the second cell of the markdown table
# row whose first cell is ITEM, with surrounding spaces and backticks removed.
pin_of() {
  local item="$1" file="$2"
  awk -F'|' -v item="$item" '
    NF >= 3 {
      k = $2; v = $3
      gsub(/`/, "", k); gsub(/`/, "", v)
      gsub(/^[[:space:]]+|[[:space:]]+$/, "", k)
      gsub(/^[[:space:]]+|[[:space:]]+$/, "", v)
      if (k == item) { split(v, w, /[[:space:]]/); print w[1]; exit }
    }
  ' "$file"
}

# The whole second cell of the row whose first cell is ITEM, backticks removed.
pin_cell_of() {
  local item="$1" file="$2"
  awk -F'|' -v item="$item" '
    NF >= 3 {
      k = $2; v = $3
      gsub(/`/, "", k); gsub(/`/, "", v)
      gsub(/^[[:space:]]+|[[:space:]]+$/, "", k)
      gsub(/^[[:space:]]+|[[:space:]]+$/, "", v)
      if (k == item) { print v; exit }
    }
  ' "$file"
}

# The value of KEY inside TOML table TABLE, unquoted.
toml_val() {
  local table="$1" key="$2" file="$3"
  awk -v table="$table" -v key="$key" '
    /^[[:space:]]*\[/ { h = $0; gsub(/[[:space:]]/, "", h); f = (h == table); next }
    f && $0 ~ "^[[:space:]]*" key "[[:space:]]*=" {
      if (match($0, /"[^"]*"/)) { print substr($0, RSTART + 1, RLENGTH - 2); exit }
      sub(/^[^=]*=[[:space:]]*/, "")
      gsub(/[[:space:]]/, "")
      print; exit
    }
  ' "$file"
}

# The version requirement of dependency NAME in the root Cargo.toml, in either
# the `name = "x.y.z"` or the `name = { version = "x.y.z" }` form.
manifest_req() {
  local name="$1" file="${2:-Cargo.toml}"
  awk -v name="$name" '
    $0 ~ "^[[:space:]]*" name "[[:space:]]*=" {
      if (match($0, /version[[:space:]]*=[[:space:]]*"[^"]+"/)) {
        s = substr($0, RSTART, RLENGTH)
      } else if (match($0, /=[[:space:]]*"[^"]+"/)) {
        s = substr($0, RSTART, RLENGTH)
      } else { next }
      match(s, /"[^"]+"/)
      print substr(s, RSTART + 1, RLENGTH - 2); exit
    }
  ' "$file"
}

# The `default:` of composite-action input KEY, unquoted. An input key sits at
# two spaces of indentation and its own keys at four, which is what the exact
# prefix comparisons below rely on.
action_default() {
  local key="$1" file="$2"
  awk -v key="  $key:" '
    $0 == key { inside = 1; next }
    inside && index($0, "    default:") == 1 {
      sub(/^[[:space:]]*default:[[:space:]]*/, "")
      gsub(/"/, "")
      gsub(/[[:space:]]/, "")
      print
      exit
    }
    inside && $0 ~ /^[^[:space:]]/ { exit }
  ' "$file"
}

# The whole third cell of the row whose first cell is ITEM: where the pin is
# repeated.
where_of() {
  local item="$1" file="$2"
  awk -F'|' -v item="$item" '
    NF >= 4 {
      k = $2; v = $4
      gsub(/`/, "", k)
      gsub(/^[[:space:]]+|[[:space:]]+$/, "", k)
      gsub(/^[[:space:]]+|[[:space:]]+$/, "", v)
      if (k == item) { print v; exit }
    }
  ' "$file"
}

# spec_constant ITEM MATRIX BASE: the specification row ITEM names "the `NAME`
# constant of `CRATE`" in its third cell, and that constant, a `pub const NAME:
# &str` under BASE/crates/CRATE/src or BASE/app/CRATE/src, carries the version
# the row pins.
spec_constant() {
  local item=$1 file=$2 base=$3 want cell name crate dir found
  want="$(pin_of "$item" "$file")"
  cell="$(where_of "$item" "$file")"
  local named="s/.*the \`([A-Z][A-Z0-9_]*)\` constant of \`([a-z0-9-]+)\`.*/"
  name="$(sed -nE "${named}\\1/p" <<< "$cell")"
  crate="$(sed -nE "${named}\\2/p" <<< "$cell")"
  if [[ -z "$want" ]]; then
    bad "$file has no '$item' pin row"
    return
  fi
  if [[ -z "$name" ]] || [[ -z "$crate" ]]; then
    bad "$item: the $file row names no constant (the \`NAME\` constant of \`crate\`)"
    return
  fi
  dir=""
  [[ -d "$base/crates/$crate/src" ]] && dir="$base/crates/$crate/src"
  [[ -d "$base/app/$crate/src" ]] && dir="$base/app/$crate/src"
  if [[ -z "$dir" ]]; then
    bad "$item: $file names the $name constant of $crate, and no crate $crate exists"
    return
  fi
  found="$(grep -rhE "^pub const $name: &str = \"[^\"]*\";" "$dir" |
    sed -E 's/.*= "([^"]*)";.*/\1/' | sort -u || true)"
  if [[ -z "$found" ]]; then
    bad "$item: $crate has no pub const $name: &str"
  elif [[ "$(line_count "$found")" != "1" ]]; then
    bad "$item: $crate defines $name more than once ($(printf '%s' "$found" | tr '\n' ' '))"
  elif [[ "$found" != "$want" ]]; then
    bad "$item: $crate's $name is $found, $file pins $want"
  else
    note "OK: $item $want ($crate's $name agrees)"
  fi
}

# The newest released version of a Keep a Changelog file: its first
# `## [x.y.z]` heading, so `## [Unreleased]` never counts.
newest_release() {
  local changelog="$1"
  sed -nE 's/^## \[([0-9]+\.[0-9]+\.[0-9]+)\].*/\1/p' "$changelog" | head -n1
}

# landing_release PAGE: PAGE types no release of its own ("vX.Y.Z
# released") and carries the {{version:ferrofed}} marker, which
# scripts/site/assemble.sh renders from the root Cargo.toml.
landing_release() {
  local page=$1 typed
  typed="$(grep -oE 'v[0-9]+\.[0-9]+\.[0-9]+ released' "$page" || true)"
  if [[ -n "$typed" ]]; then
    bad "$page types a release by hand (${typed//$'\n'/, }); write v{{version:ferrofed}}, which the assembly renders"
    return 0
  fi
  if ! grep -qF '{{version:ferrofed}}' "$page"; then
    bad "$page carries no {{version:ferrofed}} marker for its hero badge"
    return 0
  fi
  note "OK: $page renders its release from Cargo.toml"
  return 0
}

# version_older A B: the dotted version A is older than B.
version_older() {
  local older="$1" newer="$2"
  awk -v a="$older" -v b="$newer" 'BEGIN {
    n = split(a, x, "."); m = split(b, y, ".")
    for (i = 1; i <= (n > m ? n : m); i++) {
      if (x[i] + 0 < y[i] + 0) exit 0
      if (x[i] + 0 > y[i] + 0) exit 1
    }
    exit 1
  }'
}

# readme_status README PRODUCT: every "is at vX.Y.Z" status line of README
# names a release no older than PRODUCT, the product version, and README has
# at least one. A newer one is a release being built and passes.
readme_status() {
  local readme=$1 product=$2 found v count=0 stale=0
  found="$(grep -oE 'is at v[0-9]+\.[0-9]+\.[0-9]+' "$readme" | sed -E 's/^is at v//' || true)"
  if [[ -z "$found" ]]; then
    bad "$readme has no status line naming its release (\"is at vX.Y.Z\")"
    return 0
  fi
  while IFS= read -r v; do
    count=$((count + 1))
    if version_older "$v" "$product"; then
      bad "$readme says it is at v$v, older than the product version $product"
      stale=1
    fi
  done <<< "$found"
  [[ "$stale" -eq 0 ]] && note "OK: $readme names a release no older than $product, $count times"
  return 0
}

# release_date PAGE LOG PRODUCT: PAGE says "FerroFED PRODUCT, released on
# DATE" exactly once, across line breaks, with DATE the one the
# `## [PRODUCT] - DATE` heading of LOG gives.
release_date() {
  local page=$1 log=$2 product=$3 want found
  want="$(awk -v v="$product" '
    index($0, "## [" v "] - ") == 1 { print substr($0, length("## [" v "] - ") + 1); exit }
  ' "$log")"
  if [[ -z "$want" ]]; then
    bad "$log has no ## [$product] release heading for $page to date"
    return 0
  fi
  found="$(tr '\n' ' ' < "$page" | tr -s ' ' |
    grep -oE 'FerroFED [0-9]+\.[0-9]+\.[0-9]+[^ ,]*, released on [0-9]{4}-[0-9]{2}-[0-9]{2}' || true)"
  if [[ -z "$found" ]]; then
    bad "$page names no \"FerroFED $product, released on $want\""
    return 0
  fi
  if [[ "$(wc -l <<< "$found" | tr -d ' ')" -ne 1 ]]; then
    bad "$page names its release more than once: $(tr '\n' ';' <<< "$found")"
    return 0
  fi
  if [[ "$found" != "FerroFED $product, released on $want" ]]; then
    bad "$page says \"$found\"; $log and the product version say FerroFED $product, released on $want"
    return 0
  fi
  note "OK: $page names FerroFED $product, released on $want"
  return 0
}

# support_end DATE: the last day of the support period of a release made on
# DATE (YYYY-MM-DD), the same month and day five years later, 29 February
# becoming 1 March, as scripts/release/changelog.sh computes it (Regulation
# (EU) 2024/2847 Art 13(8); the day is our own design).
support_end() {
  local date="$1" year
  year=$((10#${date:0:4} + 5))
  if [[ "${date:5:5}" == 02-29 ]]; then
    printf '%04d-03-01' "$year"
    return
  fi
  printf '%04d-%s' "$year" "${date:5:5}"
}

# support_rows LOG SECURITY: every `## [x.y.z]` release of LOG, a pre-release
# aside, is dated and has exactly one `| vx.y.z | DATE | END |` row in the
# support table of SECURITY, with DATE its release date and END the last day
# of its support period.
support_rows() {
  local log=$1 security=$2 heading version date rows released end count=0 stale=0
  while IFS= read -r heading; do
    version="$(sed -E 's/^## \[([^]]+)\].*/\1/' <<< "$heading")"
    date="$(sed -nE 's/^## \[[^]]+\] - ([0-9]{4}-[0-9]{2}-[0-9]{2})$/\1/p' <<< "$heading")"
    count=$((count + 1))
    if [[ -z "$date" ]]; then
      bad "$log release $version has no YYYY-MM-DD date in its heading, so $security cannot hold its support period"
      stale=1
      continue
    fi
    rows="$(awk -F'|' -v want="v$version" '
      function trim(s) { gsub(/^[ \t]+|[ \t]+$/, "", s); return s }
      trim($2) == want { print trim($3) " " trim($4) }
    ' "$security")"
    if [[ -z "$rows" ]]; then
      bad "$security has no support row for v$version, released on $date; it should read | v$version | $date | $(support_end "$date") |"
      stale=1
      continue
    fi
    if [[ "$(line_count "$rows")" -ne 1 ]]; then
      bad "$security lists the support period of v$version more than once"
      stale=1
      continue
    fi
    released="${rows%% *}"
    end="${rows#* }"
    if [[ "$released" != "$date" ]]; then
      bad "$security says v$version was released on $released; $log says $date"
      stale=1
    fi
    if [[ "$end" != "$(support_end "$date")" ]]; then
      bad "$security says fixes for v$version are published until $end; five years from $date is $(support_end "$date")"
      stale=1
    fi
  done < <(grep -E '^## \[[0-9]+\.[0-9]+\.[0-9]+\]' "$log" || true)
  [[ "$stale" -eq 0 ]] && note "OK: $security holds the support period of each of the $count releases of $log"
  return 0
}

# claim_holds CELL LABEL VALUE: the pin cell CELL of a matrix row carries
# `LABEL VALUE` as two adjacent words. A VALUE of seven or more hex digits also
# matches as the prefix of the 40-hex commit that follows LABEL, so the book
# may abbreviate a commit.
claim_holds() {
  local cell="$1" label="$2" value="$3"
  awk -v label="$label" -v value="$value" '
    {
      for (i = 1; i < NF; i++) {
        if ($i != label) continue
        w = $(i + 1); gsub(/[,.;:]+$/, "", w)
        if (w == value) { found = 1; exit }
        if (length(value) >= 7 && value ~ /^[0-9a-f]+$/ && w ~ /^[0-9a-f]+$/ && length(w) == 40 \
            && substr(w, 1, length(value)) == value) { found = 1; exit }
      }
    }
    END { exit !found }
  ' <<< "$cell"
}

# book_pins PAGE MATRIX: every row of the `| Item | Pin | Why |` table on PAGE
# restates MATRIX. The Item cell names one or more matrix rows, comma-separated;
# the Pin cell is comma-separated claims. A claim with no digit and no backtick
# is prose and is skipped. A one-word claim is the pin of every named row, its
# first word. A two-word claim `LABEL VALUE` is the pin of the matrix row named
# LABEL with its first letter capitalised (`edition 2024`), or stands as those
# two words in the pin cell of every named row (`commit 7162d0c`). Any other
# claim is refused, so a version the guard cannot read never passes unread.
book_pins() {
  local page=$1 file=$2 rows row item_cell pin_cell items item i claims raw claim label value cap
  local -a names words
  rows="$(awk -F'|' '
    /^\|[[:space:]]*Item[[:space:]]*\|[[:space:]]*Pin[[:space:]]*\|/ { table = 1; next }
    table && /^\|[-|: ]+\|[[:space:]]*$/ { next }
    table && /^\|/ { print $2 "|" $3; next }
    table { exit }
  ' "$page")"
  if [[ -z "$rows" ]]; then
    bad "$page has no | Item | Pin | table to hold to $file"
    return 0
  fi
  local count=0 stale=0
  while IFS= read -r row; do
    count=$((count + 1))
    item_cell="${row%%|*}"
    pin_cell="${row#*|}"
    items="$(tr -d '`' <<< "$item_cell")"
    IFS=',' read -r -a names <<< "$items"
    for i in "${!names[@]}"; do
      item="$(sed -E 's/^[[:space:]]+|[[:space:]]+$//g' <<< "${names[$i]}")"
      names[i]="$item"
      if [[ -z "$(pin_cell_of "$item" "$file")" ]]; then
        bad "$page names '$item', which $file has no row for"
        stale=1
      fi
    done
    claims=0
    while IFS= read -r raw; do
      case "$raw" in
      *[0-9]* | *'`'*) ;;
      *) continue ;;
      esac
      claim="$(tr -d '`' <<< "$raw" | sed -E 's/^[[:space:]]+|[[:space:]]+$//g')"
      claims=$((claims + 1))
      read -r -a words <<< "$claim"
      case "${#words[@]}" in
      1)
        for item in ${names[@]+"${names[@]}"}; do
          value="$(pin_of "$item" "$file")"
          if [[ -n "$value" ]] && [[ "$value" != "${words[0]}" ]]; then
            bad "$page pins $item at ${words[0]}, $file pins $value"
            stale=1
          fi
        done
        ;;
      2)
        label="${words[0]}"
        value="${words[1]}"
        cap="$(printf '%s' "${label:0:1}" | tr '[:lower:]' '[:upper:]')${label:1}"
        if [[ -n "$(pin_cell_of "$cap" "$file")" ]]; then
          if [[ "$(pin_of "$cap" "$file")" != "$value" ]]; then
            bad "$page says $label $value, $file pins $cap at $(pin_of "$cap" "$file")"
            stale=1
          fi
        else
          for item in ${names[@]+"${names[@]}"}; do
            if ! claim_holds "$(pin_cell_of "$item" "$file")" "$label" "$value"; then
              bad "$page says $item is $label $value, which its $file row does not pin"
              stale=1
            fi
          done
        fi
        ;;
      *)
        bad "$page pins '${names[*]-}' as '$claim', a claim the guard cannot read: write a pin or a LABEL VALUE pair"
        stale=1
        ;;
      esac
    done < <(tr ',' '\n' <<< "$pin_cell")
    if [[ "$claims" -eq 0 ]]; then
      bad "$page has a row for '${names[*]-}' that pins nothing"
      stale=1
    fi
  done <<< "$rows"
  [[ "$stale" -eq 0 ]] && note "OK: all $count rows of $page agree with $file"
  return 0
}

# read_corpora FILE: sets corpora to the "directory|item" records of the
# corpus list FILE, which may come from the checkout being judged, so it is
# only ever read: a line that is not a record, its directory a docs/specs/<name>
# tree and its item a non-empty cell with no `|`, fails. `#` lines and blank
# lines are skipped.
read_corpora() {
  local file="$1" line n=0 record='^docs/specs/[a-z0-9][a-z0-9-]*[|][^|]+$'
  corpora=""
  if [[ ! -f "$file" ]]; then
    bad "$file is missing; it lists the corpora this check reads"
    return 0
  fi
  while IFS= read -r line || [[ -n "$line" ]]; do
    n=$((n + 1))
    [[ -z "$line" || "$line" == \#* ]] && continue
    if [[ "$line" =~ $record ]]; then
      corpora="${corpora:+$corpora$'\n'}$line"
    else
      bad "$file line $n is not a 'docs/specs/<name>|<item>' record"
    fi
  done < "$file"
  return 0
}

# shipped FILE: whether FILE, one the release ships or builds its image from,
# is present; a missing one fails, because a rename that forgets this guard
# would otherwise turn its check off.
shipped() {
  local file="$1"
  if [[ ! -f "$file" ]]; then
    bad "$file is missing; the release ships it, so this check cannot skip it"
    return 1
  fi
  return 0
}

# statefulset_tag FILE WANT [IMAGE]: the one IMAGE tag (ferrofed unless
# named, or ferrofed-console) of the Kubernetes manifest FILE is the product
# version WANT.
statefulset_tag() {
  local file="$1" want="$2" image="${3:-ferrofed}" tags
  shipped "$file" || return 0
  tags="$(sed -nE "s|^[[:space:]]*image:[[:space:]]*ghcr\\.io/ferrohealth/${image}:([^@[:space:]]+)[[:space:]]*\$|\\1|p" "$file" | sort -u)"
  if [[ -z "$tags" ]]; then
    bad "$file has no ghcr.io/ferrohealth/$image image tag"
  elif [[ "$(line_count "$tags")" -gt 1 ]]; then
    bad "$file names more than one $image tag: $(printf '%s' "$tags" | tr '\n' ' ')"
  elif [[ "$tags" != "$want" ]]; then
    bad "example manifest: $file runs $tags, $matrix pins the product version $want"
  else
    note "OK: the $file $image tag is the product version $tags"
  fi
  return 0
}

# crate_rows MATRIX MANIFEST CRATE...: each CRATE's row of MATRIX names the
# requirement of the root manifest MANIFEST, an exact one with its `=`.
crate_rows() {
  local matrix_file="$1" manifest="$2" crate want req
  shift 2
  shipped "$manifest" || return 0
  for crate in "$@"; do
    want="$(pin_of "$crate" "$matrix_file")"
    req="$(manifest_req "$crate" "$manifest")"
    if [[ -z "$want" ]]; then
      bad "$matrix_file has no $crate row"
    elif [[ -z "$req" ]]; then
      bad "$crate: $manifest has no requirement, $matrix_file pins $want"
    elif [[ "$req" != "$want" ]]; then
      bad "$crate: $manifest requires $req, $matrix_file pins $want"
    else
      note "OK: $crate $want ($manifest agrees)"
    fi
  done
  return 0
}

# reviewed MATRIX RISK_FILE CRATE: RISK_FILE names CRATE at the version its
# MATRIX row pins, as the review row of that move does.
reviewed() {
  local matrix_file="$1" risk="$2" crate="$3" want
  want="$(pin_of "$crate" "$matrix_file")"
  if [[ -z "$want" ]]; then
    bad "$matrix_file has no $crate row"
  elif [[ ! -f "$risk" ]]; then
    bad "$risk is missing, and the $crate row names it"
  elif ! grep -qF "\`$crate\` $want" "$risk"; then
    bad "$crate: $matrix_file pins $want, and $risk reviews no move to it"
  else
    note "OK: $crate $want (reviewed in $risk)"
  fi
  return 0
}

# The self-test drives the checks above against fixtures in a temporary
# directory: an agreeing input passes, and each kind of drift fails with its
# reason.
self_test() {
  local work out
  work="$(mktemp -d)"
  out="$work/out"
  # expect NAME WANT COMMAND...: COMMAND sets fail to WANT, and on a drift
  # prints a DRIFT line.
  expect() {
    local name=$1 want=$2
    shift 2
    fail=0
    "$@" > "$out" 2>&1
    if [[ "$fail" -ne "$want" ]]; then
      echo "versions: self-test failed: $name left fail=$fail, wanted $want." >&2
      cat "$out" >&2
      exit 1
    fi
    if [[ "$want" -eq 1 ]] && ! grep -q 'DRIFT:' "$out"; then
      echo "versions: self-test failed: $name failed without a DRIFT line." >&2
      exit 1
    fi
  }

  printf '%s\n' '## [Unreleased]' '' '## [0.0.4] - 2026-10-09' '' '## [0.0.3] - 2026-10-02' > "$work/CHANGELOG.md"
  printf '%s\n' '<a class="status">v{{version:ferrofed}} released</a>' > "$work/agree.html"
  printf '%s\n' '<a class="status">v0.0.3 released</a>' > "$work/typed.html"
  printf '%s\n' '<p>In v0.0.4</p>' > "$work/silent.html"
  expect "a landing page that renders its release" 0 landing_release "$work/agree.html"
  expect "a landing page that types its release" 1 landing_release "$work/typed.html"
  expect "a landing page with no badge marker" 1 landing_release "$work/silent.html"

  local status_heading='## Status'
  printf '%s\n' "$status_heading" '' 'FerroFED is at v0.0.9 on its 0.0.x line.' > "$work/readme-current.md"
  printf '%s\n' "$status_heading" '' 'FerroFED is at v0.0.10 on its 0.0.x line.' > "$work/readme-ahead.md"
  printf '%s\n' "$status_heading" '' 'FerroFED is at v0.0.7 on its 0.0.x line.' > "$work/readme-stale.md"
  printf '%s\n' "$status_heading" '' 'FerroFED is at v0.0.9.' 'It was at v0.0.8 before.' 'Now it is at v0.0.8 again.' > "$work/readme-mixed.md"
  printf '%s\n' "$status_heading" '' 'Built on main for v0.0.9.' > "$work/readme-silent.md"
  expect "a README at the product version" 0 readme_status "$work/readme-current.md" 0.0.9
  expect "a README at a release being built, compared by number" 0 readme_status "$work/readme-ahead.md" 0.0.9
  expect "a README two releases behind" 1 readme_status "$work/readme-stale.md" 0.0.9
  expect "a README with one stale status line among current ones" 1 readme_status "$work/readme-mixed.md" 0.0.9
  expect "a README with no status line" 1 readme_status "$work/readme-silent.md" 0.0.9
  expect "a README behind a newer minor line" 1 readme_status "$work/readme-ahead.md" 0.1.0

  mkdir -p "$work/tree/crates/spec-crate/src/inner" "$work/tree/app/app-crate/src"
  printf '%s\n' 'pub const SPEC: &str = "0.9.0";' > "$work/tree/crates/spec-crate/src/lib.rs"
  printf '%s\n' 'pub const WIRE: &str = "1.1.0";' 'pub const WIRE_PREFIX: &str = "/v1/";' > "$work/tree/app/app-crate/src/lib.rs"
  printf '%s\n' 'pub const TWICE: &str = "1.0.0";' > "$work/tree/crates/spec-crate/src/inner/mod.rs"
  printf '%s\n' 'pub const TWICE: &str = "2.0.0";' >> "$work/tree/crates/spec-crate/src/lib.rs"
  cat > "$work/matrix.md" <<'MATRIX'
| Item | Pin | Where it is repeated |
|---|---|---|
| Spec | 0.9.0 | `docs/architecture.md`, the `SPEC` constant of `spec-crate` |
| Wire | 1.1.0 | the `WIRE` constant of `app-crate` |
| Moved | 1.0.0 | the `SPEC` constant of `spec-crate` |
| Unnamed | 1.0.0 | `docs/architecture.md` |
| Missing | 1.0.0 | the `ABSENT` constant of `spec-crate` |
| Elsewhere | 1.0.0 | the `SPEC` constant of `no-such-crate` |
| Twice | 1.0.0 | the `TWICE` constant of `spec-crate` |
MATRIX
  expect "a spec row that agrees with its library constant" 0 spec_constant Spec "$work/matrix.md" "$work/tree"
  expect "a spec row that agrees with its app constant" 0 spec_constant Wire "$work/matrix.md" "$work/tree"
  expect "a spec row that disagrees with its constant" 1 spec_constant Moved "$work/matrix.md" "$work/tree"
  expect "a spec row that names no constant" 1 spec_constant Unnamed "$work/matrix.md" "$work/tree"
  expect "a spec row whose constant is absent" 1 spec_constant Missing "$work/matrix.md" "$work/tree"
  expect "a spec row whose crate is absent" 1 spec_constant Elsewhere "$work/matrix.md" "$work/tree"
  expect "a spec row whose constant is defined twice" 1 spec_constant Twice "$work/matrix.md" "$work/tree"
  expect "a matrix with no such row" 1 spec_constant Absent "$work/matrix.md" "$work/tree"

  cat > "$work/pins.md" <<'MATRIX'
| Item | Pin | Repeated in |
|---|---|---|
| Spec | 0.9.0 | `docs/architecture.md` |
| Spec source | `org/spec` commit `7162d0c760d23105d62a743bf0ad1073c45fdb85` | `scripts/vendor/spec.sh` |
| Package | `ihe.iti.pixm` version `3.1.0` from `packages.fhir.org` | `scripts/vendor/pixm.sh` |
| `crate-a` | 0.0.76 | the root `Cargo.toml` |
| `crate-b` | 0.0.76 | the root `Cargo.toml` |
| Rust toolchain | 1.98.1 | `rust-toolchain.toml` |
| Edition | 2024 | the root `Cargo.toml` |
MATRIX
  # Each fixture page holds the agreeing rows, then the one row its name says
  # is wrong; `agree` adds none.
  cat > "$work/book-rows" <<'ROWS'
| Spec | 0.9.0, release candidate | the governing text; 1.0 replaces it |
| Spec source | commit `7162d0c` | the vendored source |
| Package | `ihe.iti.pixm`, version 3.1.0 | the binding |
| `crate-a`, `crate-b` | 0.0.76 | one family |
| Rust toolchain | 1.98.1, edition 2024 | the toolchain |
ROWS
  local name extra
  while IFS='~' read -r name extra; do
    {
      printf '%s\n' '# Pinned versions' '' '| Item | Pin | Why |' '|---|---|---|'
      cat "$work/book-rows"
      [[ -z "$extra" ]] || printf '%s\n' "$extra"
      printf '%s\n' '' 'Prose after the table names 9.9.9 and is not a row.'
    } > "$work/$name.md"
  done <<'PAGES'
agree~
stale-pin~| Spec | 0.8.0 | the old text |
stale-member~| `crate-a`, `crate-b`, Spec | 0.0.76 | one family |
stale-label~| Rust toolchain | 1.98.1, edition 2021 | the toolchain |
stale-commit~| Spec source | commit `0123abc` | the vendored source |
short-commit~| Spec source | commit `7162d0` | the vendored source |
stale-version~| Package | `ihe.iti.pixm`, version 3.0.0 | the binding |
stale-package~| Package | `ihe.iti.pdqm`, version 3.1.0 | the binding |
unknown-item~| Rust | 1.98.1 | the toolchain |
unreadable~| Spec | 0.9.0 as of 2026-10-01 | the governing text |
pins-nothing~| Spec | release candidate | the governing text |
PAGES
  printf '%s\n' '# Pinned versions' '' 'No table here; 0.9.0 in prose.' > "$work/no-table.md"
  expect "a book table that restates the matrix" 0 book_pins "$work/agree.md" "$work/pins.md"
  expect "a book pin that moved" 1 book_pins "$work/stale-pin.md" "$work/pins.md"
  expect "a book row whose shared pin one member lacks" 1 book_pins "$work/stale-member.md" "$work/pins.md"
  expect "a labelled book pin that names another row" 1 book_pins "$work/stale-label.md" "$work/pins.md"
  expect "a book commit that is not the pinned one" 1 book_pins "$work/stale-commit.md" "$work/pins.md"
  expect "a book commit shorter than seven digits" 1 book_pins "$work/short-commit.md" "$work/pins.md"
  expect "a book package version that moved" 1 book_pins "$work/stale-version.md" "$work/pins.md"
  expect "a book package that is not the pinned one" 1 book_pins "$work/stale-package.md" "$work/pins.md"
  expect "a book row the matrix has no row for" 1 book_pins "$work/unknown-item.md" "$work/pins.md"
  expect "a book claim the guard cannot read" 1 book_pins "$work/unreadable.md" "$work/pins.md"
  expect "a book row that pins nothing" 1 book_pins "$work/pins-nothing.md" "$work/pins.md"
  expect "a book page with no pin table" 1 book_pins "$work/no-table.md" "$work/pins.md"

  printf '%s\n' '## [Unreleased]' '' '## [0.0.9] - 2026-10-05' '' '## [0.0.8] - 2026-10-04' > "$work/dated.md"
  printf '%s\n' 'This sheet describes FerroFED 0.0.9,' 'released on 2026-10-05.' > "$work/sheet.md"
  printf '%s\n' 'This sheet describes FerroFED 0.0.8, released on 2026-10-04.' > "$work/sheet-old.md"
  printf '%s\n' 'This sheet describes FerroFED 0.0.9, released on 2026-10-04.' > "$work/sheet-date.md"
  printf '%s\n' 'This sheet describes FerroFED.' > "$work/sheet-silent.md"
  printf '%s\n' 'FerroFED 0.0.9, released on 2026-10-05.' 'FerroFED 0.0.9, released on 2026-10-05.' > "$work/sheet-twice.md"
  expect "a sheet naming the product version and its date across a line break" 0 release_date "$work/sheet.md" "$work/dated.md" 0.0.9
  expect "a sheet naming the release before" 1 release_date "$work/sheet-old.md" "$work/dated.md" 0.0.9
  expect "a sheet with the wrong date" 1 release_date "$work/sheet-date.md" "$work/dated.md" 0.0.9
  expect "a sheet that names no release" 1 release_date "$work/sheet-silent.md" "$work/dated.md" 0.0.9
  expect "a sheet that names its release twice" 1 release_date "$work/sheet-twice.md" "$work/dated.md" 0.0.9
  expect "a product version the changelog has no heading for" 1 release_date "$work/sheet.md" "$work/dated.md" 0.0.10

  printf '%s\n' '# A comment' '' 'docs/specs/spec|Spec source' 'docs/specs/new-corpus|A corpus a branch adds' > "$work/corpora.txt"
  expect "a corpus list of records, comments and blank lines" 0 read_corpora "$work/corpora.txt"
  if [[ "$(line_count "$corpora")" -ne 2 || "$corpora" != *'docs/specs/new-corpus|A corpus a branch adds'* ]]; then
    echo "versions: self-test failed: the corpus list read as '$corpora'." >&2
    exit 1
  fi
  local bad_record
  while IFS= read -r bad_record; do
    printf '%s\n' 'docs/specs/spec|Spec source' "$bad_record" > "$work/corpora.txt"
    expect "a corpus list line '$bad_record'" 1 read_corpora "$work/corpora.txt"
  done <<'RECORDS'
docs/other/spec|Outside docs/specs
docs/specs/../spec|A path out of docs/specs
docs/specs/a/b|A nested directory
docs/specs/spec|
docs/specs/spec|Spec|A third cell
docs/specs/spec
RECORDS
  expect "a missing corpus list" 1 read_corpora "$work/no-such-list.txt"
  [[ "$(support_end 2026-10-05)" == 2031-10-05 ]] || {
    echo "versions: self-test failed: the end date of 2026-10-05 is $(support_end 2026-10-05)." >&2
    exit 1
  }
  [[ "$(support_end 2028-02-29)" == 2033-03-01 ]] || {
    echo "versions: self-test failed: the end date of 2028-02-29 is $(support_end 2028-02-29)." >&2
    exit 1
  }
  printf '%s\n' '## [Unreleased]' '' '## [0.0.10] - 2028-02-29' '' '## [0.0.9] - 2026-10-05' '' \
    '## [0.0.1] - 2026-10-01' '' '## [0.0.1-rc.1] - 2026-10-01' > "$work/supported.md"
  printf '%s\n' '## [0.0.9]' > "$work/undated.md"
  local table='| Release | Released | Fixes published until |\n| ------- | -------- | --------------- |\n'
  local marker='<!-- support periods: rows above this line -->'
  local name rows
  while IFS='~' read -r name rows; do
    printf "%b%b%s\n" "$table" "$rows" "$marker" > "$work/$name.md"
  done <<'TABLES'
security~| v0.0.1 | 2026-10-01 | 2031-10-01 |\n| v0.0.9 | 2026-10-05 | 2031-10-05 |\n| v0.0.10 | 2028-02-29 | 2033-03-01 |\n
security-missing~| v0.0.1 | 2026-10-01 | 2031-10-01 |\n| v0.0.10 | 2028-02-29 | 2033-03-01 |\n
security-short~| v0.0.1 | 2026-10-01 | 2031-10-01 |\n| v0.0.9 | 2026-10-05 | 2030-10-05 |\n| v0.0.10 | 2028-02-29 | 2033-03-01 |\n
security-leap~| v0.0.1 | 2026-10-01 | 2031-10-01 |\n| v0.0.9 | 2026-10-05 | 2031-10-05 |\n| v0.0.10 | 2028-02-29 | 2033-02-28 |\n
security-date~| v0.0.1 | 2026-10-01 | 2031-10-01 |\n| v0.0.9 | 2026-10-04 | 2031-10-05 |\n| v0.0.10 | 2028-02-29 | 2033-03-01 |\n
security-twice~| v0.0.1 | 2026-10-01 | 2031-10-01 |\n| v0.0.9 | 2026-10-05 | 2031-10-05 |\n| v0.0.9 | 2026-10-05 | 2031-10-05 |\n| v0.0.10 | 2028-02-29 | 2033-03-01 |\n
TABLES
  expect "a support row for every release, the leap day ending on 1 March" 0 support_rows "$work/supported.md" "$work/security.md"
  expect "a release with no support row" 1 support_rows "$work/supported.md" "$work/security-missing.md"
  expect "a support row that ends before five years" 1 support_rows "$work/supported.md" "$work/security-short.md"
  expect "a leap-day release that ends on 28 February" 1 support_rows "$work/supported.md" "$work/security-leap.md"
  expect "a support row with another release date" 1 support_rows "$work/supported.md" "$work/security-date.md"
  expect "a release listed twice" 1 support_rows "$work/supported.md" "$work/security-twice.md"
  expect "a release heading with no date" 1 support_rows "$work/undated.md" "$work/security.md"

  printf '%s\n' 'spec:' '  containers:' '    - name: ferrofed' '      image: ghcr.io/ferrohealth/ferrofed:0.0.9' > "$work/statefulset.yaml"
  printf '%s\n' 'spec:' '  containers:' '    - name: ferrofed' '      image: ghcr.io/ferrohealth/ferrofed:0.0.8' > "$work/stale-statefulset.yaml"
  printf '%s\n' 'spec:' '  containers:' '    - name: ferrofed' '      image: ghcr.io/ferrohealth/other:0.0.9' > "$work/untagged-statefulset.yaml"
  expect "a manifest at the product version" 0 statefulset_tag "$work/statefulset.yaml" 0.0.9
  expect "a manifest a release behind" 1 statefulset_tag "$work/stale-statefulset.yaml" 0.0.9
  expect "a manifest with no gateway image" 1 statefulset_tag "$work/untagged-statefulset.yaml" 0.0.9
  expect "a manifest that is missing" 1 statefulset_tag "$work/no-such-statefulset.yaml" 0.0.9

  printf '%s\n' '| Item | Pin | Repeated in |' '|---|---|---|' '| eehrxf | 0.7.0 | the root Cargo.toml |' '| ihe-atna | =0.13.0 | the root Cargo.toml |' > "$work/crates.md"
  printf '%s\n' '[workspace.dependencies]' 'eehrxf = { version = "0.7.0", default-features = false }' 'ihe-atna = "=0.13.0"' > "$work/Cargo.toml"
  printf '%s\n' '[workspace.dependencies]' 'eehrxf = { version = "0.8.0", default-features = false }' 'ihe-atna = "=0.13.0"' > "$work/moved.toml"
  printf '%s\n' '[workspace.dependencies]' 'eehrxf = "0.7.0"' 'ihe-atna = "0.13.0"' > "$work/unpinned.toml"
  expect "component rows that match the manifest" 0 crate_rows "$work/crates.md" "$work/Cargo.toml" eehrxf ihe-atna
  expect "a component the manifest moved" 1 crate_rows "$work/crates.md" "$work/moved.toml" eehrxf ihe-atna
  expect "an exact row over a caret requirement" 1 crate_rows "$work/crates.md" "$work/unpinned.toml" ihe-atna
  expect "a component with no row" 1 crate_rows "$work/crates.md" "$work/Cargo.toml" ehds-logging
  local tick='`'
  printf '| 2026-01-01 | before 0.0.1 | the component moves to %seehrxf%s 0.7.0 | no rating changes |\n' "$tick" "$tick" > "$work/risk.md"
  printf '| 2026-01-01 | before 0.0.1 | the component moves to %seehrxf%s 0.6.0 | no rating changes |\n' "$tick" "$tick" > "$work/stale-risk.md"
  expect "a component move the risk file reviews" 0 reviewed "$work/crates.md" "$work/risk.md" eehrxf
  expect "a component move the risk file does not review" 1 reviewed "$work/crates.md" "$work/stale-risk.md" eehrxf
  expect "a risk file that is missing" 1 reviewed "$work/crates.md" "$work/no-such-risk.md" eehrxf

  rm -r "$work"
  echo "versions: self-test OK."
}

case "$#:${1:-}" in
0:) ;;
1:--self-test)
  self_test
  exit 0
  ;;
*)
  sed -n '/^# Usage:/,/^$/p' "$0" | sed 's/^# \{0,1\}//' >&2
  exit 2
  ;;
esac

echo "== specification pins (docs/architecture.md <-> $matrix)"
specs=("Federation Tier with AQL" "openEHR ITS-REST" "openEHR AQL")
if [[ -f docs/architecture.md ]]; then
  agreed=0
  for item in "${specs[@]}"; do
    arch="$(pin_of "$item" docs/architecture.md)"
    want="$(pin_of "$item" "$matrix")"
    if [[ -z "$arch" ]]; then
      bad "docs/architecture.md has no '$item' pin row"
    elif [[ -z "$want" ]]; then
      bad "$matrix has no '$item' pin row"
    elif [[ "$arch" != "$want" ]]; then
      bad "$item: docs/architecture.md says $arch, $matrix pins $want"
    else
      agreed=$((agreed + 1))
    fi
  done
  [[ "$agreed" -eq "${#specs[@]}" ]] && note "OK: all ${#specs[@]} specification pins agree"
else
  for item in "${specs[@]}"; do
    [[ -n "$(pin_of "$item" "$matrix")" ]] || bad "$matrix has no '$item' pin row"
  done
  note "no docs/architecture.md, skipped the comparison"
fi

echo "== specification constants ($matrix <-> the crate constant each row names)"
for item in "${specs[@]}"; do
  spec_constant "$item" "$matrix" .
done

echo "== model crate pins (docs/architecture.md <-> $matrix <-> Cargo.toml)"
# The openehr-* family is released in lockstep, so its rows are one group: a
# member that moves alone is drift even when its own file pair agrees.
family_pin=""
for crate in openehr-query openehr-its openehr-base openehr-rm; do
  want="$(pin_of "$crate" "$matrix")"
  if [[ -z "$want" ]]; then
    bad "$matrix has no $crate row"
    continue
  fi
  if [[ -z "$family_pin" ]]; then
    family_pin="$want"
  elif [[ "$want" != "$family_pin" ]]; then
    bad "$crate: $matrix pins $want, the rest of the openehr-* family $family_pin; the family moves together"
  fi
  # The startup banner prints the family version from a crate constant,
  # which each family row names.
  spec_constant "$crate" "$matrix" .
  case "$crate" in
  openehr-query | openehr-its) ;;
  *)
    if [[ -f Cargo.toml ]]; then
      req="$(manifest_req "$crate")"
      if [[ -z "$req" ]]; then
        note "root Cargo.toml has no $crate requirement yet, skipped"
      elif [[ "$req" != "$want" ]]; then
        bad "$crate: root Cargo.toml requires $req, $matrix pins $want"
      else
        note "OK: $crate $want (root Cargo.toml agrees)"
      fi
    fi
    continue
    ;;
  esac
  if [[ -f docs/architecture.md ]]; then
    arch="$(pin_of "$crate" docs/architecture.md)"
    if [[ -z "$arch" ]]; then
      bad "docs/architecture.md has no $crate row"
      continue
    elif [[ "$arch" != "$want" ]]; then
      bad "$crate: docs/architecture.md says $arch, $matrix pins $want"
      continue
    fi
  fi
  if [[ -f Cargo.toml ]]; then
    req="$(manifest_req "$crate")"
    if [[ -z "$req" ]]; then
      note "root Cargo.toml has no $crate requirement yet, skipped"
    elif [[ "$req" != "$want" ]]; then
      bad "$crate: root Cargo.toml requires $req, $matrix pins $want"
    else
      note "OK: $crate $want (root Cargo.toml agrees)"
    fi
  else
    note "no root Cargo.toml yet, skipped the $crate requirement ($matrix pins $want)"
  fi
done
# The fuzz crate sits outside the workspace with its own lockfile, so it names
# the family by version and drifts unseen unless it is held to the same pin.
if [[ -f fuzz/Cargo.toml ]] && [[ -n "$family_pin" ]]; then
  for crate in openehr-query openehr-its openehr-base openehr-rm; do
    req="$(manifest_req "$crate" fuzz/Cargo.toml)"
    if [[ -z "$req" ]]; then
      continue
    elif [[ "$req" != "$family_pin" ]]; then
      bad "$crate: fuzz/Cargo.toml requires $req, the openehr-* family is pinned at $family_pin"
    else
      note "OK: $crate $req (fuzz/Cargo.toml agrees)"
    fi
  done
fi

echo "== toolchain (rust-toolchain.toml and Cargo.toml <-> $matrix)"
if [[ -f rust-toolchain.toml ]]; then
  chan="$(toml_val "[toolchain]" channel rust-toolchain.toml)"
  want="$(pin_of "Rust toolchain" "$matrix")"
  if [[ -z "$chan" ]]; then
    bad "rust-toolchain.toml has no [toolchain] channel"
  elif [[ -z "$want" ]]; then
    bad "$matrix has no 'Rust toolchain' row"
  elif [[ "$chan" != "$want" ]]; then
    bad "toolchain: rust-toolchain.toml channel is $chan, $matrix pins $want"
  else
    note "OK: the toolchain is $chan"
  fi
else
  note "no rust-toolchain.toml yet, skipped"
fi

if [[ -f Cargo.toml ]]; then
  check_row() {
    local label="$1" found="$2" row="$3" want
    want="$(pin_of "$row" "$matrix")"
    if [[ -z "$found" ]]; then
      note "root Cargo.toml has no $label yet, skipped"
    elif [[ -z "$want" ]]; then
      bad "$matrix has no '$row' row"
    elif [[ "$found" != "$want" ]]; then
      bad "$label: root Cargo.toml says $found, $matrix pins $want"
    else
      note "OK: $label is $found"
    fi
  }
  check_row edition "$(toml_val "[workspace.package]" edition Cargo.toml)" "Edition"
  check_row rust-version "$(toml_val "[workspace.package]" rust-version Cargo.toml)" "MSRV"
  check_row resolver "$(toml_val "[workspace]" resolver Cargo.toml)" "Cargo resolver"
else
  note "no root Cargo.toml yet, skipped the edition, MSRV and resolver rows"
fi

echo "== product version (CITATION.cff <-> $matrix <-> Cargo.toml)"
want_product="$(pin_of "Product version" "$matrix")"
[[ -n "$want_product" ]] || bad "$matrix has no 'Product version' row"
if [[ -f CITATION.cff ]]; then
  cff="$(sed -nE 's/^version:[[:space:]]*//p' CITATION.cff | head -n1 | tr -d '"'\''[:space:]')"
  if [[ -z "$cff" ]]; then
    bad "CITATION.cff has no version"
  elif [[ "$cff" != "$want_product" ]]; then
    bad "product version: CITATION.cff says $cff, $matrix pins $want_product"
  else
    note "OK: CITATION.cff and $matrix both name $cff"
  fi
else
  note "no CITATION.cff yet, skipped"
fi
if [[ -f Cargo.toml ]]; then
  cargo_ver="$(toml_val "[workspace.package]" version Cargo.toml)"
  if [[ -z "$cargo_ver" ]]; then
    bad "root Cargo.toml has no [workspace.package] version"
  elif [[ "$cargo_ver" != "$want_product" ]]; then
    bad "product version: root Cargo.toml says $cargo_ver, $matrix pins $want_product"
  else
    note "OK: root Cargo.toml names $cargo_ver"
  fi
else
  note "no root Cargo.toml yet, skipped its version"
fi

echo "== README status (README.md <-> $matrix product version)"
if [[ -f README.md ]] && [[ -n "$want_product" ]]; then
  readme_status README.md "$want_product"
else
  note "no README.md or no product version yet, skipped"
fi

echo "== landing-page release (website/landing/index.html, rendered from Cargo.toml)"
if [[ -f website/landing/index.html ]]; then
  landing_release website/landing/index.html
else
  note "no website/landing/index.html yet, skipped"
fi

echo "== support periods (CHANGELOG.md <-> SECURITY.md)"
if [[ -f CHANGELOG.md ]] && [[ -f SECURITY.md ]]; then
  support_rows CHANGELOG.md SECURITY.md
else
  note "no CHANGELOG.md or SECURITY.md yet, skipped"
fi

book_page=website/book/src/evaluate/versions.md
echo "== book pins ($book_page <-> $matrix)"
if [[ -f "$book_page" ]]; then
  book_pins "$book_page" "$matrix"
else
  note "no $book_page yet, skipped"
fi

sheet=website/book/src/evaluate/information-sheet.md
echo "== information sheet ($sheet <-> $matrix, CHANGELOG.md)"
if [[ -f "$sheet" ]]; then
  book_pins "$sheet" "$matrix"
  if [[ -f CHANGELOG.md ]] && [[ -n "$want_product" ]]; then
    release_date "$sheet" CHANGELOG.md "$want_product"
  else
    note "no CHANGELOG.md or no product version yet, release date skipped"
  fi
else
  note "no $sheet yet, skipped"
fi

echo "== CI tool pins (.github/workflows/ci.yml <-> $matrix)"
ci=.github/workflows/ci.yml
if [[ -f "$ci" ]]; then
  # The version each analyzer is pinned to in the workflow: an installer
  # `tool: name@version` line, or the tag of a digest-pinned image.
  ci_tool_pin() {
    local tool="$1"
    case "$tool" in
    zizmor | shellcheck | cargo-deny)
      sed -nE "s|^[[:space:]]*tool:[[:space:]]*$tool@([^[:space:]]+).*|\1|p" "$ci" | sort -u
      ;;
    actionlint)
      sed -nE 's|.*rhysd/actionlint:([^@[:space:]]+)@sha256:.*|\1|p' "$ci" | sort -u
      ;;
    hadolint)
      sed -nE 's|.*hadolint/hadolint:v([^@[:space:]]+)@sha256:.*|\1|p' "$ci" | sort -u
      ;;
    kubeconform)
      sed -nE 's|.*yannh/kubeconform:v([^@[:space:]]+)@sha256:.*|\1|p' "$ci" | sort -u
      ;;
    lychee)
      sed -nE 's|^[[:space:]]*LYCHEE_VERSION:[[:space:]]*([0-9][^[:space:]]*).*|\1|p' "$ci" | sort -u
      ;;
    promtool)
      sed -nE 's|^[[:space:]]*PROMETHEUS_VERSION:[[:space:]]*([0-9][^[:space:]]*).*|\1|p' "$ci" | sort -u
      ;;
    validator_cli)
      sed -nE 's|^[[:space:]]*FHIR_VALIDATOR_VERSION:[[:space:]]*([0-9][^[:space:]]*).*|\1|p' "$ci" | sort -u
      ;;
    'kubeconform schema version')
      sed -nE 's|.*-kubernetes-version[[:space:]]+([0-9][^[:space:]]*).*|\1|p' "$ci" | sort -u
      ;;
    kubernetes-json-schema)
      sed -nE 's|.*yannh/kubernetes-json-schema/([0-9a-f]{40})/.*|\1|p' "$ci" | sort -u
      ;;
    CRDs-catalog)
      sed -nE 's|.*datreeio/CRDs-catalog/([0-9a-f]{40})/.*|\1|p' "$ci" | sort -u
      ;;
    kustomize)
      sed -nE 's|^[[:space:]]*KUSTOMIZE_MIN_VERSION:[[:space:]]*([0-9][^[:space:]]*).*|\1|p' "$ci" | sort -u
      ;;
    *) ;;
    esac
  }
  ci_tools=(zizmor actionlint shellcheck hadolint cargo-deny kubeconform 'kubeconform schema version' kubernetes-json-schema CRDs-catalog kustomize lychee promtool validator_cli)
  for tool in "${ci_tools[@]}"; do
    want="$(pin_of "$tool" "$matrix")"
    found="$(ci_tool_pin "$tool")"
    if [[ -z "$want" ]]; then
      bad "$matrix has no '$tool' row"
    elif [[ -z "$found" ]]; then
      # hadolint has nothing to lint until a Dockerfile exists, so its absence
      # from the workflow is a skip; the other three always run.
      if [[ "$tool" = "hadolint" ]] && ! grep -q hadolint "$ci"; then
        note "$ci runs no hadolint yet, skipped"
      else
        bad "$ci pins no $tool version"
      fi
    elif [[ "$(line_count "$found")" != "1" ]]; then
      bad "$tool: $ci pins more than one version ($(printf '%s' "$found" | tr '\n' ' '))"
    elif [[ "$found" != "$want" ]]; then
      bad "$tool: $ci pins $found, $matrix pins $want"
    else
      note "OK: $tool $found"
    fi
  done
else
  note "no $ci yet, skipped"
fi

release_workflows=(.github/workflows/release-build.yml .github/workflows/release-image.yml .github/workflows/release-console.yml .github/workflows/fuzz.yml)
# Every version of TOOL the release and fuzz workflows install, deduplicated, so a tool
# named in both files has to carry the same pin in both.
release_tool_pins() {
  local tool="$1" wf
  for wf in "${release_workflows[@]}"; do
    [[ -f "$wf" ]] || continue
    # An installer `tool: name@version` line, or a checksummed `cargo install`.
    sed -nE -e "s|^[[:space:]]*tool:[[:space:]]*$tool@([^[:space:]]+).*|\\1|p" \
      -e "s|.*cargo install --locked $tool --version ([^[:space:]]+).*|\\1|p" "$wf"
  done | sort -u
}
if [[ -f "${release_workflows[0]}" ]] || [[ -f "${release_workflows[1]}" ]]; then
  for tool in cargo-auditable cargo-cyclonedx syft cargo-fuzz; do
    want="$(pin_of "$tool" "$matrix")"
    found="$(release_tool_pins "$tool")"
    if [[ -z "$want" ]]; then
      bad "$matrix has no '$tool' row"
    elif [[ -z "$found" ]]; then
      bad "the release workflows pin no $tool version"
    elif [[ "$(line_count "$found")" != "1" ]]; then
      bad "$tool: the release workflows disagree ($(printf '%s' "$found" | tr '\n' ' '))"
    elif [[ "$found" != "$want" ]]; then
      bad "$tool: the release workflows pin $found, $matrix pins $want"
    else
      note "OK: $tool $found"
    fi
  done
else
  note "no release-build.yml or release-image.yml yet, skipped the release tool pins"
fi

# The performance gate's tool against its row (#1687).
perf_wf=.github/workflows/perf.yml
if [[ -f "$perf_wf" ]]; then
  want="$(pin_of "ferrohealth-perf" "$matrix")"
  found="$(sed -nE 's|^[[:space:]]*FERROHEALTH_PERF_VERSION:[[:space:]]*([0-9][^[:space:]]*).*|\1|p' "$perf_wf" | sort -u)"
  if [[ -z "$want" ]]; then
    bad "$matrix has no ferrohealth-perf row"
  elif [[ "$found" != "$want" ]]; then
    bad "ferrohealth-perf: $perf_wf pins ${found:-nothing}, $matrix pins $want"
  else
    note "OK: ferrohealth-perf $want"
  fi
fi

echo "== scanner pins (the image scans and the VEX gate <-> $matrix)"
# env_pins KEY FILE...: every value KEY is set to in the files, deduplicated.
env_pins() {
  local key="$1" wf
  shift
  for wf in "$@"; do
    [[ -f "$wf" ]] || continue
    sed -nE "s|^[[:space:]]*$key:[[:space:]]*\"?v?([^\"[:space:]]+)\"?.*|\1|p" "$wf"
  done | sort -u
}
for pair in "trivy|TRIVY_VERSION|.github/workflows/release.yml .github/workflows/scan-and-tag.yml .github/workflows/image-scan.yml" \
  "yq|YQ_MIN_VERSION|.github/workflows/ci.yml"; do
  tool="${pair%%|*}"
  rest="${pair#*|}"
  key="${rest%%|*}"
  # shellcheck disable=SC2086 # the file list is space-separated on purpose
  found="$(env_pins "$key" ${rest#*|})"
  want="$(pin_of "$tool" "$matrix")"
  want="${want#v}"
  if [[ -z "$want" ]]; then
    bad "$matrix has no '$tool' row"
  elif [[ -z "$found" ]]; then
    bad "no workflow sets $key"
  elif [[ "$(line_count "$found")" != "1" ]]; then
    bad "$tool: the workflows disagree ($(printf '%s' "$found" | tr '\n' ' '))"
  elif [[ "$found" != "$want" ]]; then
    bad "$tool: the workflows pin $found, $matrix pins $want"
  else
    note "OK: $tool $found"
  fi
done
trivy_want="$(pin_of trivy "$matrix")"
trivy_want="${trivy_want#v}"
if [[ -n "$trivy_want" ]]; then
  if bash scripts/release/install-trivy.sh --sha256 "$trivy_want" >/dev/null 2>&1; then
    note "OK: trivy $trivy_want is pinned by sha256 in scripts/release/install-trivy.sh"
  else
    bad "trivy: scripts/release/install-trivy.sh pins no sha256 for $trivy_want"
  fi
fi

echo "== docs toolchain (.github/actions/docs-toolchain <-> $matrix)"
action=.github/actions/docs-toolchain/action.yml
if [[ -f "$action" ]]; then
  agreed=0
  for tool in mdbook mdbook-toc mdbook-mermaid; do
    if [[ "$tool" = "mdbook" ]]; then row=mdBook; else row="$tool"; fi
    found="$(action_default "$tool-version" "$action")"
    want="$(pin_of "$row" "$matrix")"
    if [[ -z "$found" ]]; then
      bad "$action has no $tool-version default"
    elif [[ -z "$want" ]]; then
      bad "$matrix has no '$row' row"
    elif [[ "$found" != "$want" ]]; then
      bad "$tool: $action installs $found, $matrix pins $want"
    else
      agreed=$((agreed + 1))
    fi
  done
  [[ "$agreed" -eq 3 ]] && note "OK: the three docs-toolchain pins agree"
else
  note "no $action yet, skipped"
fi

echo "== testkit images (tools/ferrofed-testkit <-> $matrix)"
harness=tools/ferrofed-testkit/src/containers/images.rs
if [[ -f "$harness" ]]; then
  # The repository, tag and digest of the PinnedImage literal named CONST,
  # composed into the one reference the matrix row carries.
  image_pin_of() {
    local name="$1" file="$2"
    awk -v name="$name" '
      $0 ~ "^pub const " name ": PinnedImage = PinnedImage \\{" { inside = 1; next }
      inside {
        if ($0 ~ /^\};/) { exit }
        if (match($0, /repository: "[^"]+"/)) { repo = substr($0, RSTART + 13, RLENGTH - 14) }
        if (match($0, /tag: "[^"]+"/)) { tag = substr($0, RSTART + 6, RLENGTH - 7) }
        if (match($0, /digest: "[^"]+"/)) { digest = substr($0, RSTART + 9, RLENGTH - 10) }
      }
      END { if (repo != "" && tag != "" && digest != "") print repo ":" tag "@" digest }
    ' "$file"
  }

  agreed=0
  expected=0
  for image in \
    "FerroEHR node image|FERROEHR" \
    "FerroEHR node database image|FERROEHR_POSTGRES" \
    "EHRbase node image|EHRBASE" \
    "EHRbase node database image|EHRBASE_POSTGRES" \
    "FerroFED store database image|POSTGRES" \
    "FerroFED store PostgreSQL 18 image|POSTGRES_18" \
    "FerroPIX database image|FERROPIX_POSTGRES" \
    "SanteMPI PIX Manager image|SANTEMPI" \
    "SanteMPI database image|SANTEMPI_POSTGRES" \
    "Reference implementation build image|MAVEN" \
    "Reference implementation runtime image|TEMURIN_JRE" \
    "Keycloak identity provider image|KEYCLOAK"; do
    item="${image%%|*}"
    constant="${image##*|}"
    expected=$((expected + 1))
    want="$(pin_of "$item" "$matrix")"
    found="$(image_pin_of "$constant" "$harness")"
    if [[ -z "$want" ]]; then
      bad "$matrix has no '$item' row"
    elif [[ -z "$found" ]]; then
      bad "$harness has no $constant PinnedImage with a repository, tag and digest"
    elif [[ "$found" != "$want" ]]; then
      bad "$item: $harness pins $found, $matrix pins $want"
    else
      agreed=$((agreed + 1))
    fi
  done
  [[ "$agreed" -eq "$expected" ]] && note "OK: all $expected container image pins agree"

  # The reference implementation the differential run builds: its commit
  # against the matrix row, and its manifest digest against the provenance.
  reference=tools/ferrofed-testkit/src/reference.rs
  provenance=docs/specs/federation-ref/PROVENANCE.md
  # The value of the string constant NAME in FILE.
  string_const_of() {
    local name="$1" file="$2"
    sed -n "s/^pub const $name: &str = \"\\([^\"]*\\)\";.*/\\1/p" "$file"
  }
  if [[ -f "$reference" ]]; then
    want="$(pin_cell_of "Federation Tier reference implementation" "$matrix" | awk '{ print $NF }')"
    found="$(string_const_of REFERENCE_COMMIT "$reference")"
    if [[ -z "$found" || "$found" != "$want" ]]; then
      bad "$reference builds commit '$found', $matrix pins '$want'"
    else
      note "OK: the differential run builds the pinned reference commit"
    fi
    want="$(awk -F'|' '$2 ~ /`pom.xml`/ { gsub(/[` ]/, "", $3); print $3 }' "$provenance")"
    found="$(string_const_of POM_SHA256 "$reference")"
    if [[ -z "$found" || "$found" != "$want" ]]; then
      bad "$reference holds the manifest to '$found', $provenance records '$want'"
    else
      note "OK: the differential run holds the manifest to the recorded digest"
    fi
  fi
else
  note "no $harness yet, skipped"
fi

echo "== FHIR model crate (docs/architecture.md <-> $matrix <-> Cargo.toml)"
want="$(pin_of fhir-types "$matrix")"
if [[ -z "$want" ]]; then
  bad "$matrix has no fhir-types row"
else
  if [[ -f docs/architecture.md ]]; then
    arch="$(pin_of fhir-types docs/architecture.md)"
    if [[ -z "$arch" ]]; then
      bad "docs/architecture.md has no fhir-types row"
    elif [[ "$arch" != "$want" ]]; then
      bad "fhir-types: docs/architecture.md says $arch, $matrix pins $want"
    fi
  fi
  if [[ -f Cargo.toml ]]; then
    req="$(manifest_req fhir-types)"
    if [[ -z "$req" ]]; then
      note "root Cargo.toml has no fhir-types requirement yet, skipped"
    elif [[ "$req" != "$want" ]]; then
      bad "fhir-types: root Cargo.toml requires $req, $matrix pins $want"
    else
      note "OK: fhir-types $want (docs/architecture.md and the root Cargo.toml agree)"
    fi
  fi
fi

echo "== metrics crates ($matrix <-> Cargo.toml)"
# The opentelemetry crates are released in lockstep, so their rows are one
# group, as the openehr-* family's are; tracing-opentelemetry and tonic are on
# release lines of their own, each held to its own row.
otel_pin=""
for crate in opentelemetry opentelemetry_sdk opentelemetry-proto tracing-opentelemetry tonic; do
  want="$(pin_of "$crate" "$matrix")"
  if [[ -z "$want" ]]; then
    bad "$matrix has no $crate row"
    continue
  fi
  if [[ "$crate" != "tracing-opentelemetry" ]] && [[ "$crate" != "tonic" ]]; then
    if [[ -z "$otel_pin" ]]; then
      otel_pin="$want"
    elif [[ "$want" != "$otel_pin" ]]; then
      bad "$crate: $matrix pins $want, the rest of the opentelemetry group $otel_pin; the group moves together"
    fi
  fi
  if [[ -f Cargo.toml ]]; then
    req="$(manifest_req "$crate")"
    if [[ -z "$req" ]]; then
      bad "$crate: root Cargo.toml has no requirement, $matrix pins $want"
    elif [[ "$req" != "$want" ]]; then
      bad "$crate: root Cargo.toml requires $req, $matrix pins $want"
    else
      note "OK: $crate $want (root Cargo.toml agrees)"
    fi
  fi
done

echo "== component crates ($matrix <-> Cargo.toml)"
# The interoperability component, its engine and the audit crates are each
# required by one root Cargo.toml line their rows restate (#1874).
crate_rows "$matrix" Cargo.toml eehrxf fhirconnect openehr-mapping-core \
  ferrobridge-term ferrobridge-validator ihe-atna ehds-logging
# Each move of the interoperability component is reviewed in the risk file.
reviewed "$matrix" website/book/src/evaluate/clinical-safety.md eehrxf

echo "== console toolchain ($matrix <-> Cargo.toml, ci.yml)"
# FerroUI is pinned exactly, so the root Cargo.toml is held to its row; About
# reads the version from the crate itself (#1471).
want="$(pin_of "ferrohealth-ui (FerroUI)" "$matrix")"
if [[ -z "$want" ]]; then
  bad "$matrix has no ferrohealth-ui (FerroUI) row"
else
  if [[ -f Cargo.toml ]]; then
    req="$(manifest_req "ferrohealth-ui")"
    if [[ "$req" != "=$want" ]]; then
      bad "ferrohealth-ui: root Cargo.toml requires ${req:-nothing}, $matrix pins =$want"
    else
      note "OK: ferrohealth-ui =$want (root Cargo.toml agrees)"
    fi
  fi
  # The console rule links FerroUI's guides at the tag of the pin (#1934).
  rule=.claude/rules/console-ui.md
  if [[ -f "$rule" ]]; then
    tick=$'\x60'
    stale="$(grep -oE "FerroUI/(blob|tree)/v[0-9][^/]*|today ${tick}=?v?[0-9][^${tick}]*${tick}" "$rule" |
      grep -vE "/v$want\$|${tick}=?v?$want${tick}\$" || true)"
    if [[ -n "$stale" ]]; then
      bad "$rule names FerroUI $(tr '\n' ' ' <<< "$stale")where $matrix pins $want"
    else
      note "OK: $rule links FerroUI v$want"
    fi
  fi
fi
# The browser journeys: the WebDriver client against the root Cargo.toml, and
# the Chrome for Testing release the journeys job installs.
want="$(pin_of "thirtyfour" "$matrix")"
if [[ -z "$want" ]]; then
  bad "$matrix has no thirtyfour row"
elif [[ -f Cargo.toml ]]; then
  req="$(manifest_req "thirtyfour")"
  if [[ "$req" != "$want" ]]; then
    bad "thirtyfour: root Cargo.toml requires ${req:-nothing}, $matrix pins $want"
  else
    note "OK: thirtyfour $want (root Cargo.toml agrees)"
  fi
fi
want="$(pin_of "Chrome for Testing (Chrome and chromedriver)" "$matrix")"
if [[ -f .github/workflows/ci.yml ]]; then
  found="$(sed -nE 's|^[[:space:]]*chrome-version:[[:space:]]*([^[:space:]#]+).*|\1|p' .github/workflows/ci.yml | sort -u)"
  if [[ -z "$want" ]]; then
    bad "$matrix has no Chrome for Testing row"
  elif [[ -z "$found" ]]; then
    bad "ci.yml pins no chrome-version"
  elif [[ "$found" != "$want" ]]; then
    bad "Chrome for Testing: ci.yml pins $(printf '%s' "$found" | tr '\n' ' '), $matrix pins $want"
  else
    note "OK: Chrome for Testing $found"
  fi
fi
# The local install of that release: its version and each zip's SHA-256 in
# the install script against their rows.
journey_tools=scripts/release/journey-tools.sh
for pair in \
  "Chrome for Testing (Chrome and chromedriver)|chrome_version" \
  "Chrome for Testing, chrome-linux64.zip SHA-256|chrome_linux64_sha256" \
  "Chrome for Testing, chrome-mac-arm64.zip SHA-256|chrome_mac_arm64_sha256" \
  "Chrome for Testing, chromedriver-linux64.zip SHA-256|chromedriver_linux64_sha256" \
  "Chrome for Testing, chromedriver-mac-arm64.zip SHA-256|chromedriver_mac_arm64_sha256"; do
  item="${pair%|*}"
  want="$(pin_of "$item" "$matrix")"
  found="$(sed -nE "s|^${pair#*|}=\"([^\"]+)\"\$|\1|p" "$journey_tools" 2>/dev/null)"
  if [[ -z "$want" ]]; then
    bad "$matrix has no '$item' row"
  elif [[ "$found" != "$want" ]]; then
    bad "$item: $journey_tools holds ${found:-nothing}, $matrix pins $want"
  else
    note "OK: $item $want"
  fi
done

echo "== vendored corpora (docs/specs/*/PROVENANCE.md <-> $matrix)"
# The reference a pin cell names: its first 40-hex token (a commit), else its
# first 64-hex token (the sha256 of a FHIR package tarball, or the pin-set
# digest of a corpus pinned file by file), else the token after the word
# `tag`.
pinned_ref_of() {
  local cell="$1"
  awk '{
    for (i = 1; i <= NF; i++) { t = $i; gsub(/[,.;:]+$/, "", t); if (t ~ /^[0-9a-f]{40}$/) { print t; exit } }
    for (i = 1; i <= NF; i++) { t = $i; gsub(/[,.;:]+$/, "", t); if (t ~ /^[0-9a-f]{64}$/) { print t; exit } }
    for (i = 1; i < NF; i++) if ($i == "tag") { t = $(i + 1); gsub(/[,.;:]+$/, "", t); print t; exit }
  }' <<< "$cell"
}

# The judged checkout's own corpus list, so a corpus a branch adds is judged
# by that branch; a checkout without one is judged by the list beside this
# script. Either is read as data by read_corpora, never sourced.
corpora_file=scripts/checks/versions-corpora.txt
if [[ ! -f "$corpora_file" ]]; then
  note "$root has no $corpora_file; reading the corpus list beside this script"
  corpora_file="$script_dir/versions-corpora.txt"
fi
read_corpora "$corpora_file"

agreed=0
expected=0
while IFS='|' read -r dir item; do
  [[ -n "$dir" ]] || continue
  expected=$((expected + 1))
  cell="$(pin_cell_of "$item" "$matrix")"
  want="$(pinned_ref_of "$cell")"
  if [[ -z "$cell" ]]; then
    bad "$matrix has no '$item' row"
  elif [[ -z "$want" ]]; then
    bad "the $matrix pin for '$item' names no commit and no tag"
  elif [[ ! -f "$dir/PROVENANCE.md" ]]; then
    bad "$dir/PROVENANCE.md is missing; run the vendor script that $matrix names for '$item'"
  elif ! grep -qF "$want" "$dir/PROVENANCE.md"; then
    bad "$dir/PROVENANCE.md does not name the pin $want that $matrix records for '$item'"
  else
    agreed=$((agreed + 1))
  fi
done <<< "$corpora"
[[ "$agreed" -eq "$expected" ]] && note "OK: all $expected corpus provenance stamps name their pin"

# Every matrix row whose source cell names a docs/specs/*/PROVENANCE.md is in
# the list above, so a corpus row added without its stamp check fails here.
unread="$(LISTED="$corpora" awk -F'|' '
  BEGIN { n = split(ENVIRON["LISTED"], l, "\n"); for (i = 1; i <= n; i++) { have[l[i]] = 1 } }
  NF >= 4 && match($4, /docs\/specs\/[^\/`]+\/PROVENANCE\.md/) {
    dir = substr($4, RSTART, RLENGTH); sub(/\/PROVENANCE\.md$/, "", dir)
    item = $2; gsub(/`/, "", item); gsub(/^[[:space:]]+|[[:space:]]+$/, "", item)
    if (!((dir "|" item) in have)) { print item " (" dir ")" }
  }' "$matrix")"
if [[ -n "$unread" ]]; then
  while IFS= read -r row; do
    bad "the $matrix row '$row' names a provenance stamp this check does not read; add it to $corpora_file"
  done <<< "$unread"
else
  note "OK: every $matrix row that names a provenance stamp is checked"
fi

# The specification row pins a version and the corpus row a commit; the
# provenance records the version that commit's antora.yml declares, so a re-pin
# that moves one and not the other is caught here.
spec_prov=docs/specs/federation-spec/PROVENANCE.md
if [[ -f "$spec_prov" ]]; then
  want="$(pin_of "Federation Tier with AQL" "$matrix")"
  found="$(sed -nE "s/.*spec-version: '([^']+)'.*/\1/p" "$spec_prov" | head -n1)"
  if [[ -z "$found" ]]; then
    bad "$spec_prov records no spec-version"
  elif [[ "$found" != "$want" ]]; then
    bad "Federation Tier with AQL: the vendored source declares $found, $matrix pins $want"
  else
    note "OK: the vendored federation specification declares $found"
  fi
fi

echo "== container images (docker/Dockerfile, docker/console/Dockerfile, compose.yaml <-> $matrix)"
# The gateway image and the operator console image build on the one pinned
# base.
for dockerfile in docker/Dockerfile docker/console/Dockerfile; do
  shipped "$dockerfile" || continue
  # The base is the last stage; an earlier one only stages files for it.
  base="$(sed -nE 's|^FROM[[:space:]]+([^[:space:]]+).*|\1|p' "$dockerfile" | tail -n1)"
  want_base="$(pin_of "Container base image" "$matrix")"
  if [[ -z "$base" ]]; then
    bad "$dockerfile has no FROM"
  elif [[ -z "$want_base" ]]; then
    bad "$matrix has no 'Container base image' row"
  elif [[ "$base" != "$want_base" ]]; then
    bad "base image: $dockerfile builds on $base, $matrix pins $want_base"
  else
    note "OK: $dockerfile builds on the pinned base"
  fi
  # The digest belongs to the FROM alone; the base.name label names the tag it
  # was resolved from, and the two must name the same image.
  label_base="$(sed -nE 's|.*org\.opencontainers\.image\.base\.name="([^"]+)".*|\1|p' "$dockerfile" | head -n1)"
  if [[ -n "$base" ]] && [[ "${base%@*}" != "$label_base" ]]; then
    bad "$dockerfile labels its base as '$label_base' but builds on ${base%@*}"
  fi
done
if shipped compose.yaml; then
  # Every digest-pinned image is one of the matrix's pin cells, verbatim.
  pinned="$(sed -nE 's|^[[:space:]]*image:[[:space:]]*([^[:space:]]+@sha256:[0-9a-f]{64})[[:space:]]*$|\1|p' compose.yaml | sort -u)"
  agreed=0
  while IFS= read -r ref; do
    [[ -n "$ref" ]] || continue
    if grep -qF "\`$ref\`" "$matrix"; then
      agreed=$((agreed + 1))
    else
      bad "compose.yaml runs $ref, which no $matrix row pins"
    fi
  done <<< "$pinned"
  [[ "$agreed" -gt 0 ]] && note "OK: all $agreed digest-pinned compose.yaml images are rows of $matrix"
  # An image that is neither digest-pinned nor the gateway's own is a drift
  # the line above cannot see.
  while IFS= read -r ref; do
    [[ -n "$ref" ]] || continue
    case "$ref" in
    *@sha256:* | ghcr.io/ferrohealth/ferrofed:*) ;;
    *) bad "compose.yaml runs $ref, which is not pinned by digest" ;;
    esac
  done < <(sed -nE 's|^[[:space:]]*image:[[:space:]]*([^[:space:]]+)[[:space:]]*$|\1|p' compose.yaml)
  tags="$(sed -nE 's|^[[:space:]]*image:[[:space:]]*ghcr\.io/ferrohealth/ferrofed:\$\{[A-Za-z_][A-Za-z0-9_]*:-([^}]+)\}[[:space:]]*$|\1|p' compose.yaml | sort -u)"
  if [[ -z "$tags" ]]; then
    bad "compose.yaml has no ghcr.io/ferrohealth/ferrofed image tag default"
  elif [[ "$(line_count "$tags")" -gt 1 ]]; then
    bad "compose.yaml names more than one ferrofed tag default: $(printf '%s' "$tags" | tr '\n' ' ')"
  elif [[ "$tags" != "$want_product" ]]; then
    bad "quickstart tag: compose.yaml runs $tags, $matrix pins the product version $want_product"
  else
    note "OK: the compose.yaml gateway tag is the product version $tags"
  fi
fi
# The compose.yaml every release carries runs the gateway image and, under
# its console profile, the console image, both at the version of the
# release, so their one tag default moves with the cut.
release_compose=deploy/compose/compose.yaml
if shipped "$release_compose"; then
  images="$(sed -nE 's|^[[:space:]]*image:[[:space:]]*([^[:space:]]+)[[:space:]]*$|\1|p' "$release_compose" | sort -u)"
  [[ -n "$images" ]] || bad "$release_compose runs no image"
  while IFS= read -r ref; do
    [[ -n "$ref" ]] || continue
    case "$ref" in
    "ghcr.io/ferrohealth/ferrofed:\${FERROFED_VERSION:-"*"}") ;;
    "ghcr.io/ferrohealth/ferrofed-console:\${FERROFED_VERSION:-"*"}") ;;
    *) bad "$release_compose runs $ref, which is not ghcr.io/ferrohealth/ferrofed:\${FERROFED_VERSION:-<version>} or ghcr.io/ferrohealth/ferrofed-console:\${FERROFED_VERSION:-<version>}" ;;
    esac
  done <<< "$images"
  grep -qE '^[[:space:]]*image:[[:space:]]*ghcr\.io/ferrohealth/ferrofed-console:' "$release_compose" ||
    bad "$release_compose runs no ghcr.io/ferrohealth/ferrofed-console image"
  tags="$(sed -nE 's|^[[:space:]]*image:[[:space:]]*ghcr\.io/ferrohealth/ferrofed(-console)?:\$\{FERROFED_VERSION:-([^}]+)\}[[:space:]]*$|\2|p' "$release_compose" | sort -u)"
  if [[ -z "$tags" ]]; then
    bad "$release_compose has no ghcr.io/ferrohealth/ferrofed image tag default"
  elif [[ "$(line_count "$tags")" -gt 1 ]]; then
    bad "$release_compose names more than one ferrofed tag default: $(printf '%s' "$tags" | tr '\n' ' ')"
  elif [[ "$tags" != "$want_product" ]]; then
    bad "release compose tag: $release_compose runs $tags, $matrix pins the product version $want_product"
  else
    note "OK: the $release_compose gateway and console tags are the product version $tags"
  fi
fi
statefulset_tag deploy/kubernetes/base/statefulset.yaml "$want_product"
statefulset_tag deploy/kubernetes/components/console/deployment.yaml "$want_product" ferrofed-console

echo "== licence (LICENSE <-> SPDX headers, manifests, badges, labels)"
if [[ -f LICENSE ]]; then
  stale=0
  if ! grep -q 'Business Source License 1.1' LICENSE; then
    bad "LICENSE is not the Business Source License 1.1"
    stale=1
  fi
  # The SPDX tag is anchored to the start of its line, after an optional
  # comment marker, so a header claim is caught while the same text quoted
  # inside a string literal is not. Vendored trees keep their upstream terms
  # and are outside the check.
  while IFS= read -r hit; do
    [[ -n "$hit" ]] || continue
    bad "stale licence claim at $hit"
    stale=1
  done < <(git grep -n -E '^[[:space:]]*([/#*]+|<!--)?[[:space:]]*SPDX-License-Identifier: (MIT|Apache-2\.0)|License-MIT|License-Apache|^license = "(MIT|Apache-2\.0)"|^license: (MIT|Apache-2\.0)|image\.licenses="?(MIT|Apache)' \
    -- ':!LICENSE' ':!CHANGELOG.md' ':!scripts/checks/versions.sh' ':(glob,exclude)**/vendor/**' \
    ':(glob,exclude)docs/specs/**' || true)
  [[ "$stale" -eq 0 ]] && note "OK: every first-party file names BUSL-1.1"
else
  bad "LICENSE is missing"
fi

echo
if [[ "$fail" -ne 0 ]]; then
  echo "versions: DRIFT detected" >&2
  exit 1
fi
echo "versions: OK (every present check agrees)"
