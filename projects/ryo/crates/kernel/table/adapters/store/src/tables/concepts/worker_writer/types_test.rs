//! Unit tests for `WorkerWriter`, `WorkerFiller` and `ValidatedFill` type state.

use super::types::{ValidatedFill, WorkerFiller, WorkerWriter};
use crate::column_pool::service::ColumnPoolService;
use crate::tables::concepts::kept_indexes::interface::Indexes as _;
use crate::tables::concepts::worker_column::types::ColumnCache;
use crate::tables::concepts::worker_table::interface::TableHandles as _;
use crate::tables::concepts::worker_table::types::FilledInner;
use crate::tables::types_test::test_shape;
use instrumentation::Off;
use ryo_table::{CellKind, Count, RowCount, TableFill as _, TableWrite as _};
use std::cell::OnceCell;
use std::rc::Rc;

#[test]
fn writer_filler_and_validated_fill_accessors_hold_state() {
    let shape = test_shape(&[("x", CellKind::Number)]);
    let pool = ColumnPoolService::new(Off);
    let context = ryo_table::StoreFactory::worker(
        &crate::Stores::new(pool, Off),
        ryo_table::WorkerShare(Count::from(1)),
    )
    .parts
    .context;
    let mut writer: crate::WorkerWriter<ColumnPoolService<Off>, Off> = WorkerWriter::from_parts(
        shape.clone(),
        Vec::new(),
        RowCount::from(0),
        Rc::clone(&context),
    );
    assert_eq!(writer.rows, RowCount::from(0));
    writer.row(&[1.into()]);
    writer.row(&[2.into()]);
    assert_eq!(writer.rows, RowCount::from(2));

    assert_eq!(writer.filled_columns, Count::from(1));
    drop(writer.finish());

    let mut filler: crate::WorkerFiller<ColumnPoolService<Off>, Off> = WorkerFiller::from_parts(
        shape.clone(),
        Vec::new(),
        Count::from(1),
        Rc::clone(&context),
    );
    let col = filler.take();
    ryo_table::TableFill::column(&mut filler, col);
    assert_eq!(filler.submitted.len(), 1);

    let validated: crate::ValidatedFill<ColumnPoolService<Off>, Off> = ValidatedFill::from_parts(
        Rc::new(FilledInner {
            shape,
            rows: RowCount::from(0),
            columns: vec![Vec::new()],
            word_map: OnceCell::new(),
            cache: ColumnCache::with_width(Count::from(1)),
            indexes: context.indexes().new_kept(Count::from(1)),
        }),
        context,
    );
    let cloned = validated.clone();
    assert!(Rc::ptr_eq(&validated.inner, &cloned.inner));
}
