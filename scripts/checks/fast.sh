#!/usr/bin/env bash
# SPDX-FileCopyrightText: Cadasto B.V.
# SPDX-License-Identifier: BUSL-1.1
# The default local gate: rustfmt, clippy, nextest and the doctests on the
# workspace packages whose tests a change reaches, and a check of the fuzz
# crate when the change reaches a crate it builds on. No specification
# governs this: our own design.
#
# The packages are the ones scripts/checks/affected.sh finds for CI's lanes
# (#2521), measured to the working tree: a package whose directory the change
# touches, the packages that build on it, a package whose sources name a
# changed document, and every package when the change touches CI, the
# manifests' root, the lockfile, the toolchain, a shared script or a file the
# selection does not know.
#
# Usage:
#   scripts/checks/fast.sh [--base <rev>] [--all] [--dry-run]
#   scripts/checks/fast.sh --self-test
#
#   --base <rev>   measure from this revision instead of the merge base
#                  with origin/main
#   --all          every package, as a push to main runs them
#   --dry-run      print the plan and run nothing
#   --self-test    prove the plan over a fixture workspace and run nothing
#
# The change is measured from the base to the working tree, untracked files
# included. Each step is one cargo invocation over the whole reached set, so
# a shared dependency builds once.
# Exit 0 when every step passed, 1 when one failed, 2 on a usage error.
set -euo pipefail
self="$(cd "$(dirname "$0")" && pwd -P)/$(basename "$0")"

usage() {
  sed -n '/^# Usage:/,/^# The change is/p' "$0" | sed '$d' | sed 's/^# \{0,1\}//' >&2
  exit 2
}

# The self-test builds a fixture workspace of two crates, `core` and `edge`,
# where `edge` depends on `core`, copies this script into it and reads the
# plan of a dry run for each kind of change: a file of `edge` reaches `edge`
# alone, a file of `core` reaches both, a root manifest reaches both, and a
# file under docs/ that no source names reaches none. It builds nothing and
# needs no network.
self_test() {
  local work failed=0
  work="$(mktemp -d)"
  # shellcheck disable=SC2064 # expand $work now: the local is gone at EXIT.
  trap "rm -rf '$work'" EXIT
  export GIT_CONFIG_GLOBAL=/dev/null GIT_CONFIG_NOSYSTEM=1
  mkdir -p "$work/scripts/checks" "$work/core/src" "$work/edge/src" "$work/docs" "$work/.github/workflows"
  cp "$self" "$work/scripts/checks/fast.sh"
  cp "$(dirname "$self")/affected.sh" "$(dirname "$self")/rust-tier.sh" "$work/scripts/checks/"
  printf 'jobs:\n  release-compose:\n    steps:\n      - run: bash scripts/checks/release.sh\n' > "$work/.github/workflows/ci.yml"
  printf '#!/usr/bin/env bash\necho release\n' > "$work/scripts/checks/release.sh"
  printf '[workspace]\nmembers = ["core", "edge"]\nresolver = "3"\n' > "$work/Cargo.toml"
  printf '[package]\nname = "core"\nversion = "0.0.0"\nedition = "2024"\n' > "$work/core/Cargo.toml"
  printf '[package]\nname = "edge"\nversion = "0.0.0"\nedition = "2024"\n\n[dependencies]\ncore = { path = "../core" }\n' > "$work/edge/Cargo.toml"
  : > "$work/core/src/lib.rs"
  : > "$work/edge/src/lib.rs"
  printf 'notes\n' > "$work/docs/notes.md"
  (cd "$work" && cargo generate-lockfile --offline --quiet && git init -q && git add -A &&
    git -c user.name=fixture -c user.email=fixture@example.invalid commit -q -m fixture)
  # reached NAME FILE WANT: a change to FILE reaches the packages WANT.
  reached() {
    local name="$1" file="$2" want="$3" got
    (cd "$work" && git checkout -q -- . && printf '\n' >> "$file")
    got="$(cd "$work" && bash scripts/checks/fast.sh --base HEAD --dry-run 2>&1 |
      sed -n 's/^fast: reached: //p; s/^fast: the change reaches no package.*/none/p' |
      tr ' ' '\n' | sed '/^$/d' | sort | tr '\n' ' ')"
    if [[ "$got" != "$want" ]]; then
      echo "fast: self-test failed: $name reached '$got', wanted '$want'." >&2
      failed=1
    fi
  }
  reached "a dependant's file" edge/src/lib.rs "edge "
  reached "a dependency's file" core/src/lib.rs "core edge "
  reached "a root manifest" Cargo.toml "core edge "
  reached "a document" docs/notes.md "none "
  if [[ "$failed" -ne 0 ]]; then
    exit 1
  fi
  echo "fast: self-test OK (a dependant, a dependency, a root manifest and a document)."
}

