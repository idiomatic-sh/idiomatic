//! The last value of a repeated named argument wins.
use crate::fixtures;

#[test]
fn repeated_columns_are_replaced_in_place() {
    let query = include_str!("../../fixtures/lower/django/controls/repeated.ryoql");
    let pack = fixtures::mixed_pack(query, "let refused = ;");
    let steps = fixtures::unmarked_steps(&pack);
    assert_eq!(fixtures::projected(&steps), ["span", "file"]);
}
