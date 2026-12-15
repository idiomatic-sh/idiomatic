//! Object and positional rows both match the declared column order.
use crate::fixtures;

#[test]
fn rows_follow_the_written_header() {
    let query = include_str!("../../fixtures/lower/django/controls/rows.ryoql");
    let pack = fixtures::mixed_pack(query, "let refused = ;");
    let steps = fixtures::unmarked_steps(&pack);
    assert_eq!(
        fixtures::row_cells(&steps),
        [["module", "first"], ["other", "second"]]
    );
}
