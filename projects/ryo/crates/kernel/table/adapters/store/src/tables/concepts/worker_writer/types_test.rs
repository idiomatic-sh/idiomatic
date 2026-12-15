//! Unit tests for `WorkerWriter`, `FillWriter` and `ValidatedFill` type state.

use super::service::FillWriter;
use super::service::WorkerWriter;
use super::types::ValidatedFill;
use crate::tables::concepts::worker_column::types::ColumnCache;
use crate::tables::concepts::worker_room::types::WorkerRoom;
use crate::tables::concepts::worker_table::types::FilledInner;
use crate::tables::types_test::test_shape;
use instrumentation::Off;
use ryo_table::table::types::CellKind;
use ryo_table::table::types::Count;
use ryo_table::table::types::RowCount;
use std::cell::OnceCell;
use std::rc::Rc;

#[test]
fn writer_filler_and_validated_fill_accessors_hold_state() {
    let shape = test_shape(&[("x", CellKind::Number)]);
    let pool = crate::tables::types_test::pool::new(Off);
    let room = Rc::new(WorkerRoom::default());
    let context = crate::tables::types_test::context(pool, room);
    let mut writer = WorkerWriter::from_parts(
        shape.clone(),
        Vec::new(),
        RowCount::from(0),
        Rc::clone(&context),
    );
    assert_eq!(writer.rows, RowCount::from(0));
    writer.rows = RowCount::from(2);
    writer.filled_columns = Count::from(1);
    assert_eq!(writer.filled_columns, Count::from(1));
    writer.state = super::types::WriteState::Finished;

    let mut filler = FillWriter::from_parts(
        shape.clone(),
        Vec::new(),
        Count::from(1),
        Rc::clone(&context),
    );
    let col = ryo_table::table_fill::interface::TableFillServicePort::take(&mut filler);
    ryo_table::table_fill::interface::TableFillServicePort::column(&mut filler, col);
    assert_eq!(filler.submitted.len(), 1);

    let validated = ValidatedFill::from_parts(
        Rc::new(FilledInner {
            shape,
            rows: RowCount::from(0),
            columns: vec![Vec::new()],
            word_map: OnceCell::new(),
            cache: ColumnCache::from(Count::from(1)),
            indexes: context.indexes().new_kept(Count::from(1)),
        }),
        context,
    );
    let cloned = validated.clone();
    assert!(Rc::ptr_eq(&validated.inner, &cloned.inner));
}

use crate::tables::concepts::kept_indexes::interface::KeptIndexesServicePort as _;
use crate::tables::concepts::worker_table::interface::WorkerTableServicePort as _;
