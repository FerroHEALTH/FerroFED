#!/usr/bin/env bash
# SPDX-FileCopyrightText: Cadasto B.V.
# SPDX-License-Identifier: BUSL-1.1
# Which workspace members a change reaches, and so which CI lanes it needs
# (#2521). The `detect` job of ci.yml reads it. No specification governs
# this: our own design.
#
# Usage:
#   scripts/checks/affected.sh --base <rev> [--head <rev> | --worktree]
#   scripts/checks/affected.sh --all
#   scripts/checks/affected.sh --self-test
#
#   --base <rev>   the revision the change is measured from
#   --head <rev>   the revision the change ends at (default HEAD)
#   --worktree     measure to the working tree, untracked files included
#                  (the local gate, scripts/checks/fast.sh)
#   --all          every member, every lane (a push to main, a dispatch)
#   --self-test    checks the classification of synthetic changes against
#                  the real workspace graph
#
# Output: key=value lines on stdout, the form $GITHUB_OUTPUT reads:
#   all          true when a changed path reaches everything
#   build        the members whose code the change reaches, space-separated
#   test         the members whose tests the change reaches: build, the
#                members whose sources name a changed file they read, and
#                every member when the server is reached
#   build_args   cargo's package arguments for build (--workspace when all)
#   test_args    cargo's package arguments for test (--workspace when all)
#   doc_args     cargo's package arguments for the doctests: the members of
#                test with a library target (--workspace when all)
#   rust         true when any member's code is reached (clippy, rustdoc,
#                msrv, features)
#   tests        true when any member's tests are reached (the test lane)
#   server       ferrofed-server's tests are reached through code, its own
#                or a member it builds or tests with, or a file a container
#                test reads (its binding builds, the container lanes, the
#                conformance report, the validator, the performance gate)
#   release      the release compose lane: the server, or a file one of its
#                scripts names
#   console      ferrofed-console is reached (the console's Node lane)
#   library      a member under crates/ is reached (the packaging dry run)
#   manifests    a manifest or a lockfile changed (cargo-deny, the
#                dependency review)
#
# A path under a member's directory reaches that member's code. A path
# outside every member reaches everything, unless it is documentation (the
# book, the docs other than the vendored specifications and the pin matrix,
# the changelog and its fragments, the agent rules under .claude, and the
# Markdown files at the root): such
# a path reaches the tests of every member whose Rust source names it, or a
# directory above it, in a string literal, and the code of a member whose
# build script names it; a bare directory name counts, so a member can count
# as a reader when it is not, never the reverse. A member whose code is
# reached reaches the code of its normal and build dependants, transitively,
# and the tests of their dev-dependants; a member whose tests read a file
# reaches no other member. A script under scripts/checks that no Rust-tier
# input reads (scripts/checks/rust-tier.sh) reaches nothing; the guards job
# runs it.
# CI configuration, the manifests' root, the lockfile, the toolchain and any
# other script reach everything, so an unknown input is never unguarded.
#
# Needs git, jq, yq and cargo (cargo metadata --no-deps reads no registry).
# Exit 0 on success, 1 on a failed self-test or a graph it cannot read, 2 on a
# usage error.
set -euo pipefail
export LC_ALL=C

die() {
  echo "affected: $*" >&2
  exit 1
}

usage() {
  sed -n '/^# Usage:/,/^# Output:/p' "$0" | sed '$d' | sed 's/^# \{0,1\}//' >&2
  exit 2
}

readonly RELEASE_JOB=release-compose
readonly CI=.github/workflows/ci.yml
# A path literal: an optional run of leading / and ../, then path segments.
readonly LITERAL='"(/|\.\./)*[A-Za-z0-9_.-]+(/[A-Za-z0-9_.-]+)*/?"'

# graph: one line per member, "name<TAB>dir<TAB>deps<TAB>lib", deps the
# workspace members it depends on as name:kind, kind normal, build or dev,
# and lib true when the member has a library target.
graph() {
  local root
  root="$(pwd -P)/"
  cargo metadata --no-deps --format-version 1 --offline 2>/dev/null |
    jq -r --arg root "$root" '
      [.packages[].name] as $members
      | .packages[]
      | [ .name,
          (.manifest_path | sub("/Cargo.toml$"; "") | ltrimstr($root)),
          ([ .dependencies[]
             | select(.path != null and (.name as $n | $members | index($n)))
             | "\(.name):\(.kind // "normal")" ] | join(" ")),
          (any(.targets[]; any(.kind[]; . == "lib")) | tostring) ]
      | @tsv' || die "cargo metadata could not read the workspace graph"
}

