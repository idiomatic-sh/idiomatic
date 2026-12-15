//! A projection keeps authored column order.
use crate::fixtures;

#[test]
fn project_preserves_column_order() {
    let query = include_str!("../../fixtures/lower/django/controls/project.ryoql");
    let pack = fixtures::mixed_pack(query, "let refused = ;");
    let steps = fixtures::unmarked_steps(&pack);
    assert_eq!(fixtures::projected(&steps), ["span", "file"]);
}
