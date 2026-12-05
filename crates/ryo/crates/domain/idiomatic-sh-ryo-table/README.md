# idiomatic-sh-ryo-table

What a table is, in logical words only: its columns, their kinds, its rows, its cells.

## Usage

Prepare a lookup once from the step's shape and pass the resulting column number to a table reader.

```rust
use ryo_table::{CellKind, ColumnNumber, NameText, Shape, ShapeColumn};

let shape = Shape::from(vec![ShapeColumn {
    name: "path".to_owned().into(),
    kind: CellKind::File,
}]);
assert_eq!(shape.column_number(NameText::from("path")), Ok(ColumnNumber::from(0)));
```

## Domains

### column_index

A column index lends each key's row ordinals in source order and returns its buffers to the worker for reuse.

### inline_key

A row key holds up to four words inline and supports lookup by a borrowed word slice.

### store_factory

A store factory opens the job's store on each worker.

### tables

Readers, cursors, writers and fillers operate on tables using shared shapes and logical column and row numbers.
