# idiomatic-sh-ryo-store

This in-memory implementation of Ryo’s table interfaces stores cells in columns. Each worker reuses column buffers across queries to reduce allocation.

## Usage example

```rust
use instrumentation::Off;
use ryo_store::{ColumnPoolService, Stores};
use ryo_table::{
    CellKind, CellWord, Shape, ShapeColumn, StoreFactory, StoredRead, TableWrite, Tables,
    WorkerShare,
};

let stores = Stores::new(ColumnPoolService::new(Off), Off);
let mut store = stores.worker(WorkerShare(1.into()));
let shape = Shape::from(vec![ShapeColumn {
    name: "count".to_owned().into(),
    kind: CellKind::Number,
}]);
let prepared = store.prepare(&shape);
let mut writer = store.write(&prepared, 1.into());
let count = CellWord::from(42_u64);
writer.row(&[count]);
let table = writer.finish();
assert_eq!(store.read(&table).cell(0.into(), 0.into()), count);
store.release(table);
```
