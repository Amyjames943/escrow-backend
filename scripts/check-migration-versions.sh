#!/usr/bin/env bash
# Fails when two sqlx migrations share a numeric version prefix, and reports gaps.
# Usage: scripts/check-migration-versions.sh [migrations-dir]
#
# sqlx keys migrations by the leading digits of the filename. Duplicates can hide a file or
# fail at runtime instead of in review. If this reports a duplicate, renumber the later file
# to the next free version (see crates/escrow-db/migrations/README.md).
set -euo pipefail

dir="${1:-crates/escrow-db/migrations}"
if [[ ! -d "$dir" ]]; then
  echo "error: migrations directory not found: $dir" >&2
  exit 1
fi

# Collect "version filename" lines for *.sql files (version is the leading digits).
mapfile -t entries < <(
  find "$dir" -maxdepth 1 -type f -name '*.sql' -printf '%f\n' \
    | sed -nE 's/^([0-9]+)_.*\.sql$/\1 &/p' \
    | sort -n
)

if [[ ${#entries[@]} -eq 0 ]]; then
  echo "error: no *.sql migrations in $dir" >&2
  exit 1
fi

dup=0
gap=0
prev=0
declare -A seen

echo "Migrations in $dir:"
for entry in "${entries[@]}"; do
  raw="${entry%% *}"
  name="${entry#* }"
  ver=$((10#$raw))
  if [[ -n "${seen[$ver]:-}" ]]; then
    echo "  DUPLICATE version $ver: $name (also ${seen[$ver]})" >&2
    echo "    → renumber one of them to the next free version. Example:" >&2
    echo "      git mv \"$name\" \"$(printf '%04d' $((ver + 1)))_${name#*_}\"" >&2
    echo "    → pick a version no other file uses (see ls), then run scripts/repair-migration-versions.sql on existing databases." >&2
    dup=1
  else
    seen[$ver]="$name"
  fi
  if (( prev != 0 && ver > prev + 1 )); then
    echo "  gap: version(s) $((prev + 1))-$((ver - 1)) unused (between ${seen[$prev]:-?} and $name)"
    gap=1
  fi
  echo "  $ver  $name"
  prev=$ver
done

if (( dup )); then
  echo >&2
  echo "FAIL: duplicate migration version(s). sqlx identifies migrations by this number." >&2
  echo "Renumber the later file to the next unused version (crates/escrow-db/migrations/README.md)." >&2
  exit 1
fi

if (( gap )); then
  echo "note: gaps are not fatal, but prefer contiguous versions so merges stay obvious."
fi

echo "ok: ${#entries[@]} migration(s), no duplicate versions"
