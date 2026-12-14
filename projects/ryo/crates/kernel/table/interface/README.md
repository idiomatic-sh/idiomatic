# idiomatic-sh-ryo-table

This crate defines table shapes, row keys and the reader and writer interfaces that let Ryo operators work with different storage implementations.

## Usage example

```rust
use ryo_table::{CellWord, row_key::service::from_cells};
use std::collections::HashSet;

let cells = [CellWord::from(3_u64), CellWord::from(7_u64)];
let mut seen = HashSet::new();
seen.insert(from_cells(&cells));
assert!(seen.contains(cells.as_slice()));
```
