# idiomatic-sh-ryo-store

This in-memory implementation of Ryo’s table interfaces stores cells in columns. The caller chooses a column pool, such as `ryo_column_pool::factory::new(Off)`, and supplies the table services. Each worker reuses column buffers across queries to reduce allocation.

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

use ryo_table::column_pool::interface::ColumnPoolServicePort;
use ryo_table::table::interface::TableServicePort;
use ryo_table::row_lookup::types::IndexSpare;

fn record_count(pool: impl ColumnPoolServicePort) {
    let tables = ryo_table::factory::new(Off, IndexSpare::default());
    let stores = ryo_store::factory::new(pool, tables.clone().row_key(), tables.clone().row_lookup(), tables, Off);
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


## Worker isolation

A factory can cross threads. Its worker, local table, borrowed reader, writer, filler and prepared shape remain on their original worker.

```compile_fail,E0277
# use instrumentation::Off;
# use ryo_table::column_pool::interface::ColumnPoolServicePort;
# use ryo_table::table::interface::TableServicePort;
# use ryo_table::tables::interface::TablesServicePort;
# use ryo_table::worker_tables::interface::WorkerTablesServicePort;
# use ryo_table::table_write::interface::TableWriteServicePort;
# use ryo_table::table::schema::Shape;
# use ryo_table::tables::types::WorkerShare;
# fn require_send<T: Send>(_: T) {}
# fn check(pool: impl ColumnPoolServicePort, declaration: &Shape) {
#     let services = ryo_table::factory::new(Off, Default::default());
#     let stores = ryo_store::factory::new(pool, services.clone().row_key(),
#         services.clone().row_lookup(), services, Off);
#     let mut worker = stores.worker(WorkerShare(1.into()));
#     let shape = worker.prepare(declaration);
    require_send(worker);
# }
```

```compile_fail,E0277
# use instrumentation::Off;
# use ryo_table::column_pool::interface::ColumnPoolServicePort;
# use ryo_table::table::interface::TableServicePort;
# use ryo_table::tables::interface::TablesServicePort;
# use ryo_table::worker_tables::interface::WorkerTablesServicePort;
# use ryo_table::table_write::interface::TableWriteServicePort;
# use ryo_table::table::schema::Shape;
# use ryo_table::tables::types::WorkerShare;
# fn require_send<T: Send>(_: T) {}
# fn check(pool: impl ColumnPoolServicePort, declaration: &Shape) {
#     let services = ryo_table::factory::new(Off, Default::default());
#     let stores = ryo_store::factory::new(pool, services.clone().row_key(),
#         services.clone().row_lookup(), services, Off);
#     let mut worker = stores.worker(WorkerShare(1.into()));
#     let shape = worker.prepare(declaration);
    require_send(worker.write(&shape, 1.into()).finish());
# }
```

```compile_fail,E0277
# use instrumentation::Off;
# use ryo_table::column_pool::interface::ColumnPoolServicePort;
# use ryo_table::table::interface::TableServicePort;
# use ryo_table::tables::interface::TablesServicePort;
# use ryo_table::worker_tables::interface::WorkerTablesServicePort;
# use ryo_table::table_write::interface::TableWriteServicePort;
# use ryo_table::table::schema::Shape;
# use ryo_table::tables::types::WorkerShare;
# fn require_send<T: Send>(_: T) {}
# fn check(pool: impl ColumnPoolServicePort, declaration: &Shape) {
#     let services = ryo_table::factory::new(Off, Default::default());
#     let stores = ryo_store::factory::new(pool, services.clone().row_key(),
#         services.clone().row_lookup(), services, Off);
#     let mut worker = stores.worker(WorkerShare(1.into()));
#     let shape = worker.prepare(declaration);
#     let table = worker.write(&shape, 1.into()).finish();
    require_send(worker.read(&table));
# }
```

```compile_fail,E0277
# use instrumentation::Off;
# use ryo_table::column_pool::interface::ColumnPoolServicePort;
# use ryo_table::table::interface::TableServicePort;
# use ryo_table::tables::interface::TablesServicePort;
# use ryo_table::worker_tables::interface::WorkerTablesServicePort;
# use ryo_table::table_write::interface::TableWriteServicePort;
# use ryo_table::table::schema::Shape;
# use ryo_table::tables::types::WorkerShare;
# fn require_send<T: Send>(_: T) {}
# fn check(pool: impl ColumnPoolServicePort, declaration: &Shape) {
#     let services = ryo_table::factory::new(Off, Default::default());
#     let stores = ryo_store::factory::new(pool, services.clone().row_key(),
#         services.clone().row_lookup(), services, Off);
#     let mut worker = stores.worker(WorkerShare(1.into()));
#     let shape = worker.prepare(declaration);
    require_send(worker.write(&shape, 1.into()));
# }
```

```compile_fail,E0277
# use instrumentation::Off;
# use ryo_table::column_pool::interface::ColumnPoolServicePort;
# use ryo_table::table::interface::TableServicePort;
# use ryo_table::tables::interface::TablesServicePort;
# use ryo_table::worker_tables::interface::WorkerTablesServicePort;
# use ryo_table::table_write::interface::TableWriteServicePort;
# use ryo_table::table::schema::Shape;
# use ryo_table::tables::types::WorkerShare;
# fn require_send<T: Send>(_: T) {}
# fn check(pool: impl ColumnPoolServicePort, declaration: &Shape) {
#     let services = ryo_table::factory::new(Off, Default::default());
#     let stores = ryo_store::factory::new(pool, services.clone().row_key(),
#         services.clone().row_lookup(), services, Off);
#     let mut worker = stores.worker(WorkerShare(1.into()));
#     let shape = worker.prepare(declaration);
    require_send(worker.write_filled(&shape));
# }
```

```compile_fail,E0277
# use instrumentation::Off;
# use ryo_table::column_pool::interface::ColumnPoolServicePort;
# use ryo_table::table::interface::TableServicePort;
# use ryo_table::tables::interface::TablesServicePort;
# use ryo_table::worker_tables::interface::WorkerTablesServicePort;
# use ryo_table::table_write::interface::TableWriteServicePort;
# use ryo_table::table::schema::Shape;
# use ryo_table::tables::types::WorkerShare;
# fn require_send<T: Send>(_: T) {}
# fn check(pool: impl ColumnPoolServicePort, declaration: &Shape) {
#     let services = ryo_table::factory::new(Off, Default::default());
#     let stores = ryo_store::factory::new(pool, services.clone().row_key(),
#         services.clone().row_lookup(), services, Off);
#     let mut worker = stores.worker(WorkerShare(1.into()));
#     let shape = worker.prepare(declaration);
    require_send(shape);
# }
```

```compile_fail,E0609
# use instrumentation::Off;
# use ryo_table::column_pool::interface::ColumnPoolServicePort;
# use ryo_table::table::interface::TableServicePort;
# use ryo_table::tables::interface::TablesServicePort;
# use ryo_table::worker_tables::interface::WorkerTablesServicePort;
# use ryo_table::table_write::interface::TableWriteServicePort;
# use ryo_table::table::schema::Shape;
# use ryo_table::tables::types::WorkerShare;
# fn require_send<T: Send>(_: T) {}
# fn check(pool: impl ColumnPoolServicePort, declaration: &Shape) {
#     let services = ryo_table::factory::new(Off, Default::default());
#     let stores = ryo_store::factory::new(pool, services.clone().row_key(),
#         services.clone().row_lookup(), services, Off);
#     let mut worker = stores.worker(WorkerShare(1.into()));
#     let shape = worker.prepare(declaration);
#     let table = worker.write(&shape, 1.into()).finish();
    let _ = table.inner;
# }
```
