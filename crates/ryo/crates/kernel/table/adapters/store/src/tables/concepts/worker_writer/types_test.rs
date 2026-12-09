//! Unit tests for `WorkerWriter`, `WorkerFiller` and `ValidatedFill` type state.

use super::types::{ValidatedFill, WorkerFiller, WorkerWriter};
use crate::column_pool::service::ColumnPoolService;
use crate::tables::concepts::kept_indexes::service::IndexService;
use crate::tables::concepts::population::service::PopulationService;
use crate::tables::concepts::worker_column::service::{ColumnService, new_cache};
use crate::tables::concepts::worker_room::service::RoomService;
use crate::tables::concepts::worker_room::types::WorkerRoom;
use crate::tables::concepts::worker_table::service::TableService;
use crate::tables::concepts::worker_table::types::FilledInner;
use crate::tables::types_test::test_shape;
use instrumentation::Off;
use ryo_table::{CellKind, Count, RowCount};
use std::cell::{OnceCell, RefCell};
use std::rc::Rc;

#[test]
fn writer_filler_and_validated_fill_accessors_hold_state() {
    let shape = test_shape(&[("x", CellKind::Number)]);
    let pool = ColumnPoolService::new(Off);
    let room = Rc::new(WorkerRoom::default());
    let indexes = IndexService::new(Rc::clone(&room), Off);
    let population = PopulationService::new(RoomService::new(room, Off), indexes.clone());
    let tables = TableService::new(pool.clone(), ColumnService::new(Off), population);
    let mut writer = WorkerWriter::from_parts(
        shape.clone(),
        Vec::new(),
        RowCount::from(0),
        pool,
        Off,
        tables.clone(),
    );
    assert_eq!(writer.rows(), RowCount::from(0));
    writer.set_rows(RowCount::from(2));
    writer.set_filled_columns(Count::from(1));
    assert_eq!(writer.filled_columns(), Count::from(1));
    writer.mark_finished();

    let spare = Rc::new(RefCell::new(Vec::new()));
    let mut filler: WorkerFiller<ColumnPoolService<Off>, Off> = WorkerFiller::from_parts(
        shape.clone(),
        Rc::clone(&spare),
        Vec::new(),
        Count::from(1),
        Off,
    );
    let col = filler.pop_available();
    filler.push_submitted(col);
    let parts = filler.into_parts();
    assert_eq!(parts.submitted.len(), 1);

    let validated = ValidatedFill::from_parts(
        Rc::new(FilledInner {
            shape,
            rows: RowCount::from(0),
            columns: vec![Vec::new()],
            word_map: OnceCell::new(),
            cache: new_cache(Count::from(1)),
            indexes: indexes.new_kept(Count::from(1)),
            spare,
        }),
        tables,
    );
    let cloned = validated.clone();
    assert!(Rc::ptr_eq(validated.inner(), cloned.inner()));
}
