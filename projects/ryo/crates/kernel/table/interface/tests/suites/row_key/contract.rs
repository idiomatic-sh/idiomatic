//! Public grouping behavior and nested instrumentation.
use instrumentation::Off;
use instrumentation::recording::Recorder;
use ryo_table::row_key::interface::RowKeyServicePort;
use ryo_table::row_key::types::InlineKey;
use ryo_table::row_lookup::types::IndexSpare;
use ryo_table::table::interface::TableServicePort as _;
use ryo_table::table::types::{CellWord, RowNumber};
use std::borrow::Borrow as _;

#[test]
fn caller_selected_measurements_reach_the_grouping_service() {
    let recorder = Recorder::default();
    let service = ryo_table::factory::new(
        Off,
        ryo_table::row_key::factory::new(recorder.clone()),
        ryo_table::row_lookup::factory::new(Off, IndexSpare::default()),
    )
    .row_key();
    check_grouping(&service);
    check_grouping(
        &ryo_table::factory::new(
            Off,
            ryo_table::row_key::factory::new(Off),
            ryo_table::row_lookup::factory::new(Off, IndexSpare::default()),
        )
        .row_key(),
    );
    let recording = recorder.snapshot().expect("closed measurements");
    assert_eq!(
        recording.threads[&std::thread::current().id()].points["table.row_key.first_rows"].calls,
        1
    );
}

#[test]
fn borrowed_key_survives_source_reuse() {
    let mut cells = [3, 1, 7, 11, 5].map(CellWord::from);
    let key = InlineKey::from(cells.as_slice());
    cells.fill(0.into());
    let borrowed: &[CellWord] = key.borrow();
    assert_eq!(borrowed, [3, 1, 7, 11, 5].map(CellWord::from));
}

fn check_grouping(service: &impl RowKeyServicePort) {
    let mut order = ryo_table::table::types::RowBuffer::default();
    let mut kept = ryo_table::table::types::RowBuffer::default();
    let columns = [[3, 2, 3, 3], [4, 4, 4, 9]]
        .into_iter()
        .map(|col| col.into_iter().map(CellWord::from));
    assert_eq!(
        service.first_rows(columns, 4.into(), &mut order, &mut kept),
        3.into()
    );
    assert_eq!(kept, [0, 1, 3].map(RowNumber::from));
}
