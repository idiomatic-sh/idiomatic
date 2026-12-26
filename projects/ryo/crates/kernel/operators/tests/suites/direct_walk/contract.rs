//! External contract tests for `direct_walk` preorder traversal.

use crate::composition::{self, FixtureProvider};
use instrumentation::Off;

#[test]
fn direct_walk_visits_every_production_in_preorder() {
    let source = include_str!("../../fixtures/direct_walk/preorder/input.txt").trim();
    let expected: usize = include_str!("../../fixtures/direct_walk/preorder/expected.txt")
        .trim()
        .parse()
        .expect("numeric node count");
    let provider = FixtureProvider::for_source(source.as_bytes());
    let (visited, parses) = composition::run_direct_walk(
        provider,
        source.as_bytes(),
        composition::parse_selection(),
        Off,
        Off,
    )
    .expect("preorder walk succeeds");
    assert_eq!(visited, expected);
    assert_eq!(parses, 1);
}
