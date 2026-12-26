//! Check a captured byte-constrained structural projection.
use instrumentation::Off;
use ryo_ryoql::pattern::interface::PatternServicePort as _;
use ryo_ryoql::pattern::types::PatternLibrary;

#[test]
fn bound_projection() {
    let tokens = ryo_ryoql::query_tokens::factory::new(Off);
    let parser = ryo_ryoql::factory::new(tokens, PatternLibrary::default(), Off);
    let result = parser
        .parse("match x: root where x.source = abc; emit x suppress cover(whole);".into())
        .expect("structural pattern");
    assert_eq!(result.first.emit.as_ref(), "x");
    assert_eq!(result.first.root.properties.len(), 1);
}
