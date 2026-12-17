//! Exercise query syntax on a checked query fixture.
use instrumentation::Off;
use ryo_ryoql::query_syntax::interface::QuerySyntaxServicePort as _;
use ryo_ryoql::query_tokens::schema::QueryCursor;

#[test]
fn public_contract() {
    let service =
        ryo_ryoql::query_syntax::factory::new(ryo_ryoql::query_tokens::factory::new(Off), Off);
    let answer = {
        let mut input = QueryCursor::from("rows() tail");
        let _parsed = service.expression(&mut input).expect("read prefix");
        <&str>::from(input)
    };
    assert_eq!(answer, " tail");
}
