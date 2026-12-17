//! Tests for exact certificate types.

use super::types::{ExactColumn, ExactField, RowDerivation, TreeDepth};
use crate::screen::types::LocationColumn;

#[test]
fn exact_column_records_depth_and_location_field() {
    let file_col = ExactColumn {
        depth: TreeDepth(0_u8),
        field: ExactField::Location(LocationColumn::File),
    };
    let node_col = ExactColumn {
        depth: TreeDepth(1_u8),
        field: ExactField::Location(LocationColumn::Node),
    };
    assert_ne!(
        file_col, node_col,
        "columns at different depths or fields must not be equal"
    );
    assert_ne!(
        RowDerivation::Pure,
        RowDerivation::HasDerived,
        "derivation states must be distinct"
    );
}
