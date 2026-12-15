# idiomatic-sh-ryo-table

Ryo uses these contracts to read, write and transfer tables across workers. The table factory binds the caller’s instruments and posting storage so each worker can group rows, index columns and translate file-local words.

## Usage example

```rust
use instrumentation::Off;
use ryo_table::row_lookup::{interface::RowLookupServicePort, types::{IndexKey, IndexSpare}};
use ryo_table::table::{interface::TableServicePort, types::RowNumber};

let table = ryo_table::factory::new(Off, IndexSpare::default());
let mut lookup = table.row_lookup();
let index = lookup.build([7, 3, 7, 5, 7].map(IndexKey::from).into_iter());
assert_eq!(lookup.get(&index, 7.into()).0, [0, 2, 4].map(RowNumber::from));
assert!(lookup.get(&index, 9.into()).0.is_empty());
```
