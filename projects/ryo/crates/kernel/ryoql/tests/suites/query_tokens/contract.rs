//! Exercise query tokens on a checked query prefix.
use instrumentation::Off;
use ryo_ryoql::query_tokens::interface::QueryTokensServicePort as _;
use ryo_ryoql::query_tokens::schema::{CursorStep, QueryCursor};
use ryo_ryoql::query_tokens::types::{ByteOffset, GrammarFault};

#[test]
fn public_contract() {
    let service = ryo_ryoql::query_tokens::factory::new(Off);
    let mut input = QueryCursor::from("match tail");
    let word = service.word(&mut input).expect("read prefix");
    assert_eq!(word.0, "match");
    assert_eq!(<&str>::from(input), " tail");
}

#[test]
fn external_reader_advances_a_utf8_prefix_without_resetting_absolute_spans() {
    let cursor = QueryCursor::from("ø match tail");
    let advance = |bytes: usize| {
        QueryCursor::try_from(CursorStep {
            cursor,
            amount: ByteOffset::from(bytes),
        })
    };
    assert!(matches!(advance(1), Err(GrammarFault::Cut)));
    assert!(matches!(advance(usize::MAX), Err(GrammarFault::Cut)));
    let mut input = advance(3).expect("complete multibyte prefix");
    let service = ryo_ryoql::query_tokens::factory::new(Off);
    let word = service.word(&mut input).expect("word after prefix");
    assert_eq!(word.0, "match");
    assert_eq!(<&str>::from(input), " tail");
}
