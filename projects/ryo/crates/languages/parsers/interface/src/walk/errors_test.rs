//! Unit tests verifying display formatting and conversions for `FlatWalkError`.

use super::errors::FlatWalkError;
use crate::tree::errors::InvariantError;

#[test]
fn flat_walk_error_formats_invariant_and_visitor_variants() {
    let invalid: FlatWalkError<&str> = FlatWalkError::from(InvariantError::EmptyTree);
    assert_eq!(
        invalid,
        FlatWalkError::InvalidTree(InvariantError::EmptyTree)
    );
    assert_ne!(invalid.to_string(), "");

    let visitor = FlatWalkError::Visitor("aborted");
    assert_ne!(visitor.to_string(), "");
}
