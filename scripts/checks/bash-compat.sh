#!/usr/bin/env bash
# SPDX-FileCopyrightText: Cadasto B.V.
# SPDX-License-Identifier: BUSL-1.1
# The bash 3.2 guard: every shell program of the repository runs under the
# bash macOS ships, 3.2, or says which bash it needs and stops with a clear
# message (no specification governs this: our own design). CI runs bash 5,
# so a construct bash 3.2 lacks would pass every lane and fail first on a
# contributor's Mac.
#
# It reads every tracked *.sh under scripts/ and the session hooks, with each
# full-line comment blanked, and refuses two kinds of line:
#
#   syntax      a construct a later bash introduced: associative arrays,
#               mapfile and readarray, case modification (${v,,}, ${v^^}),
#               the |& pipe, the ;& and ;;& case terminators, namerefs, the
#               ${v@Q} transformations, coproc, wait -n, &>>, declare -g,
#               declare -l and -u, the bash-4 shopt options, the bash-4
#               variables, printf %(...)T, the -v test, {fd} redirections and
#               a negative substring length.
#   empty array an array that can be empty (assigned `name=()`, or filled by
#               `read -a name`) expanded as "${name[@]}" or "${name[*]}":
#               under `set -u`, bash before 4.4 calls the empty expansion an
#               unbound variable. Spell it ${name[@]+"${name[@]}"}.
#
# A script that needs a later bash declares it with a BASH_VERSINFO check
# that exits with a message, and the guard then skips it, for example:
#
#   if ((BASH_VERSINFO[0] < 4)); then
#     echo "this script needs bash 4 or later" >&2; exit 1
#   fi
#
# Usage:
#   scripts/checks/bash-compat.sh              check every tracked script
#   scripts/checks/bash-compat.sh --self-test  prove each refusal and pass
# Exit 1 naming each file, line and construct; 0 otherwise.
set -euo pipefail
cd "$(dirname "$0")/../.."

