//! Exercises crossing behavior through the table ports.
use crate::support::tables::builder::*;
use crate::support::tables::fake::CountingStore;
use ryo_table::{
    answer_write::interface::AnswerWriteServicePort as _,
    column_read::interface::ColumnReadServicePort as _,
    stored_read::interface::StoredReadServicePort as _, table::types::AnswerLocation,
    table::types::CellKind, table::types::ColumnNumber, table::types::RowNumber,
    table_columns::interface::TableColumnsServicePort as _,
    worker_tables::interface::WorkerTablesServicePort as _,
};

#[test]
fn answers_read_as_the_located_table() {
    fn sendable<T>(_: &T)
    where
        T: Send + Sync + 'static,
    {
    }
    let mut store = CountingStore::default();
    let kinds = [
        CellKind::Node,
        CellKind::Symbol,
        CellKind::File,
        CellKind::Span,
        CellKind::Number,
        CellKind::Flag,
    ];
    let schema = shape(&kinds);
    let mut writer = store.write_answers(&schema, 3.into());
    let original_boxes = [(17, 3), (8, 29), (0, 0)].map(|(line, column)| {
        let words = numbers(&[1, 2, 3, 4, 5, 1]).into_boxed_slice();
        let address = words.as_ptr();
        writer.answer(
            words,
            AnswerLocation {
                line: line.into(),
                column: column.into(),
            },
        );
        address
    });
    let answers = writer.finish();
    sendable(&answers);
    assert!(
        answers
            .data
            .iter()
            .zip(original_boxes)
            .all(|((words, _), original)| words.as_ptr() == original)
    );
    assert_rows(
        &answers,
        &[
            &[1, 2, 3, 4, 5, 1, 17, 3],
            &[1, 2, 3, 4, 5, 1, 8, 29],
            &[1, 2, 3, 4, 5, 1, 0, 0],
        ],
    );
    for (index, key) in kinds.into_iter().chain([CellKind::Number; 2]).enumerate() {
        assert_eq!(
            answers.kind(ord(index).into()),
            key,
            "kind at logical ordinal"
        );
    }
}

#[test]
fn crossings_count_each_call_once() {
    let mut store = CountingStore::default();
    let schema = shape(&[CellKind::Number]);
    let raw = fill(&mut store, &schema, &[numbers(&[7])]).expect("valid fill");
    let owned = written(&mut store, &schema, 1);
    let fact = store.read(&raw);
    let normal = store.read(&owned);
    let column = 0.into();
    let row = 0.into();
    let before = store.snapshot();
    assert_eq!(fact.cell(row, column), 7.into(), "fact scalar");
    for _ in 0_i32..2_i32 {
        assert_eq!(fact.column(column).at(row), 7.into(), "fact cursor");
    }
    for _ in 0_i32..3_i32 {
        assert_eq!(normal.cell(row, column), 0.into(), "owned scalar");
    }
    for _ in 0_i32..4_i32 {
        assert_eq!(normal.column(column).at(row), 0.into(), "owned cursor");
    }
    let after = store.snapshot();
    let deltas: [usize; 6] = std::array::from_fn(|index| after[index] - before[index]);
    assert_eq!(
        deltas,
        [1, 2, 3, 4, 0, 0],
        "reads and independent set counters"
    );
    let [fact_cell, fact_at, owned_cell, owned_at, _, _] = deltas;
    assert_eq!(
        (fact_cell + owned_cell, fact_at + owned_at),
        (4, 6),
        "totals"
    );
}

#[test]
fn file_columns_match_owned_cells_in_the_executor_namespace() {
    let mut store = CountingStore::default();
    let schema = shape(&[CellKind::Node, CellKind::Symbol]);
    let fact = fill(
        &mut store,
        &schema,
        &[
            numbers(&[(3_u64 << 32_i32) | 5, u64::MAX]),
            numbers(&[3, u64::from(u32::MAX)]),
        ],
    )
    .expect("valid fact");
    store.bind_words(&fact, dictionary());
    let owned = rows(&mut store, &schema, &[&[5, 77], &[u64::MAX, 999]]);
    let fact = store.bound(&fact);
    let first = store.read(&owned);
    let second = store.read(&fact);
    for row in [0, 1].map(RowNumber::from) {
        for column in [0, 1].map(ColumnNumber::from) {
            assert_eq!(
                first.cell(row, column),
                second.cell(row, column),
                "scalar equivalence"
            );
            assert_eq!(
                first.column(column).at(row),
                second.column(column).at(row),
                "cursor equivalence"
            );
        }
    }
}
