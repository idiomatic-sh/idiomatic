//! Proof of query token value conversions.
use super::types::{ByteOffset, QueryText, QueryView, WordText};

#[test]
fn round_trips_query_views_words_and_offsets() {
    let view = QueryView::from("match x: item; emit x;");
    assert_eq!(<&str>::from(view), "match x: item; emit x;");

    let owned = QueryText::from("query");
    assert_eq!(owned.as_ref(), "query");
    assert_eq!(QueryText::from(String::from("owned")).as_ref(), "owned");

    let word = WordText::from("word");
    assert_eq!(word.as_ref(), "word");
    assert_eq!(
        WordText::from(String::from("owned_word")).as_ref(),
        "owned_word"
    );

    let offset = ByteOffset::from(7);
    assert_eq!(usize::from(offset), 7);
}
