# Migrations

sqlx identifies each migration by the **numeric prefix** of its filename (`0007_untracked_funded_events.sql` → version `7`). Two files that share a prefix conflict at runtime: one of them can be skipped or fail to apply.

## Choosing a version

1. List the directory and take the next free integer after the highest existing prefix.
2. Never reuse, skip ahead over, or share a number with another file.
3. Name the file `NNNN_short_snake_case_description.sql` (four digits, zero-padded).
4. If two branches both add `NNNN_*`, renumber the later one before merge — do not resolve the filename conflict in git and leave duplicate prefixes on disk.

`scripts/check-migration-versions.sh` fails CI when a prefix is used twice (and reports gaps).

## After renumbering an already-applied migration

Existing databases record the old version in `_sqlx_migrations`. Run `scripts/repair-migration-versions.sql` before the next `escrowd migrate` so the renamed file is not applied a second time. The renamed SQL is written to be idempotent as a second line of defence.
