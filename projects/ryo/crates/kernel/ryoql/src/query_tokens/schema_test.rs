//! Cursor offsets must remain valid source boundaries.
use super::schema::QueryCursor;
use super::types::{ByteOffset, GrammarFault};
#[test]
fn advance_preserves_source_and_rejects_overflow() {
    let source = QueryCursor::from("αrow");
    let step = QueryCursor::try_from((source, ByteOffset::from(2))).expect("UTF-8 prefix");
    assert_eq!(<&str>::from(step), "row");
    assert!(matches!(
        QueryCursor::try_from((step, ByteOffset::from(usize::MAX))),
        Err(GrammarFault::Cut)
    ));
}
