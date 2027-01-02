//! Unit tests verifying display formatting, matching, and conversions for `FlatWalkError`.

use super::errors::FlatWalkError;
use crate::tree::errors::InvariantError;

#[test]
fn flat_walk_error_formats_and_matches_every_variant() {
    let cases = [
        FlatWalkError::<&str>::from(InvariantError::EmptyTree),
        FlatWalkError::Visitor("aborted"),
    ];
    assert_eq!(cases[0], FlatWalkError::InvalidTree(InvariantError::EmptyTree));
    let mut tags = Vec::new();
    for error in cases {
        assert_ne!(error.to_string(), "");
        let tag = match error {
            FlatWalkError::InvalidTree(_) => "invalid_tree",
            FlatWalkError::Visitor(_) => "visitor",
        };
        tags.push(tag);
    }
    assert_eq!(tags, ["invalid_tree", "visitor"]);
}
