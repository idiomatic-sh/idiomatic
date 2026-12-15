//! Cucumber acceptance steps for the `query` use case.
use super::{BddScanMode, Behavior};
use cucumber::{given, then, when};
use ryo_query::outbound::cache::types::{CacheDirectory, CacheFailure};
use ryo_query::{CacheError, Cell, EmittedRow, QueryError, Refusal, Slot, SourceLanguage};
use ryo_relations::description::types::LanguageName;
use ryo_ryoql::{Attribution, ByteOffset, QuerySpan, RefusalMessage, RefusedKind, RefusedQuery};
use std::path::PathBuf;

/// Sets up a query harness with two in-memory files.
#[given(expr = "a query harness with two in-memory files")]
fn two_files(world: &mut Behavior) {
    let rules = super::single_rule_map("r1", super::line_count_query());
    world.query_requests = vec![super::given_request(
        rules,
        vec![("a.txt", "hello"), ("b.txt", "world!")],
    )];
}

/// Sets up a mixed batch with one valid request and one unknown source language request.
#[given(expr = "a batch with one valid request and one unknown source language request")]
fn mixed_batch(world: &mut Behavior) {
    let rules = super::single_rule_map("r1", super::line_count_query());
    let good = super::given_request(rules.clone(), vec![("a.txt", "hello")]);
    let mut bad = super::given_request(rules, vec![("b.txt", "world")]);
    bad.source_language = SourceLanguage::Named(LanguageName::from("missing".to_owned()));
    world.query_requests = vec![good, bad];
}

/// Sets up a query harness with a broken rule and a spanned `RefusalOutboundPort`.
#[given(expr = "a query harness with a broken rule and a spanned RefusalOutboundPort")]
fn broken_rule_spanned(world: &mut Behavior) {
    let rules = super::single_rule_map("bad", super::broken_query());
    world.query_requests = vec![super::given_request(rules, vec![("a.txt", "abc")])];
    world.spanned_refusal = Some(Refusal::Spanned(RefusedQuery {
        kind: RefusedKind::Syntax,
        message: RefusalMessage::from("syntax error".to_owned()),
        span: QuerySpan {
            start: ByteOffset::from(0_usize),
            end: ByteOffset::from(4_usize),
        },
        origin: Attribution::Unlocated,
    }));
}

/// Primes a query harness with one completed cold run.
#[given(expr = "a query harness primed with one completed cold run")]
fn primed_cold_run(world: &mut Behavior) {
    let rules = super::single_rule_map("r1", super::line_count_query());
    world.query_requests = vec![super::given_request(
        rules,
        vec![("a.txt", "abc"), ("b.txt", "defgh")],
    )];
    super::bdd_query_run(world);
    assert!(
        matches!(world.query_results.first(), Some(Ok(_))),
        "cold priming run must succeed, got {:?}",
        world.query_results.first()
    );
    if let Some(Ok(cold)) = world.query_results.first() {
        world.cold_rows = cold.rows.clone();
    }
    assert_eq!(world.cold_rows.len(), 2_usize, "cold run emits 2 rows");
}

/// Sets up a query harness with an empty given corpus.
#[given(expr = "a query harness with an empty given corpus")]
fn empty_given_corpus(world: &mut Behavior) {
    let rules = super::single_rule_map("r1", super::line_count_query());
    world.query_requests = vec![super::given_request(rules, Vec::new())];
}

/// Sets up a query harness configured to report syntax skips and partial unknowns.
#[given(expr = "a query harness configured to report syntax skips and partial unknowns")]
fn syntax_skips_harness(world: &mut Behavior) {
    let rules = super::single_rule_map("r1", super::line_count_query());
    world.query_requests = vec![super::given_request(
        rules,
        vec![("a.txt", "bad"), ("b.txt", "ok")],
    )];
    world.scan_mode = BddScanMode::SyntaxRejectedAndPartial;
}

