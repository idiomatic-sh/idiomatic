//! Unit tests for `points::constants` wire names and relation helpers.

use super::constants::{POINT_WALK, fill_bytes, projection_bytes};
use ryo_relations::catalog::types::Relation;

#[test]
fn relation_wire_bytes_match_expected_prefixes() {
    assert_eq!(
        POINT_WALK, b"language.walk",
        "static walk point wire name matches"
    );
    assert_eq!(
        fill_bytes(Relation::SyntaxError),
        b"language.fill.syntax_error",
        "fill point wire bytes prefix the relation module name"
    );
    assert_eq!(
        projection_bytes(Relation::SyntaxError),
        b"language.projection.syntax_error",
        "projection point wire bytes prefix the relation module name"
    );
}
