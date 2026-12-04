#!/usr/bin/env bash
# Frees the build folder: what `target/` holds that no build has used for N days (default 7). A dry run by default: it prints what it would remove and how much; `--yes` removes it.
#
#   scripts/tidy.sh                 what would go, by kind, with the sizes
#   scripts/tidy.sh --days 3        the age is a build or a test run not having read or written it for 3 days (access and modification time both)
#   scripts/tidy.sh -v              and every path that would go
#   scripts/tidy.sh --yes           remove it
#
# What goes (a path under this worktree's `target/` only, never anything else, never a symlinked `target`):
#   - a whole folder of `target/` (a profile, a target triple, `clippy`, `mac`, `tmp`) with nothing used in the window
#   - in the profiles that stay: `incremental/*` folders, and the units cargo made of a crate (`.fingerprint/X`, `build/X`, with the `deps/*-<hash>*` files of the same hash) with
#     nothing used in the window, then the `deps/*` files that were neither read nor written in it
# All of it is rebuilt by the next build (a missing output makes cargo's fingerprint stale: nothing is left half-fresh), so the cost of tidying is a longer next build, never a wrong one.
# Never while cargo uses the folder: every `.cargo-lock` under `target/` must be free (`flock`, else `lsof`; with neither the script refuses); `--yes` checks again right before it removes.
# On a filesystem mounted `noatime` the age is the modification time alone, and a dependency built long ago looks unused: the script says so; `--days` is then the knob.
set -u
cd "$(dirname "${BASH_SOURCE[0]}")/.." || exit 2
days=7 yes=0 verbose=0
while [ $# -gt 0 ]; do
  case "$1" in
    -h | --help) sed -n '2,/^set -u/p' "$0" | sed '$d' | sed 's/^# \{0,1\}//'; exit 0 ;;
    --yes) yes=1 ;;
    -v | --verbose) verbose=1 ;;
    --days) days=${2:?--days N}; shift ;;
    *) echo "tidy: unknown argument $1 (scripts/tidy.sh --help)" >&2; exit 2 ;;
  esac
  shift
done
case "$days" in '' | *[!0-9]*) echo "tidy: --days is a whole number" >&2; exit 2 ;; esac
[ -d target ] && [ ! -L target ] || { echo "tidy: no target/ folder here (or it is a symlink: not touched)"; exit 0; }
win=$((days * 1440))
work=$(mktemp -d /var/tmp/rundr-tidy.XXXXXX) || exit 2
trap 'rm -rf "$work"' EXIT
: >"$work/profile"; : >"$work/incr"; : >"$work/unit"; : >"$work/deps"
# fresh <dir>: some file in it was read or written inside the window
fresh() { [ -n "$(find "$1" \( -type f -o -type l \) \( -mmin -"$win" -o -amin -"$win" \) -print -quit 2>/dev/null)" ]; }

# in_use: prints each `.cargo-lock` under target/ that a cargo process holds (or that cannot be told)
in_use() {
  local f
  find target -maxdepth 3 -name .cargo-lock -type f 2>/dev/null | while read -r f; do
    if command -v flock >/dev/null 2>&1; then
      flock -n "$f" true 2>/dev/null || echo "$f"
    elif command -v lsof >/dev/null 2>&1; then
      [ -z "$(lsof -t "$f" 2>/dev/null)" ] || echo "$f"
    else
      echo "$f (neither flock nor lsof to tell)"
    fi
  done
}

atime_kept() {
  command -v findmnt >/dev/null 2>&1 || return 0
  case ",$(findmnt -n -o OPTIONS -T target 2>/dev/null)," in *,noatime,*) return 1 ;; esac
  return 0
}

