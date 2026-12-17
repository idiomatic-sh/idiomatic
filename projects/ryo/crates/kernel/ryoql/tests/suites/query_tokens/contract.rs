//! Exercise query tokens on a checked query fixture.
use instrumentation::Off;
use ryo_ryoql::query_tokens::interface::QueryTokensServicePort;
use winnow::stream::LocatingSlice;

#[test]
fn public_contract() {
    let service = ryo_ryoql::query_tokens::factory::new(Off);
    let answer = {
        let mut input = LocatingSlice::new("rows() tail");
        let _parsed = service.call(&mut input).expect("read prefix");
        *input
    };
    assert_eq!(answer, " tail");
}
