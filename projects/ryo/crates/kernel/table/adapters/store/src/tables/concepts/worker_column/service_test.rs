//! Unit tests for `worker_column` lent translation and `ColumnReadServicePort`.

use super::types::{ColumnCache, NodeWord};
use crate::tables::constants::NULL_WORD;
use crate::tables::types_test::test_node;
use instrumentation::Off;
use ryo_table::column_read::interface::ColumnReadServicePort as _;
use ryo_table::table::schema::ColumnNumber;
use ryo_table::table::types::CellKind;
use ryo_table::table::types::CellWord;
use ryo_table::table::types::Count;
use ryo_table::table::types::RowNumber;

#[test]
fn translate_node_strips_high_half_and_keeps_null() {
    let packed = test_node(7, 42);
    assert_eq!(CellWord::from(NodeWord(packed)), CellWord::from(42_u64));
    assert_eq!(CellWord::from(NodeWord(NULL_WORD)), NULL_WORD);
}

#[test]
fn lent_column_installs_cache_at_threshold() {
    check(&super::factory::new(Off));
}

fn check(columns: &impl super::interface::WorkerColumnServicePort) {
    let cache = ColumnCache::from(Count::from(1));
    let slice: Vec<CellWord> = (0_u64..8).map(|row| test_node(3, row)).collect();
    assert_eq!(
        columns
            .lent_column(&cache, 0.into(), &slice, CellKind::Number, None)
            .at(3.into()),
        test_node(3, 3)
    );
    assert_eq!(
        columns
            .lent_column(&cache, 0.into(), &slice, CellKind::Number, None)
            .direct_slice(),
        ryo_table::table::types::DirectSlice::Contiguous(&slice)
    );
    let first = columns.lent_column(&cache, ColumnNumber::from(0), &slice, CellKind::Node, None);
    assert_eq!(first.at(RowNumber::from(5)), CellWord::from(5_u64));
    assert!(matches!(
        first.direct_slice(),
        ryo_table::table::types::DirectSlice::Translated
    ));
    assert!(cache.cells.first().and_then(|slot| slot.get()).is_none());

    let second = columns.lent_column(&cache, ColumnNumber::from(0), &slice, CellKind::Node, None);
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
            None,
        ),
        CellWord::from(7_u64)
    );
}
