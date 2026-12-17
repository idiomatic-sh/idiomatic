//! Exercise query syntax on a checked query fixture.
use instrumentation::Off;
use ryo_ryoql::query_syntax::interface::QuerySyntaxServicePort;
use winnow::stream::LocatingSlice;

#[test]
fn public_contract() {
    let service =
        ryo_ryoql::query_syntax::factory::new(ryo_ryoql::query_tokens::factory::new(Off), Off);
    let answer = {
        let mut input = LocatingSlice::new("rows() tail");
        let _parsed = service.expression(&mut input).expect("read prefix");
        *input
    };
    assert_eq!(answer, " tail");
}