# ---- what goes -----------------------------------------------------------------------------------------------------------------------------
for d in target/*/; do
  d=${d%/}
  [ -d "$d" ] && [ ! -L "$d" ] || continue
  fresh "$d" || echo "$d" >>"$work/profile"
done

while read -r fp; do
  p=${fp%/.fingerprint}
  grep -qxF "$p" "$work/profile" && continue
  case "$p" in target/*) ;; *) continue ;; esac
  grep -q "^${p%/*}\$" "$work/profile" 2>/dev/null && continue
  for d in "$p"/incremental/*/; do
    d=${d%/}
    [ -d "$d" ] || continue
    fresh "$d" || echo "$d" >>"$work/incr"
  done
  names=$(for d in "$p"/.fingerprint/*/ "$p"/build/*/; do [ -d "$d" ] && { d=${d%/}; echo "${d##*/}"; }; done | sort -u)
  for n in $names; do
    stale=1
    for d in "$p/.fingerprint/$n" "$p/build/$n"; do
      if [ -d "$d" ] && fresh "$d"; then stale=0; break; fi
    done
    [ "$stale" = 1 ] || continue
    for d in "$p/.fingerprint/$n" "$p/build/$n"; do [ -d "$d" ] && echo "$d" >>"$work/unit"; done
    hash=${n##*-}
    case "$hash" in
      [0-9a-f][0-9a-f][0-9a-f][0-9a-f][0-9a-f][0-9a-f][0-9a-f][0-9a-f][0-9a-f][0-9a-f][0-9a-f][0-9a-f][0-9a-f][0-9a-f][0-9a-f][0-9a-f])
        for f in "$p"/deps/*-"$hash"*; do [ -e "$f" ] && echo "$f" >>"$work/deps"; done ;;
    esac
  done
  [ -d "$p/deps" ] && find "$p/deps" -maxdepth 1 -mindepth 1 -type f -mmin +"$win" -amin +"$win" 2>/dev/null >>"$work/deps"
done < <(find target -maxdepth 3 -mindepth 2 -type d -name .fingerprint 2>/dev/null | sort)

sort -u -o "$work/deps" "$work/deps"
for k in profile incr unit deps; do sort -u -o "$work/$k" "$work/$k"; done

# ---- the report -----------------------------------------------------------------------------------------------------------------------------
kb() { # list file -> kilobytes on disk (hard links once)
  [ -s "$1" ] || { echo 0; return; }
  tr '\n' '\0' <"$1" | xargs -0 du -sk 2>/dev/null | awk '{s += $1} END {print s + 0}'
}
human() { awk -v k="$1" 'BEGIN { split("KiB MiB GiB TiB", u, " "); i = 1; while (k >= 1024 && i < 4) { k /= 1024; i++ } printf "%.1f %s", k, u[i] }'; }

total=$(du -sk target 2>/dev/null | awk '{print $1}')
echo "tidy: target/ is $(human "${total:-0}"); the window is $days day(s) (a build that has not read or written an artefact since)"
atime_kept || echo "tidy: note: this filesystem is mounted noatime, so the age is the modification time alone and a dependency built long ago counts as unused"
sum=0
for row in "profile|whole folders of target/" "incr|incremental folders" "unit|fingerprint and build folders of crates" "deps|files in deps/"; do
  k=${row%%|*} label=${row#*|}
  n=$(grep -c . "$work/$k" || true)
  s=$(kb "$work/$k")
  sum=$((sum + s))
  printf '  %-42s %6s   %s\n' "$label" "$n" "$(human "$s")"
  [ "$verbose" = 0 ] || sed 's/^/      /' "$work/$k"
done
echo "tidy: $(human "$sum") would go (hard links and folders counted once per list; the real gain can differ a little)"

busy=$(in_use)
if [ -n "$busy" ]; then
  echo "tidy: cargo is using this target folder (a held lock):" >&2
  printf '  %s\n' "$busy" >&2
  [ "$yes" = 0 ] || { echo "tidy: nothing removed; try again when it is done" >&2; exit 3; }
fi
if [ "$yes" = 0 ]; then
  echo "tidy: dry run; nothing removed. scripts/tidy.sh --yes removes it"
  exit 0
fi
[ "$sum" -gt 0 ] || { echo "tidy: nothing to remove"; exit 0; }

# Only a path under target/ is removed, by an explicit check on each.
removed=0
for k in profile incr unit deps; do
  while read -r path; do
    case "$path" in target/*) ;; *) echo "tidy: refusing $path (outside target/)" >&2; continue ;; esac
    case "$path" in *..*) echo "tidy: refusing $path" >&2; continue ;; esac
    rm -rf -- "$path" && removed=$((removed + 1))
  done <"$work/$k"
done
after=$(du -sk target 2>/dev/null | awk '{print $1}')
echo "tidy: removed $removed paths; target/ is $(human "${after:-0}") (was $(human "${total:-0}"))"
