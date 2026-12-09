//! Unit tests for `FixedNamesError` display messages.

use super::errors::FixedNamesError;
use super::types::FixedWord;

#[test]
fn empty_fixed_name_error_formats_exact_message() {
    let error = FixedNamesError::Empty {
        place: FixedWord::from(1_u32),
    };
    assert_eq!(
        error.to_string(),
        "the fixed name at place 1 is the empty text",
        "empty fixed-name error message matches contract"
    );
}

#[test]
fn duplicate_fixed_name_error_formats_exact_message() {
    let error = FixedNamesError::Twice {
        first: FixedWord::from(0_u32),
        again: FixedWord::from(2_u32),
    };
    assert_eq!(
        error.to_string(),
        "the fixed name at place 2 is stated before, at place 0",
        "duplicate fixed-name error message matches contract"
    );
}