/// Sets up a query harness backed by an unreadable cache store.
#[given(expr = "a query harness backed by an unreadable cache store")]
fn unreadable_cache(world: &mut Behavior) {
    let rules = super::single_rule_map("r1", super::line_count_query());
    world.query_requests = vec![super::given_request(rules, vec![("a.txt", "abc")])];
    world.lookup_error = Some(CacheError::Unreadable {
        directory: CacheDirectory::from(PathBuf::from("/broken")),
        reason: CacheFailure::from("cache unreadable"),
    });
}

/// Sets up a query harness backed by an unavailable scheduler.
#[given(expr = "a query harness backed by an unavailable scheduler")]
fn unavailable_scheduler(world: &mut Behavior) {
    let rules = super::single_rule_map("r1", super::line_count_query());
    world.query_requests = vec![super::given_request(rules, vec![("a.txt", "abc")])];
    world.fail_scheduler = true;
}

/// Extracts numeric subject values from emitted rows in emitted order.
fn emitted_numbers(rows: &[EmittedRow]) -> Vec<i64> {
    rows.iter()
        .filter_map(|row| match row.subject {
            Slot::Value(Cell::Number(num)) => Some(i64::from(num)),
            Slot::Value(_) | Slot::Nothing => None,
        })
        .collect()
}

/// Executes the staged batch through `QueryUseCase`.
#[when(expr = "query runs the batch")]
fn run_batch(world: &mut Behavior) {
    super::bdd_query_run(world);
}

/// Reruns the unchanged request on a fresh use case sharing the cache.
#[when(expr = "query reruns the unchanged request on a fresh use case sharing the cache")]
fn rerun_unchanged(world: &mut Behavior) {
    super::bdd_query_run(world);
}

/// Reruns the request after editing one file.
#[when(expr = "query reruns after editing one file")]
fn rerun_edited(world: &mut Behavior) {
    let rules = super::single_rule_map("r1", super::line_count_query());
    world.query_requests = vec![super::given_request(
        rules,
        vec![("a.txt", "abc"), ("b.txt", "defgh12345")],
    )];
    super::bdd_query_run(world);
}

/// Verifies the emitted row count and exact cell values of the first report.
#[then(expr = "the first report contains {int} emitted rows")]
fn check_row_count(world: &mut Behavior, expected: usize) {
    assert!(
        matches!(world.query_results.first(), Some(Ok(_))),
        "first report must succeed, got {:?}",
        world.query_results.first()
    );
    if let Some(Ok(report)) = world.query_results.first() {
        assert_eq!(report.rows.len(), expected, "unexpected emitted row count");
        match expected {
            2_usize => assert_eq!(
                emitted_numbers(&report.rows),
                vec![5_i64, 6_i64],
                "two-file query must emit exact byte lengths [5, 6]"
            ),
            1_usize => assert_eq!(
                emitted_numbers(&report.rows),
                vec![3_i64],
                "single-file query must emit exact byte length [3]"
            ),
            _ => {}
        }
    }
}

/// Verifies that slot 0 succeeded and slot 1 failed with `SourceLanguage`.
#[then(expr = "slot 0 succeeds and slot 1 fails with SourceLanguage")]
fn check_mixed_batch(world: &mut Behavior) {
    assert!(
        matches!(world.query_results.first(), Some(Ok(_))),
        "slot 0 must succeed, got {:?}",
        world.query_results.first()
    );
    if let Some(Ok(slot0)) = world.query_results.first() {
        assert_eq!(
            emitted_numbers(&slot0.rows),
            vec![5_i64],
            "slot 0 must emit exact row value"
        );
    }
    assert!(
        matches!(
            world.query_results.get(1_usize),
            Some(Err(QueryError::SourceLanguage { .. }))
        ),
        "slot 1 must fail with SourceLanguage"
    );
}