# members: the member names in workspace order, space-separated.
members() {
  awk -F'\t' '{ printf "%s%s", sep, $1; sep = " " } END { print "" }' <<< "$GRAPH"
}

# owner: the member whose directory holds path $1, or nothing.
owner() {
  awk -F'\t' -v path="$1" 'index(path, $2 "/") == 1 { print $1; exit }' <<< "$GRAPH"
}

# documentation: whether path $1 is documentation (see the header).
documentation() {
  case "$1" in
  docs/specs/* | docs/VERSIONS.md) return 1 ;;
  website/* | docs/* | changelog.d/* | .claude/*) return 0 ;;
  */*) return 1 ;;
  *.md) return 0 ;;
  *) return 1 ;;
  esac
}

# normal: the literals on stdin, their quotes, leading / and ../ and trailing
# / taken off, the empty ones dropped.
normal() {
  awk '{
    gsub(/"/, "")
    while (sub(/^(\.\.\/|\/)/, "")) {}
    sub(/\/$/, "")
    if ($0 != "") print
  }'
}

# read_table: every path literal of the members' Rust sources, one a line as
# member:kind<TAB>literal, kind build in a build script, e2e in a container
# test module and test otherwise.
read_table() {
  { git grep -o -E -- "$LITERAL" -- '*.rs' || true; } |
    awk -F"\t" '
      NR == FNR { n++; name[n] = $1; dir[n] = $2; next }
      {
        cut = index($0, ":")
        file = substr($0, 1, cut - 1)
        literal = substr($0, cut + 1)
        for (i = 1; i <= n; i++) {
          if (index(file, dir[i] "/") == 1) {
            kind = "test"
            if (file == dir[i] "/build.rs") kind = "build"
            else if (file ~ /\/tests\/it\/e2e(\/|\.rs$)/) kind = "e2e"
            gsub(/"/, "", literal)
            while (sub(/^(\.\.\/|\/)/, "", literal)) {}
            sub(/\/$/, "", literal)
            if (literal != "") print name[i] ":" kind "\t" literal
            break
          }
        }
      }' <(printf "%s\n" "$GRAPH") - | sort -u
}

# release_table: every path the scripts of the release compose job name.
release_table() {
  local scripts
  scripts="$(yq ".jobs.\"$RELEASE_JOB\".steps[].run // \"\"" "$CI" |
    grep -o -E 'scripts/[A-Za-z0-9_./-]+\.sh' | sort -u)"
  [[ -n "$scripts" ]] || die "the $RELEASE_JOB job of $CI runs no script"
  # shellcheck disable=SC2086
  grep -h -o -E '[A-Za-z0-9_.-]+(/[A-Za-z0-9_.-]+)*/?' $scripts | normal | sort -u
}

# matching: the first fields of the table on stdin whose literal names path
# $1: the literal is the path, or a directory above it.
matching() {
  awk -F'\t' -v path="$1" '
    path == $NF || index(path, $NF "/") == 1 { print $1 }' | sort -u
}

# dependants: the members that depend on member $1 with a dependency of the
# kinds matching the regex $2.
dependants() {
  awk -F'\t' -v member="$1" -v kinds="$2" '
    {
      n = split($3, deps, " ")
      for (i = 1; i <= n; i++) {
        split(deps[i], dep, ":")
        if (dep[1] == member && dep[2] ~ kinds && $1 != member) { print $1; break }
      }
    }' <<< "$GRAPH"
}

# close: the members on stdin with their normal and build dependants,
# transitively.
close() {
  local set next member
  set="$(sed '/^$/d' | sort -u)"
  while :; do
    next="$( {
      printf '%s\n' "$set"
      while read -r member; do
        [[ -n "$member" ]] && dependants "$member" '^(normal|build)$'
      done <<< "$set"
    } | sed '/^$/d' | sort -u)"
    [[ "$next" == "$set" ]] && break
    set="$next"
  done
  printf '%s\n' "$set"
}

# with_dev: the members on stdin and their dev-dependants.
with_dev() {
  local member
  while read -r member; do
    [[ -n "$member" ]] || continue
    echo "$member"
    dependants "$member" '^dev$'
  done
}

# ordered: the members on stdin in workspace order, space-separated.
ordered() {
  local set member out=()
  set="$(sed '/^$/d' | sort -u)"
  for member in $(members); do
    grep -Fxq -- "$member" <<< "$set" && out+=("$member")
  done
  echo "${out[*]:-}"
}

