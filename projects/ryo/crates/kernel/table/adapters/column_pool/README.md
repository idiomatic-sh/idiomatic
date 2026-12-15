# idiomatic-sh-ryo-column-pool

This adapter reuses cleared column buffers between queries and limits retained memory according to each worker’s share of the run.

## Usage example

```rust
use ryo_table::column_pool::interface::ColumnPoolServicePort;
use ryo_table::tables::types::WorkerShare;
let pool = ryo_column_pool::factory::new(instrumentation::Off);
let share = pool.share(WorkerShare(1.into()));
let worker = pool.for_share(&share);
let mut columns = worker.list(2.into());
worker.take(32.into(), 2.into(), &mut columns);
assert_eq!(columns.0.len(), 2);
worker.give(columns);
```