/// Verifies that slot 0 failed with `QueryError::Rule` preserving exact span and message.
#[then(expr = "slot 0 fails with QueryError Rule")]
fn check_rule_error(world: &mut Behavior) {
    assert!(
        matches!(
            world.query_results.first(),
            Some(Err(QueryError::Rule { .. }))
        ),
        "slot 0 must fail with spanned QueryError::Rule, got {:?}",
        world.query_results.first()
    );
    if let Some(Err(QueryError::Rule { id, error: refused })) = world.query_results.first() {
        assert_eq!(
            id.to_string(),
            "bad",
            "spanned refusal must report rule id bad"
        );
        assert_eq!(
            refused.kind,
            RefusedKind::Syntax,
            "spanned refusal must report syntax kind"
        );
        assert_eq!(
            refused.message,
            RefusalMessage::from("syntax error".to_owned()),
            "spanned refusal must propagate exact message"
        );
        assert_eq!(
            refused.span,
            QuerySpan {
                start: ByteOffset::from(0_usize),
                end: ByteOffset::from(4_usize),
            },
            "spanned refusal must propagate exact byte span"
        );
    }
}

/// Verifies that the warm rerun skipped load/scan and returned exact identical rows.
#[then(expr = "the rerun succeeds with 0 load calls and 0 scan calls")]
fn check_warm_hit(world: &mut Behavior) {
    assert!(
        matches!(world.query_results.first(), Some(Ok(_))),
        "warm rerun must succeed, got {:?}",
        world.query_results.first()
    );
    assert_eq!(world.last_load_calls, 0_usize, "warm hit skips load");
    assert_eq!(world.last_scan_calls, 0_usize, "warm hit skips scan");
    if let Some(Ok(warm)) = world.query_results.first() {
        assert_eq!(
            warm.rows, world.cold_rows,
            "warm cache hit must return exact identical rows as cold run"
        );
    }
}

/// Verifies that editing one file triggered reload, rescan, and exact updated row values.
#[then(expr = "the rerun recomputes with updated row values")]
fn check_edit_recompute(world: &mut Behavior) {
    assert_eq!(world.last_load_calls, 1_usize, "edit triggers reload");
    assert_eq!(world.last_scan_calls, 2_usize, "edit rescans files");
    assert!(
        matches!(world.query_results.first(), Some(Ok(_))),
        "edited run must succeed, got {:?}",
        world.query_results.first()
    );
    if let Some(Ok(report)) = world.query_results.first() {
        assert_eq!(
            emitted_numbers(&report.rows),
            vec![3_i64, 10_i64],
            "edited run must emit updated byte lengths [3, 10]"
        );
    }
}

/// Verifies both skipped entry count and partial unknown count of the first report.
#[then(expr = "the first report contains {int} skipped entry and {int} partial unknown")]
fn check_skipped_and_unknown_counts(
    world: &mut Behavior,
    expected_skipped: usize,
    expected_unknowns: usize,
) {
    assert!(
        matches!(world.query_results.first(), Some(Ok(_))),
        "first report must succeed, got {:?}",
        world.query_results.first()
    );
    if let Some(Ok(report)) = world.query_results.first() {
        assert_eq!(
            report.skipped.len(),
            expected_skipped,
            "unexpected skipped count"
        );
        assert_eq!(
            report.unknowns.len(),
            expected_unknowns,
            "unexpected partial unknown count"
        );
        assert!(
            report
                .unknowns
                .first()
                .is_some_and(|unknown| unknown.explanation.as_ref().contains("incomplete facts")),
            "partial unknown explanation must propagate verbatim"
        );
    }
}

/// Verifies that slot 0 failed with `QueryError::Execution`.
#[then(expr = "slot 0 fails with QueryError Execution")]
fn check_execution_error(world: &mut Behavior) {
    assert!(
        matches!(
            world.query_results.first(),
            Some(Err(QueryError::Execution { .. }))
        ),
        "slot 0 must fail with QueryError::Execution"
    );
}
