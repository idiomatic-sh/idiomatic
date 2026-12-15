# idiomatic-sh-ryo-tree

This crate stores the syntax tree of a parsed file and indexes its source locations. Workers can traverse the tree and turn byte offsets into line and column numbers for diagnostics.

## Usage example

```rust
use ryo_table::{row_lookup::types::IndexSpare,table::interface::TableServicePort as _};
use ryo_tree::{locate::{interface::LocateServicePort as _,types::Place},tree_write::interface::TreeWriteServicePort as _};

let lookup = ryo_table::factory::new(instrumentation::Off, IndexSpare::default()).row_lookup();
let workers = ryo_tree::factory::new(instrumentation::Off, lookup);
let mut locator = workers.locate();
let source = b"first\nsecond";
let place = locator.place_of(source.as_slice().into(), 6.into());
assert_eq!(
    place,
    Place::At {
        line: 2.into(),
        column: 1.into()
    }
);
```
