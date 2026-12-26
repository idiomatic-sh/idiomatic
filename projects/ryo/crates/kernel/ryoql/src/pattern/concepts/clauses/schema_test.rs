//! Proof of path, projection, and suppression combinators in `pattern::concepts::clauses::schema`.
use super::schema::{ParsedPath, ParsedProjection, ParsedSuppression};
use crate::pattern::types::{
    OccurrenceTest, PathQuery, PatternLibrary, WrittenExtent, WrittenSuppression,
};
use crate::query_tokens;
use crate::query_tokens::schema::QueryCursor;
use instrumentation::Off;

#[test]
fn parses_path_projection_and_suppression_tails() {
    let tokens = query_tokens::factory::new(Off);
    let mut path_cur = QueryCursor::from("missing(root/child#1)");
    let ParsedPath(path) = ParsedPath::try_from((&mut path_cur, &tokens)).expect("path query");
    assert!(matches!(path, PathQuery::Count(OccurrenceTest::Missing, _)));

    let mut proj_cur = QueryCursor::from("span(a, b).span");
    let proj = ParsedProjection::try_from((&mut proj_cur, &tokens)).expect("span projection");
    assert_eq!(proj.emit.as_ref(), "a");
    assert!(matches!(proj.extent, WrittenExtent::Span(end) if end.as_ref() == "b"));

    let mut sup_cur = QueryCursor::from(r#"suppress policy("grp")"#);
    let ParsedSuppression(sup) =
        ParsedSuppression::try_from((&mut sup_cur, &tokens, &PatternLibrary::default()))
            .expect("suppression call");
    assert!(matches!(sup, WrittenSuppression::Call(call) if call.argument.as_ref() == "grp"));
}