base=""
all=false
dry=false
while [[ $# -gt 0 ]]; do
  case "$1" in
    --base)
      [[ $# -ge 2 ]] || usage
      base="$2"
      shift 2
      ;;
    --all)
      all=true
      shift
      ;;
    --dry-run)
      dry=true
      shift
      ;;
    --self-test)
      self_test
      exit 0
      ;;
    *) usage ;;
  esac
done
cd "$(dirname "$self")/../.."

root="$(pwd -P)"
metadata="$(cargo metadata --format-version 1 --locked)"

if [[ "$all" = true ]]; then
  plan="$(bash scripts/checks/affected.sh --all)"
else
  if [[ -z "$base" ]]; then
    base="$(git merge-base origin/main HEAD)" || {
      echo "fast: no merge base with origin/main; fetch it or pass --base <rev>" >&2
      exit 1
    }
  fi
  plan="$(bash scripts/checks/affected.sh --base "$base" --worktree)"
fi
reached="$(sed -n 's/^test=//p' <<<"$plan")"

if [[ -z "${reached// /}" ]]; then
  echo "fast: the change reaches no package; nothing to run"
  exit 0
fi
echo "fast: reached: $reached"

run() {
  echo "+ $*"
  if [[ "$dry" = false ]]; then
    "$@"
  fi
}

# vendor_cache: the FHIR packages the tests read live in the ignored
# .vendor-cache/ (ferrofed_testkit::fhir_packages), which a fresh worktree
# lacks. A worktree first takes a copy of the main checkout's cache, then
# PINNED_CACHE_ONLY=1 scripts/vendor/fhir-packages.sh fetches every pinned
# package still missing and checks each against its sha256, as CI's
# fhir-packages action does (#2264).
vendor_cache() {
  local main
  main="$(dirname "$(git rev-parse --path-format=absolute --git-common-dir)")"
  if [[ ! -e .vendor-cache && "$main" != "$root" && -d "$main/.vendor-cache" ]]; then
    echo "fast: copying the vendor cache of $main"
    cp -R "$main/.vendor-cache" .vendor-cache
  fi
  if ! PINNED_CACHE_ONLY=1 bash scripts/vendor/fhir-packages.sh > /dev/null; then
    echo "fast: the FHIR packages the tests read are missing and could not be fetched; run PINNED_CACHE_ONLY=1 scripts/vendor/fhir-packages.sh" >&2
    return 1
  fi
}

args=()
for package in $reached; do args+=(-p "$package"); done
run cargo fmt --check ${args[@]+"${args[@]}"}
run cargo clippy --locked ${args[@]+"${args[@]}"} --all-targets --all-features -- -D warnings
# The shipped targets, where cargo::unused_dependencies sees a dependency only tests use (#2497).
CARGO_BUILD_WARNINGS=deny run cargo clippy --locked ${args[@]+"${args[@]}"} -- -D warnings
run vendor_cache
run cargo nextest run --locked ${args[@]+"${args[@]}"} --no-tests=pass
# `cargo test --doc` refuses a package without a library target.
libraries=" $(jq -r '
  .workspace_members as $members
  | .packages[]
  | select(.id as $id | $members | index($id))
  | select(any(.targets[]; any(.kind[]; . == "lib" or . == "rlib")))
  | .name
' <<<"$metadata" | tr '\n' ' ')"
docs=()
for package in $reached; do
  case "$libraries" in *" $package "*) docs+=(-p "$package") ;; esac
done
if [[ "${#docs[@]}" -gt 0 ]]; then
  run cargo test --doc --locked ${docs[@]+"${docs[@]}"}
fi
# The fuzz crate sits outside the workspace (fuzz/Cargo.toml), so the steps
# above never compile it; it is checked when the change reaches a crate it
# takes by path, on the stable toolchain, since a check runs no sanitizer.
fuzz_paths=" "
if [[ -f fuzz/Cargo.toml ]]; then
  fuzz_paths=" $(cargo metadata --manifest-path fuzz/Cargo.toml --format-version 1 --no-deps --locked |
    jq -r '.packages[].dependencies[] | select(.path != null) | .name' | tr '\n' ' ')"
fi
for package in $reached; do
  case "$fuzz_paths" in
    *" $package "*)
      run cargo check --locked --manifest-path fuzz/Cargo.toml --bins
      break
      ;;
  esac
done
if [[ "$dry" = true ]]; then
  echo "fast: dry run, nothing ran"
else
  echo "fast: every step passed"
fi
