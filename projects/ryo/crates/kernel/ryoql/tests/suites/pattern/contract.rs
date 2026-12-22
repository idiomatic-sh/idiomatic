//! Check a captured byte-constrained projection.
use instrumentation::Off;
use ryo_ryoql::pattern::types::PatternLibrary;
use ryo_ryoql::{
    pattern::{self, interface::PatternServicePort as _},
    query_tokens,
};
#[test]
fn bound_projection() {
    let parser = pattern::factory::new(
        query_tokens::factory::new(Off),
        PatternLibrary::default(),
        Off,
    );
    let result = parser
        .parse("match x: root where x.source = abc; emit x suppress cover(whole);".into())
        .expect("structural pattern");
    assert_eq!(result.emit.as_ref(), "x");
    assert_eq!(result.root.properties.len(), 1);
}
