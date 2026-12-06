# idiomatic-sh-ryo-table

What a table is, in logical words only: its columns, their kinds, its rows, its cells.

## Domains

### row_key

A row key holds short rows inline and supports lookup by a borrowed word slice.

### row_lookup

A column index lends each key's row ordinals in source order and returns its buffers to the worker for reuse.

### store_factory

A store factory opens the job's store on each worker.

### table

Readers, cursors, writers and fillers use shared shapes, logical cell words, row keys and word translations.

## Check a table change

From `crates/ryo`, the following commands build only the table package and its dependencies.

```sh
cargo test --locked -p idiomatic-sh-ryo-table
cargo bench --locked -p idiomatic-sh-ryo-table --bench performance -- --list
cargo bench --locked -p idiomatic-sh-ryo-table --bench performance -- --case table.row_lookup.build --samples 9
cargo bench --locked -p idiomatic-sh-ryo-table --bench performance
```

The default bench runs four independently verified Django replays and the nine existing Divan N/4N growth cases. Each allocation test runs DHAT in an isolated child process. Use `cargo test -p idiomatic-sh-ryo-table --test allocations -- allocation_at_the_inline_boundary --nocapture` to see the inline-key allocation counts and bytes.

The real fixture comes from the pinned Ruff request for Django's `django/db/models/query.py`. It records one 1,043-row index, all seven subsequent lookups before release, 32 row-key constructions and 32 schema lookups. Each sample restores the original inputs and validates the result after measurement. `table.row_lookup.build` requires one balanced production point with 1,043 rows in and out. Point-free probes are timed as one sequence. The runner reports wall and thread CPU for each replay. Whole-engine collectors and full-project release gates require the joined executable. [Capture manifest](tests/fixtures/row_lookup/django-index/case.toml) · [Reference reproduction and paired measurements](../../../design/contracts/domain/table/replay.md)