# args: cargo's package arguments for the members $1, --workspace for all.
args() {
  local member out=()
  if [[ "$1" == "$(members)" ]]; then
    echo --workspace
    return
  fi
  for member in $1; do
    out+=(-p "$member")
  done
  echo "${out[*]:-}"
}

# libraries: the members of $1 with a library target, space-separated.
libraries() {
  awk -F'\t' -v set=" $1 " '$4 == "true" && index(set, " " $1 " ") { print $1 }' <<< "$GRAPH" |
    ordered
}

has() {
  [[ " $1 " == *" $2 "* ]]
}

emit_all() {
  local everyone
  everyone="$(members)"
  cat << EOF
all=true
build=$everyone
test=$everyone
build_args=--workspace
test_args=--workspace
doc_args=--workspace
rust=true
tests=true
server=true
release=true
console=true
library=true
manifests=true
EOF
}

# classify: the outputs for the changed paths on stdin.
classify() {
  local path member kind changed=() code=() data=() release=false manifests=false
  local container=false
  local reads="" releases="" tabled=false
  while IFS= read -r path; do
    [[ -n "$path" ]] && changed+=("$path")
  done
  for path in ${changed[@]+"${changed[@]}"}; do
    case "$path" in
    */Cargo.toml | Cargo.lock | */package.json | */package-lock.json) manifests=true ;;
    esac
    member="$(owner "$path")"
    if [[ -n "$member" ]]; then
      code+=("$member")
      continue
    fi
    # The selection itself: a change to it runs everything it selects.
    if [[ "$path" == scripts/checks/affected.sh || "$path" == scripts/checks/rust-tier.sh ]]; then
      emit_all
      return
    fi
    if [[ "$path" == scripts/checks/*.sh && "$path" != scripts/checks/*/* ]]; then
      if [[ "$(printf '%s\n' "$path" | bash scripts/checks/rust-tier.sh)" == "cargo=false" ]]; then
        continue
      fi
      emit_all
      return
    fi
    if ! documentation "$path"; then
      emit_all
      return
    fi
    if [[ "$tabled" == false ]]; then
      reads="$(read_table)"
      releases="$(release_table)"
      tabled=true
    fi
    while IFS=: read -r member kind; do
      [[ -n "$member" ]] || continue
      case "$kind" in
      build) code+=("$member") ;;
      e2e)
        data+=("$member")
        container=true
        ;;
      *) data+=("$member") ;;
      esac
    done < <(matching "$path" <<< "$reads")
    [[ -n "$(matching "$path" <<< "$releases")" ]] && release=true
  done
  local build tested test_set
  build="$(printf '%s\n' ${code[@]+"${code[@]}"} | close | ordered)"
  tested="$(printf '%s\n' ${code[@]+"${code[@]}"} | close | with_dev | ordered)"
  test_set="$( {
    tr ' ' '\n' <<< "$tested"
    printf '%s\n' ${data[@]+"${data[@]}"}
  } | ordered)"
  local rust=false tests=false server=false console=false library=false name dir _
  [[ -n "$build" ]] && rust=true
  [[ -n "$test_set" ]] && tests=true
  has "$test_set" ferrofed-console && console=true
  has "$build" ferrofed-server && release=true
  # The conformance report and the validator read the whole offline run, so a
  # change that reaches the server's tests runs every member's tests.
  if has "$tested" ferrofed-server || [[ "$container" == true ]]; then
    server=true
    test_set="$(members)"
  fi
  while IFS=$'\t' read -r name dir _; do
    [[ "$dir" == crates/* ]] && has "$build" "$name" && library=true
  done <<< "$GRAPH"
  cat << EOF
all=false
build=$build
test=$test_set
build_args=$(args "$build")
test_args=$(args "$test_set")
doc_args=$(if [[ "$test_set" == "$(members)" ]]; then echo --workspace; else args "$(libraries "$test_set")"; fi)
rust=$rust
tests=$tests
server=$server
release=$release
console=$console
library=$library
manifests=$manifests
EOF
}

self_test() {
  local failed=0
  # expect NAME KEY=VALUE... -- PATH...: the classification of the paths
  # holds every KEY=VALUE.
  expect() {
    local name="$1" want=() got pair
    shift
    while [[ "$1" != -- ]]; do
      want+=("$1")
      shift
    done
    shift
    got="$(printf '%s\n' "$@" | classify)"
    for pair in ${want[@]+"${want[@]}"}; do
      if ! grep -Fxq -- "$pair" <<< "$got"; then
        echo "affected: self-test failed: $name: wanted $pair, got:" >&2
        printf '  %s\n' "${got//$'\n'/$'\n'  }" >&2
        failed=1
      fi
    done
  }
  expect "a console-only change" \
    all=false build=ferrofed-console "test=ferrofed-testkit ferrofed-console" rust=true server=false \
    console=true release=false library=false manifests=false \
    -- app/ferrofed-console/resources/js/pages/Topology.tsx
  expect "a console page and its locked npm dependencies" \
    server=false console=true manifests=true \
    -- app/ferrofed-console/resources/js/pages/Topology.tsx app/ferrofed-console/package-lock.json
  expect "a page of the book the server's tests read" \
    all=false build= "test=ferrofed-operator-api ferrofed-server" rust=false tests=true server=false console=false \
    -- website/book/src/operate/operator-console.md
  expect "a changelog fragment" \
    all=false build= test=ferrofed-server server=false console=false release=true \
    -- changelog.d/2521-ci-selection.changed.md
  expect "a Markdown file at the root no test reads" \
    all=false build= test= rust=false tests=false release=false \
    -- CODE_OF_CONDUCT.md
  expect "the changelog the console's build script reads" \
    build=ferrofed-console console=true server=false \
    -- CHANGELOG.md
  expect "a server source" \
    all=false server=true release=true console=false library=false test_args=--workspace \
    -- app/ferrofed-server/src/main.rs
  expect "a shared crate reaches the server and the console" \
    server=true console=true library=false \
    -- app/ferrofed-operator-api/src/query.rs
  expect "the testkit the container tests start from" \
    server=true release=false console=true test_args=--workspace \
    -- tools/ferrofed-testkit/src/emit.rs
  expect "a container test of the server" \
    server=true release=true \
    -- app/ferrofed-server/tests/it/e2e/mod.rs
  expect "a library crate" \
    server=true console=true library=true \
    -- crates/openehr-federation/src/lib.rs
  expect "a console page and a server source" \
    server=true console=true \
    -- app/ferrofed-console/resources/js/pages/Topology.tsx app/ferrofed-server/src/main.rs
  expect "a tool with no library target" \
    all=false test=forwarders "test_args=-p forwarders" doc_args= \
    -- tools/forwarders/src/main.rs
  expect "the CI workflow" all=true build_args=--workspace -- .github/workflows/ci.yml
  expect "the lockfile" all=true -- Cargo.lock
  expect "the toolchain" all=true -- rust-toolchain.toml
  expect "a vendored specification" all=true -- docs/specs/fhir-r4/codesystem.html
  expect "the pin matrix" all=true -- docs/VERSIONS.md
  expect "an unknown file" all=true -- docker/quickstart/ferrofed.toml
  expect "a script a Rust-tier lane runs" all=true -- scripts/checks/release-compose.sh
  expect "the selection itself" all=true -- scripts/checks/affected.sh
  expect "an agent rule" all=false rust=false tests=false -- .claude/rules/ci-cd.md
  expect "a new guard no Rust-tier lane reads" \
    all=false build= test= rust=false tests=false server=false console=false \
    -- scripts/checks/a-new-guard.sh
  expect "no change" all=false rust=false tests=false --
  if ((failed)); then
    exit 1
  fi
  echo "affected: self-test passed."
}

cd "$(git rev-parse --show-toplevel)"
base="" head=HEAD mode="" worktree=false
while (($# > 0)); do
  case "$1" in
  --base)
    base="${2:?}"
    mode="diff"
    shift 2
    ;;
  --head)
    head="${2:?}"
    shift 2
    ;;
  --worktree)
    worktree=true
    shift
    ;;
  --all)
    mode=all
    shift
    ;;
  --self-test)
    mode=self-test
    shift
    ;;
  *) usage ;;
  esac
done
GRAPH="$(graph)"
[[ -n "$GRAPH" ]] || die "the workspace has no member"
readonly GRAPH
case "$mode" in
all) emit_all ;;
diff)
  if [[ "$worktree" == true ]]; then
    {
      git diff --name-only "$base" --
      git ls-files --others --exclude-standard
    } | sort -u | classify
  else
    git diff --name-only "$base" "$head" | classify
  fi
  ;;
self-test) self_test ;;
*) usage ;;
esac
