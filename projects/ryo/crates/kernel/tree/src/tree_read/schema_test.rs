//! Independent source positions that share an offset retain their insertion order.
use super::interface::TreeRead as _;
use crate::FileTrees as _;
use ryo_table::table::types::{ByteSpan, Position};

#[test]
fn equal_starts_keep_position_order_while_end_queries_use_the_other_column() {
    let mut tree = crate::tree_write::service_test::trees(instrumentation::Off).empty();
    tree.columns.topology.span.extend([
        ByteSpan {
            start: 2.into(),
            end: 3.into(),
        },
        ByteSpan {
            start: 2.into(),
            end: 5.into(),
        },
    ]);
    assert!(
        tree.starting_at(2.into())
            .eq([Position::from(0), Position::from(1)])
    );
    assert!(tree.ending_at(5.into()).eq([Position::from(1)]));
}
