# idiomatic-sh-ryo-store

Ryo’s in-memory table store reuses column buffers across queries. Pass a worker constructor and a packed reader constructor to the crate factory. Build each worker’s room, pool and storage services on the worker thread as shown in the [test and replay factory](tests/support/store/factory.rs).

## Usage example

```rust
use instrumentation::Off;

use ryo_table::table::types::CellKind;
use ryo_table::table::types::CellWord;
use ryo_table::table::schema::Shape;
use ryo_table::table::types::ShapeColumn;
use ryo_table::tables::interface::TablesServicePort;
use ryo_table::stored_read::interface::StoredReadServicePort;
use ryo_table::table_write::interface::TableWriteServicePort;
use ryo_table::worker_tables::interface::WorkerTablesServicePort;
use ryo_table::tables::types::WorkerShare;

fn record_count<S, F, R, V>(open: F, inspect: R)
where
    S: WorkerTablesServicePort,
    F: Fn(WorkerShare) -> S + Clone + Send + Sync,
    R: Fn(&S::Packed) -> V + Clone + Send + Sync,
    V: StoredReadServicePort + 'static,
{
    let stores = ryo_store::factory::new(open, inspect, Off);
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
}
```
