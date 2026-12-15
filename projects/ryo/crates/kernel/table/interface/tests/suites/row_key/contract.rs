//! Public grouping behavior and nested instrumentation.
use ryo_table::{
    row_key::{interface::RowKeyServicePort, types::InlineKey},
    table::{
        interface::TableServicePort as _,
        types::{CellWord, RowNumber},
    },
};
use std::borrow::Borrow as _;

#[test]
fn caller_selected_measurements_reach_the_grouping_service() {
    let recorder = instrumentation::recording::Recorder::default();
    let service = ryo_table::factory::new(
        recorder.clone(),
        ryo_table::row_lookup::types::IndexSpare::default(),
    )
    .row_key();
    check_grouping(&service);
    check_grouping(
        &ryo_table::factory::new(
            instrumentation::Off,
            ryo_table::row_lookup::types::IndexSpare::default(),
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
    let mut order = Vec::new();
    let mut kept = Vec::new();
    let columns = [[3, 2, 3, 3], [4, 4, 4, 9]]
        .into_iter()
        .map(|col| col.into_iter().map(CellWord::from));
    assert_eq!(
        service.first_rows(columns, 4.into(), &mut order, &mut kept),
        3.into()
    );
    assert_eq!(kept, [0, 1, 3].map(RowNumber::from));
}
