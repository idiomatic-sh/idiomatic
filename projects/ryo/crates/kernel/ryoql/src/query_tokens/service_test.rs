//! Proof of the query token service.
use super::factory;
use super::interface::QueryTokensServicePort;
use super::schema::QueryCursor;
use super::types::GrammarFault;
use instrumentation::Off;

#[test]
fn reads_words_quoted_strings_and_numbers() {
    let reader = factory::new(Off);
    check(&reader);
}

fn check<T>(reader: &T)
where
    T: for<'i> QueryTokensServicePort<'i, QueryCursor<'i>, GrammarFault>,
{
    let mut word_cursor = QueryCursor::from("match-item rest");
    let word = reader.word(&mut word_cursor).expect("word");
    assert_eq!(word.0, "match-item");
    assert_eq!(<&str>::from(word_cursor), " rest");

    let mut quoted_cursor = QueryCursor::from("\"abc\" tail");
    let quoted = reader.quoted(&mut quoted_cursor).expect("quoted");
    assert_eq!(quoted.0, "abc");
    assert_eq!(<&str>::from(quoted_cursor), " tail");

    let mut either_cursor = QueryCursor::from("ident");
    let either = reader
        .name_or_string(&mut either_cursor)
        .expect("name or string");
    assert_eq!(either.0, "ident");

    let mut number_cursor = QueryCursor::from("-42 end");
    let number = reader.number(&mut number_cursor).expect("number");
    assert_eq!(i64::from(number), -42);
    assert_eq!(<&str>::from(number_cursor), " end");
}

#[test]
fn refuses_malformed_tokens() {
    let reader = factory::new(Off);
    let mut empty = QueryCursor::from(" ");
    assert_eq!(reader.word(&mut empty).err(), Some(GrammarFault::Backtrack));

    let mut unclosed = QueryCursor::from("\"unterminated");
    assert_eq!(reader.quoted(&mut unclosed).err(), Some(GrammarFault::Cut));

    let mut overflow = QueryCursor::from("99999999999999999999999999");
    assert_eq!(reader.number(&mut overflow).err(), Some(GrammarFault::Cut));
}
