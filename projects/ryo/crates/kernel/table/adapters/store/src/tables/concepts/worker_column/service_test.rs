//! Unit tests for `worker_column` lent translation and `ColumnRead`.

use super::interface::NodeWord as _;
use super::service::ColumnService;
use super::types::ColumnCache;
use crate::tables::concepts::worker_column::interface::LentColumns as _;
use crate::tables::constants::NULL_WORD;
use crate::tables::types_test::test_node;
use instrumentation::Off;
use ryo_table::{CellKind, CellWord, ColumnNumber, ColumnRead as _, Count, RowNumber};

#[test]
fn translate_node_strips_high_half_and_keeps_null() {
    let packed = test_node(7, 42);
    assert_eq!(packed.local_node(), CellWord::from(42_u64));
    assert_eq!(NULL_WORD.local_node(), NULL_WORD);
}

#[test]
fn lent_column_installs_cache_at_threshold() {
    let columns = ColumnService::new(Off);
    let cache = ColumnCache::with_width(Count::from(1));
    let slice: Vec<CellWord> = (0_u64..8).map(|row| test_node(3, row)).collect();
    let first = columns.lent_column(&cache, ColumnNumber::from(0), &slice, CellKind::Node, None);
    assert_eq!(first.at(RowNumber::from(5)), CellWord::from(5_u64));
    assert!(cache.cells.first().and_then(|slot| slot.get()).is_none());

    let second = columns.lent_column(&cache, ColumnNumber::from(0), &slice, CellKind::Node, None);
    assert_eq!(second.at(RowNumber::from(5)), CellWord::from(5_u64));
    assert!(cache.cells.first().and_then(|slot| slot.get()).is_some());

    let cell = columns.lent_cell(
        &cache,
        ColumnNumber::from(0),
        RowNumber::from(7),
        &slice,
        CellKind::Node,
        None,
    );
    assert_eq!(cell, CellWord::from(7_u64));
}
