# idiomatic-sh-ryo-table

What a table is, in logical words only: its columns, their kinds, its rows, its cells.

## Domains

### column_index

A column index lends each key's row ordinals in source order and returns its buffers to the worker for reuse.

### inline_key

A row key holds up to four words inline and supports lookup by a borrowed word slice.

### store_factory

A store factory opens the job's store on each worker.

### tables

Readers, cursors, writers and fillers operate on tables using shared shapes and logical column and row numbers.
