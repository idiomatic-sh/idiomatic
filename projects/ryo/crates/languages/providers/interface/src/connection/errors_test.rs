//! Unit tests for `WalkError` variants and display messages.

use super::errors::WalkError;

#[test]
fn walk_error_variants_match_and_format_messages() {
    let cases = [
        (
            WalkError::WorkerMismatch,
            "the worker does not match the registered language",
        ),
        (WalkError::Rejected, "invalid source syntax"),
        (WalkError::Library, "the parser failed"),
        (
            WalkError::Unsupported,
            "the language does not read this file",
        ),
    ];
    for (error, expected) in cases {
        assert_eq!(error.to_string(), expected);
        match error {
            WalkError::WorkerMismatch
            | WalkError::Rejected
            | WalkError::Library
            | WalkError::Unsupported => {}
        }
    }
}
