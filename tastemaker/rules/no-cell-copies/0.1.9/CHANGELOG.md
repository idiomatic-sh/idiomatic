## 0.1.9

Unify paired test table store builders to `tests/support/tables/factory.rs`.

## 0.1.8

Parameterize table write, fill, columns, tables, and worker-tables port paths (`write-ports`, `fill-ports`, `columns-ports`, `tables-ports`, `worker-tables-ports`) and derive registered test-store types and impls structurally without hardcoding `ryo_*` paths or `TestWriter`/`TestReader`/`Store` names.

## 0.1.7

Identify the language table fill service by its public port path while keeping owned columns confined to registered test sinks.

## 0.1.6

Resolve qualified fill calls and require the actual lent column at handoff.

## 0.1.5

Resolve table projections and registered test stores against the canonical reader, writer, worker and factory contracts. Reject a same-named factory from another package.

## 0.1.4

- Replace RyoQL `in [...]` list membership with `glob_any` for published tm 0.1.4 compatibility.

# no-cell-copies 0.1.3

Also recognize test-only `TableFill` sink implementations (`TableFill` or `*::TableFill`) in registered `test-table-stores` crates' test-support files (`tests/support.rs`, `tests/support/**`, `src/fixtures/**`), exempting only each sink's `impl TableFill for <S>`, its owning struct `<S>`, and its inherent `impl <S>` blocks inside that file.

# no-cell-copies 0.1.2

Identify the concrete test store by its registered package, reader and writer associations, publication method and factory. Other callers still borrow cells.
