//! Exercise query tokens on a checked query fixture.
use instrumentation::Off;
use ryo_ryoql::query_tokens::interface::QueryTokensServicePort as _;
use ryo_ryoql::query_tokens::types::QueryCursor;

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
