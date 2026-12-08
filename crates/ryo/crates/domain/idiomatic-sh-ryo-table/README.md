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
