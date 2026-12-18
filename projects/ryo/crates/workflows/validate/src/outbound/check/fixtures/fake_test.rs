//! The `check` port's fake runs the port's contract.
use super::super::super::interface::CheckOutboundPort as _;
use super::{CheckFake, LocatePolicy};
use ryo_ryoql::check::interface::CheckServicePort as _;
use ryo_ryoql::check::types::QueryRequest;
use ryo_ryoql::query_tokens::types::{
    Attribution, ByteOffset, QueryOrigin, QuerySourceId, QuerySpan, QueryTrace, QueryView,
};
use ryo_ryoql::ryo_ql_syntax::schema::RyoQlQuery;
use std::panic::AssertUnwindSafe;

#[test]
fn passes_contract() {
    crate::outbound::check::fixtures::contract::check(&CheckFake::in_memory());
}

#[test]
fn scripted_locate_honors_word_and_exhausted_check_panics() {
    let checked = super::real_check_service()
        .check(QueryRequest {
            text: RyoQlQuery::try_from(QueryView::from(
                "let nodes = select id, kind from \"syntax-tree\";\nemit nodes subject id key(id);",
            ))
            .expect("query parses"),
            hosted: Vec::new(),
            observations: Vec::new(),
            named: Vec::new(),
        })
        .expect("query checks");

    let expected = Attribution::Located(QueryOrigin {
        source_id: QuerySourceId::from(QueryView::from("rules/check.ryoql")),
        span: QuerySpan {
            start: ByteOffset::from(3_usize),
            end: ByteOffset::from(12_usize),
        },
        trace: QueryTrace::from(Vec::new()),
    });
    let scripted = CheckFake::scripted_with_locate(
        None,
        Vec::new(),
        Vec::new(),
        LocatePolicy::ByWord(vec![(String::from("target_kind"), expected.clone())]),
    );
    let words = scripted.located_words();
    let fake = scripted.into_fake();

    assert_eq!(
        fake.locate(&checked, QueryView::from("target_kind")),
        expected
    );
    assert_eq!(
        fake.locate(&checked, QueryView::from("other_kind")),
        Attribution::Unlocated
    );
    assert_eq!(
        *words
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner),
        vec![String::from("target_kind"), String::from("other_kind")]
    );

    let exhausted =
        std::panic::catch_unwind(AssertUnwindSafe(|| {
            drop(fake.check(QueryRequest {
            text: RyoQlQuery::try_from(QueryView::from(
                "let nodes = select id from \"syntax-tree\";\nemit nodes subject id key(id);",
            ))
            .expect("query parses"),
            hosted: Vec::new(),
            observations: Vec::new(),
            named: Vec::new(),
        }));
        }));
    let panic_payload =
        exhausted.expect_err("exhausted CheckFake::scripted check must panic loudly");
    assert!(
        panic_payload.downcast_ref::<&str>().is_some()
            || panic_payload.downcast_ref::<String>().is_some(),
        "exhausted CheckFake::scripted check panic must carry a message"
    );

    let exhausted_summary = std::panic::catch_unwind(AssertUnwindSafe(|| {
        drop(fake.summary(&checked));
    }));
    let summary_payload =
        exhausted_summary.expect_err("exhausted CheckFake::scripted summary must panic loudly");
    assert!(
        summary_payload.downcast_ref::<&str>().is_some()
            || summary_payload.downcast_ref::<String>().is_some(),
        "exhausted CheckFake::scripted summary panic must carry a message"
    );
}
