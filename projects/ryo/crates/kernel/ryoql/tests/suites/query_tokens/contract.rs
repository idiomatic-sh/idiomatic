//! Exercise query tokens on a checked query fixture.
use instrumentation::Off;
use ryo_ryoql::query_tokens::interface::QueryTokensServicePort as _;
use ryo_ryoql::query_tokens::schema::QueryCursor;
use ryo_ryoql::query_tokens::types::{ByteOffset, GrammarFault};

#[test]
fn public_contract() {
    let service = ryo_ryoql::query_tokens::factory::new(Off);
    let answer = {
        let mut input = QueryCursor::from("rows() tail");
        let _parsed = service.call(&mut input).expect("read prefix");
        <&str>::from(input)
    };
    assert_eq!(answer, " tail");
}

#[test]
fn external_reader_advances_a_utf8_prefix_without_resetting_absolute_spans() {
    let cursor = QueryCursor::from("ø rows() tail");
    let advance = |bytes: usize| QueryCursor::try_from((cursor, ByteOffset::from(bytes)));
    assert!(matches!(advance(1), Err(GrammarFault::Cut)));
    assert!(matches!(advance(usize::MAX), Err(GrammarFault::Cut)));
    let mut input = advance(3).expect("complete multibyte prefix");
    let service = ryo_ryoql::query_tokens::factory::new(Off);
    let call = service.call(&mut input).expect("call after a prefix");
    assert_eq!(usize::from(call.span.start), 3);
    assert_eq!(usize::from(ByteOffset::from(input)), 9);
    assert_eq!(<&str>::from(input), " tail");
}
