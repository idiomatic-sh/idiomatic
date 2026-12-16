//! Joining projected streams preserves empty prefixes, kind order and exact lengths.
use super::schema::ProjectedRow;
use ryo_table::table::types::{CellKind, CellWord};

#[test]
fn concatenation_keeps_the_schema_and_values_aligned() {
    let row = ProjectedRow {
        kinds: std::iter::empty(),
        values: std::iter::empty(),
    };
    let row = row
        .with_field(CellKind::Node, 7.into())
        .with_fields(ProjectedRow {
            kinds: [CellKind::Flag, CellKind::Number].into_iter(),
            values: [CellWord::from(1_u64), 11.into()].into_iter(),
        });
    assert_eq!(row.kinds.len(), 3);
    assert_eq!(row.values.len(), 3);
    assert_eq!(
        row.kinds.collect::<Vec<_>>(),
        [CellKind::Node, CellKind::Flag, CellKind::Number]
    );
    assert_eq!(row.values.map(u64::from).collect::<Vec<_>>(), [7, 1, 11]);
}