# The bash-4-and-later syntax, one rule per line: the bash release that
# introduced it, a tab, what it is, a tab, and an extended regular expression
# over a comment-blanked line.
# shellcheck disable=SC2016 # the rules are regular expressions, never expanded
readonly RULES='4.0	an associative array	(^|[;&|({[:space:]])(declare|local|typeset|readonly)[[:space:]]+-[a-zA-Z]*A
4.0	mapfile or readarray	(^|[;&|({[:space:]])(mapfile|readarray)([[:space:]]|$)
4.0	case modification of a parameter	\$\{[#!]?[A-Za-z_][A-Za-z0-9_]*(\[[^]]*\])?(\^|,)
4.0	the |& pipe	[[:space:]]\|&([[:space:]]|$)
4.0	a ;& or ;;& case terminator	(^|[^;&]);;?&[[:space:]]*$
4.0	the &>> redirection	&>>
4.0	coproc	(^|[;&|({[:space:]])coproc([[:space:]]|$)
4.0	declare -l or -u	(^|[;&|({[:space:]])(declare|local|typeset)[[:space:]]+-[a-zA-Z]*[lu]
4.0	a bash-4 shopt option	shopt[[:space:]]+-[su][[:space:]].*(globstar|lastpipe|inherit_errexit|autocd|checkjobs|dirspell|direxpand|globasciiranges|localvar_inherit|localvar_unset|assoc_expand_once|progcomp_alias|patsub_replacement|varredir_close|noexpand_translation|compat4)
4.0	a bash-4 variable	\$\{?(BASHPID|EPOCHSECONDS|EPOCHREALTIME|BASH_ARGV0|SRANDOM|READLINE_MARK)([^A-Za-z0-9_]|$)
4.1	a {fd} redirection	\{[A-Za-z_][A-Za-z0-9_]*\}[<>]
4.2	declare -g	(^|[;&|({[:space:]])(declare|local|typeset)[[:space:]]+-[a-zA-Z]*g
4.2	printf %(...)T	%[-0-9]*\([^)]*\)T
4.2	the -v test	(\[\[?|test)[[:space:]]+(![[:space:]]+)?-v[[:space:]]
4.2	a negative substring length	\$\{[A-Za-z_][A-Za-z0-9_]*:[^}:]*:[[:space:]]*-[0-9]
4.3	a nameref	(^|[;&|({[:space:]])(declare|local|typeset)[[:space:]]+-[a-zA-Z]*n
4.3	wait -n	(^|[;&|({[:space:]])wait[[:space:]]+-[a-zA-Z]*n
4.4	a ${v@...} transformation	\$\{[A-Za-z_][A-Za-z0-9_]*(\[[^]]*\])?@[QEPAaKkUuL]\}'

# check_pairs LIST: reports each bash-3.2 hazard of every file LIST names,
# one "<path><TAB><file>" a line, and returns 1 when any has one. Every
# file is read in one pass: its full-line comments are blanked into a copy,
# so line numbers hold, and each rule and each array search runs once over
# every copy, a script that checks BASH_VERSINFO on a code line left out.
check_pairs() {
  local list="$1" work since what regex rule=0 copies=() reals=() n
  work="$(mktemp -d)"
  awk -F'\t' '{ print NR "\t" $1 }' "$list" > "$work/paths"
  n=0
  while IFS=$'\t' read -r _ file; do
    n=$((n + 1))
    : > "$work/$n"
    copies+=("$work/$n")
    reals+=("$file")
  done < "$list"
  if [[ "$n" -eq 0 ]]; then
    rm -rf "$work"
    return 0
  fi
  awk -F'\t' -v dir="$work" '
    NR == FNR { copy[$2] = dir "/" FNR; next }
    FNR == 1 { if (out != "") close(out); out = copy[FILENAME] }
    { if ($0 ~ /^[[:space:]]*#/) print "" > out; else print > out }
  ' "$list" ${reals[@]+"${reals[@]}"}
  # The files that declare the bash they need.
  grep -l -E 'BASH_VERSINFO' ${copies[@]+"${copies[@]}"} /dev/null > "$work/declared" || true
  : > "$work/hits"
  while IFS=$'\t' read -r since what regex; do
    rule=$((rule + 1))
    grep -n -E -- "$regex" ${copies[@]+"${copies[@]}"} /dev/null \
      | awk -v dir="$work/" -v rule="$rule" -v since="$since" -v what="$what" '
          {
            rest = substr($0, length(dir) + 1)
            n = rest; sub(/:.*/, "", n)
            rest = substr(rest, length(n) + 2)
            line = rest; sub(/:.*/, "", line)
            print n "\t0\t" rule "\t" line "\t" since "\t" what
          }' >> "$work/hits" || true
  done <<< "$RULES"
  # The arrays each file assigns empty or fills with read -a, by name.
  {
    grep -o -H -E '(^|[^A-Za-z0-9_])[A-Za-z_][A-Za-z0-9_]*=\(\)' ${copies[@]+"${copies[@]}"} /dev/null \
      | sed -E 's/^([^:]*):[^A-Za-z_]?/\1	/; s/=\(\)$//' || true
    grep -o -H -E '(^|[;&|({[:space:]])read([[:space:]]+-[A-Za-z]+)*[[:space:]]+-[A-Za-z]*a[[:space:]]+[A-Za-z_][A-Za-z0-9_]*' ${copies[@]+"${copies[@]}"} /dev/null \
      | sed -E 's/^([^:]*):.*[[:space:]]/\1	/' || true
  } | LC_ALL=C sort -u > "$work/names"
  # Each unguarded expansion of such an array, the guarded form
  # ${name[@]+"${name[@]}"} masked first, as the one sanctioned spelling.
  LC_ALL=C awk -F'\t' -v dir="$work/" '
    FILENAME == ARGV[1] {
      n = substr($1, length(dir) + 1)
      count[n]++
      name[n, count[n]] = $2
      next
    }
    FNR == 1 { n = substr(FILENAME, length(dir) + 1) }
    {
      for (i = 1; i <= count[n]; i++) {
        a = name[n, i]
        text = $0
        gsub("\\$\\{" a "\\[[@*]\\]\\+\"\\$\\{" a "\\[[@*]\\]\\}\"\\}", "GUARDED", text)
        if (text ~ ("\\$\\{!?" a "\\[[@*]\\]\\}") && text !~ ("\\$\\{!" a "\\[@\\]\\}"))
          print n "\t1\t" i "\t" FNR "\t" a
      }
    }
  ' "$work/names" ${copies[@]+"${copies[@]}"} >> "$work/hits"
  local found
  found="$(LC_ALL=C awk -F'\t' -v dir="$work/" '
    FILENAME == ARGV[1] { path[$1] = $2; next }
    FILENAME == ARGV[2] { declared[substr($0, length(dir) + 1)] = 1; next }
    !($1 in declared) {
      if ($2 == 0)
        printf "%s\t%s\t%s\t%s\t::error file=%s,line=%s::%s:%s uses %s, which needs bash %s; macOS ships bash 3.2. Rewrite it, or declare the bash it needs with a BASH_VERSINFO check that exits with a message.\n", $1, $2, $3, $4, path[$1], $4, path[$1], $4, $6, $5
      else
        printf "%s\t%s\t%s\t%s\t::error file=%s,line=%s::%s:%s expands the array %s, which can be empty, unguarded; under set -u, bash 3.2 calls the empty expansion unbound. Write ${%s[@]+\"${%s[@]}\"}.\n", $1, $2, $3, $4, path[$1], $4, path[$1], $4, $5, $5, $5
    }
  ' "$work/paths" "$work/declared" "$work/hits" | LC_ALL=C sort -t "$(printf '\t')" -k1,1n -k2,2n -k3,3n -k4,4n | cut -f5-)"
  rm -rf "$work"
  if [[ -n "$found" ]]; then
    printf '%s\n' "$found" >&2
    return 1
  fi
  return 0
}

# check_file PATH FILE: reports each bash-3.2 hazard of FILE under PATH.
check_file() {
  local path="$1" file="$2" list status=0
  list="$(mktemp)"
  printf '%s\t%s\n' "$path" "$file" > "$list"
  check_pairs "$list" || status=$?
  rm -f "$list"
  return "$status"
}

check_tree() {
  local list count status=0
  list="$(mktemp)"
  git ls-files -- 'scripts/*.sh' 'scripts/**/*.sh' '.claude/hooks/*.sh' | LC_ALL=C sort -u \
    | awk '{ print $0 "\t" $0 }' > "$list"
  count=$(wc -l < "$list" | tr -d ' ')
  check_pairs "$list" || status=$?
  rm -f "$list"
  if [[ "$status" -eq 0 ]]; then
    echo "bash-compat: $count shell programs, every one runs under bash 3.2."
  fi
  return "$status"
}

# The self-test drives check_file over fixtures in a temporary directory:
# each refused construct fails, each near miss passes.
self_test() {
  local work failed=0
  work="$(mktemp -d)"
  # shellcheck disable=SC2064 # expand $work now: the local is gone at EXIT.
  trap "rm -rf '$work'" EXIT
  local n=0
  # expect WANT NAME LINE...: a script of the LINEs exits WANT.
  expect() {
    local want="$1" name="$2" status=0 file
    shift 2
    n=$((n + 1))
    file="$work/case-$n.sh"
    {
      printf '#!/usr/bin/env bash\nset -euo pipefail\n'
      printf '%s\n' "$@"
    } > "$file"
    check_file "$name" "$file" 2> /dev/null || status=$?
    if [[ "$status" -ne "$want" ]]; then
      echo "bash-compat: self-test failed: $name exited $status, wanted $want." >&2
      failed=1
    fi
  }
  local d='$' empty='args=()'
  expect 1 'declare -A' 'declare -A seen=()'
  expect 1 'local -A' 'f() {' '  local -A map' '}'
  expect 1 'mapfile' 'mapfile -t lines < file'
  expect 1 'readarray' 'x=1; readarray lines < file'
  expect 1 'lower case' "echo \"${d}{name,,}\""
  expect 1 'upper case' "echo \"${d}{name^^}\""
  expect 1 'first upper' "echo \"${d}{name^}\""
  expect 1 '|& pipe' 'make |& tee log'
  expect 1 ';& terminator' 'case x in' '  a) echo a ;&' '  b) echo b ;;' 'esac'
  expect 1 ';;& terminator' 'case x in' '  a) echo a ;;&' 'esac'
  expect 1 '&>>' 'echo x &>> log'
  expect 1 'coproc' 'coproc cat'
  expect 1 'declare -l' 'declare -l lower=X'
  expect 1 'shopt globstar' 'shopt -s globstar'
  expect 1 'shopt inherit_errexit' 'shopt -s nullglob inherit_errexit'
  expect 1 'EPOCHSECONDS' "echo ${d}EPOCHSECONDS"
  expect 1 'BASHPID' "echo ${d}{BASHPID}"
  expect 1 '{fd} redirection' 'exec {fd}> log'
  expect 1 'declare -g' 'f() { declare -g x=1; }'
  expect 1 'printf %()T' "printf '%(%F)T' -1"
  expect 1 '[[ -v ]]' 'if [[ -v name ]]; then :; fi'
  expect 1 'test -v' 'test -v name'
  expect 1 'negative length' "echo \"${d}{name:0:-1}\""
  expect 1 'nameref' "f() { local -n ref=${d}1; }"
  expect 1 'wait -n' 'wait -n'
  expect 1 '@Q' "echo \"${d}{name@Q}\""
  expect 1 'empty array expanded' "$empty" "cmd \"${d}{args[@]}\""
  expect 1 'empty local array expanded' 'f() {' '  local -a args=()' "  cmd \"${d}{args[*]}\"" '}'
  expect 1 'read -a array expanded' "IFS=, read -r -a names <<< \"${d}1\"" "for n in \"${d}{names[@]}\"; do :; done"
  expect 1 'unquoted empty array' "$empty" "cmd ${d}{args[@]}"
  expect 0 'guarded empty array' "$empty" "cmd ${d}{args[@]+\"${d}{args[@]}\"}"
  expect 0 'empty array length' "$empty" "echo \"${d}{#args[@]}\""
  expect 0 'empty array keys' "$empty" "for i in \"${d}{!args[@]}\"; do :; done"
  expect 0 'literal array' "paths=(a b c)" "cmd \"${d}{paths[@]}\""
  expect 0 'positional parameters' "cmd \"${d}@\""
  expect 0 'indexed array' 'declare -a list' 'local -r x=1' 'readonly y=2'
  expect 0 'a comment' '# mapfile, declare -A and |& in a comment'
  expect 0 'bracket |& in a regex' "grep -E '[^;|&]+' file"
  expect 0 'case ;;' 'case x in' '  a) echo a ;;' 'esac'
  expect 0 'default value' "echo \"${d}{name:-30}\" \"${d}{name: -1}\" \"${d}{name:1:2}\""
  expect 0 'pattern removal' "echo \"${d}{name#,}\" \"${d}{name%^}\""
  expect 0 'arithmetic' "x=${d}((a < 4))"
  expect 0 'grep -v' "grep -v -E 'x' file"
  expect 0 'declared version' 'if ((BASH_VERSINFO[0] < 4)); then' '  echo "needs bash 4" >&2; exit 1' 'fi' 'declare -A seen=()' 'mapfile -t lines < file'
  # A declaring script longer than a pipe buffer, whose check sits at the top.
  local long=('if ((BASH_VERSINFO[0] < 4)); then' '  echo "needs bash 4" >&2; exit 1' 'fi') i
  for ((i = 0; i < 4000; i++)); do
    long+=("echo \"line $i of a long script that declares its bash\"")
  done
  long+=('declare -A seen=()')
  expect 0 'long declared version' "${long[@]}"
  if [[ "$failed" -ne 0 ]]; then
    exit 1
  fi
  echo "bash-compat: self-test OK ($n cases)."
}

case "${1:-}" in
  --self-test) self_test ;;
  '') check_tree ;;
  *)
    echo "usage: $0 [--self-test]" >&2
    exit 2
    ;;
esac
