//! Proof of checked cursor advancement across UTF-8 boundaries.
use super::schema::{CursorStep, QueryCursor};
use super::types::{ByteOffset, GrammarFault};

#[test]
fn advances_valid_boundaries_and_rejects_mid_char_or_overflow() {
    let cursor = QueryCursor::from("ø tail");
    assert!(matches!(
        QueryCursor::try_from(CursorStep {
            cursor,
            amount: ByteOffset::from(1),
        }),
        Err(GrammarFault::Cut)
    ));
    assert!(matches!(
        QueryCursor::try_from(CursorStep {
            cursor,
            amount: ByteOffset::from(usize::MAX),
        }),
        Err(GrammarFault::Cut)
    ));
    let next = QueryCursor::try_from(CursorStep {
        cursor,
        amount: ByteOffset::from(3),
    })
    .expect("valid boundary");
    assert_eq!(<&str>::from(next), "tail");
}
