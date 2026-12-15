//! A span materializes the requested named endpoints.
use crate::fixtures;

#[test]
fn span_bounds_bind_both_endpoints() {
    let query = include_str!("../../fixtures/lower/django/controls/bounds.ryoql");
    let pack = fixtures::mixed_pack(query, "let refused = ;");
    let steps = fixtures::unmarked_steps(&pack);
    assert_eq!(fixtures::bounds(&steps), ["span", "lo", "hi"]);
}
