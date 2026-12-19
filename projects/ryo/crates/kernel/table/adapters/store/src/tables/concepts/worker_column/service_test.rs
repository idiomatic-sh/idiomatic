//! Unit tests for `worker_column` lent translation and `ColumnReadServicePort`.
use super::interface::WorkerColumnServicePort;
use super::service::WorkerColumnService;
use super::types::NodeWord;
use super::types::WordTranslation;
use crate::tables::constants::NULL_WORD;
use crate::tables::types_test;
use instrumentation::Off;
use ryo_table::column_read::interface::ColumnReadServicePort as _;
use ryo_table::table::schema::ColumnNumber;
use ryo_table::table::types::{CellKind, CellWord, Count, RowNumber};

#[test]
fn translate_node_strips_high_half_and_keeps_null() {
    let packed = types_test::test_node(7, 42);
    assert_eq!(CellWord::from(NodeWord(packed)), CellWord::from(42_u64));
    assert_eq!(CellWord::from(NodeWord(NULL_WORD)), NULL_WORD);
}

#[test]
fn lent_column_installs_cache_at_threshold() {
    check(&super::factory::new(Off));
}

fn check(columns: &impl WorkerColumnServicePort) {
    let cache = columns.new_cache(Count::from(1));
    let slice: Vec<CellWord> = (0_u64..8)
        .map(|row| types_test::test_node(3, row))
        .collect();
    assert_eq!(
        columns
            .lent_column(
                &cache,
                0.into(),
                &slice,
                CellKind::Number,
                WordTranslation::Original
            )
            .at(3.into()),
        types_test::test_node(3, 3)
    );
    assert_eq!(
        columns
            .lent_column(
                &cache,
                0.into(),
                &slice,
                CellKind::Number,
                WordTranslation::Original
            )
            .direct_slice(),
        ryo_table::table::types::DirectSlice::Contiguous(&slice)
    );
    let first = columns.lent_column(
        &cache,
        ColumnNumber::from(0),
        &slice,
        CellKind::Node,
        WordTranslation::Original,
    );
    assert_eq!(first.at(RowNumber::from(5)), CellWord::from(5_u64));
    assert!(matches!(
        first.direct_slice(),
        ryo_table::table::types::DirectSlice::Translated
    ));
    assert!(cache.cells.first().and_then(|slot| slot.get()).is_none());

    let second = columns.lent_column(
        &cache,
        ColumnNumber::from(0),
        &slice,
        CellKind::Node,
        WordTranslation::Original,
    );
    assert_eq!(second.at(RowNumber::from(5)), CellWord::from(5_u64));
    assert!(
        matches!(second.direct_slice(), ryo_table::table::types::DirectSlice::Contiguous(values) if values == (0_u64..8).map(CellWord::from).collect::<Vec<_>>())
    );
    assert!(cache.cells.first().and_then(|slot| slot.get()).is_some());

    assert_eq!(
        columns.lent_cell(
            &cache,
            ColumnNumber::from(0),
            RowNumber::from(7),
            &slice,
            CellKind::Node,
            WordTranslation::Original,
        ),
        CellWord::from(7_u64)
    );
    columns.release_cache(&cache);
}

#[test]
fn release_cache_removes_read_ask_counters_without_leaking() {
    let columns = WorkerColumnService::new(Off);
    let slice: Vec<CellWord> = (0_u64..8)
        .map(|row| types_test::test_node(3, row))
        .collect();
    let first = columns.new_cache(Count::from(1));
    let second = columns.new_cache(Count::from(1));
    assert_eq!(columns.tracked_caches(), Count::from(0));

    assert_eq!(
        columns
            .lent_column(
                &first,
                ColumnNumber::from(0),
                &slice,
                CellKind::Node,
                WordTranslation::Original,
            )
            .at(RowNumber::from(0)),
        CellWord::from(0_u64)
    );
    assert_eq!(columns.tracked_caches(), Count::from(1));
    assert!(first.cells[0].get().is_none());

    // A second cache tracks its own ask count independently from the first.
    assert_eq!(
        columns
            .lent_column(
                &second,
                ColumnNumber::from(0),
                &slice,
                CellKind::Node,
                WordTranslation::Original,
            )
            .at(RowNumber::from(0)),
        CellWord::from(0_u64)
    );
    assert_eq!(columns.tracked_caches(), Count::from(2));
    assert!(second.cells[0].get().is_none());

    columns.release_cache(&first);
    assert_eq!(columns.tracked_caches(), Count::from(1));
    columns.release_cache(&second);
    assert_eq!(columns.tracked_caches(), Count::from(0));
}
