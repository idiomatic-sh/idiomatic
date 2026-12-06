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

## Benchmarks

Run `cargo bench -p idiomatic-sh-ryo-table --bench performance` for elapsed time at 256 and 1,024 elements. The paired report covers shape and word-map operations in `benches/table/`, key operations in `benches/row_key/`, and column indexes in `benches/row_lookup/`.

Run `cargo test -p idiomatic-sh-ryo-table --test row_key_heap -- --nocapture` to measure allocation count and bytes while constructing one retained key at the four-cell inline limit and just beyond it at five cells.
