//! Cucumber acceptance steps for the `query` use case.

use super::{
    BddScanMode, Behavior, bdd_query_run, broken_query, given_request, line_count_query,
    single_rule_map,
};
use cucumber::{given, then, when};
use ryo_query::{
    CacheError, QueryError, Refusal, SourceLanguage,
    outbound::cache::types::{CacheDirectory, CacheFailure},
};
use ryo_relations::LanguageName;
use ryo_ryoql::{Attribution, ByteOffset, QuerySpan, RefusalMessage, RefusedKind, RefusedQuery};
use std::path::PathBuf;

/// Sets up a query harness with two in-memory files.
#[given(expr = "a query harness with two in-memory files")]
fn two_files(world: &mut Behavior) {
    let rules = single_rule_map("r1", line_count_query());
    world.query_requests = vec![given_request(
        rules,
        vec![("a.txt", "hello"), ("b.txt", "world!")],
    )];
}

/// Sets up a mixed batch with one valid request and one unknown source language request.
#[given(expr = "a batch with one valid request and one unknown source language request")]
fn mixed_batch(world: &mut Behavior) {
    let rules = single_rule_map("r1", line_count_query());
    let good = given_request(rules.clone(), vec![("a.txt", "hello")]);
    let mut bad = given_request(rules, vec![("b.txt", "world")]);
    bad.source_language = SourceLanguage::Named(LanguageName::from("missing".to_owned()));
    world.query_requests = vec![good, bad];
}

/// Sets up a query harness with a broken rule and a spanned `RefusalPort`.
#[given(expr = "a query harness with a broken rule and a spanned RefusalPort")]
fn broken_rule_spanned(world: &mut Behavior) {
    let rules = single_rule_map("bad", broken_query());
    world.query_requests = vec![given_request(rules, vec![("a.txt", "abc")])];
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
    let rules = single_rule_map("r1", line_count_query());
    world.query_requests = vec![given_request(
        rules,
        vec![("a.txt", "abc"), ("b.txt", "defgh")],
    )];
    bdd_query_run(world);
    assert!(
        world.query_results.first().is_some_and(Result::is_ok),
        "cold priming run must succeed"
    );
}

/// Sets up a query harness with an empty given corpus.
#[given(expr = "a query harness with an empty given corpus")]
fn empty_given_corpus(world: &mut Behavior) {
    let rules = single_rule_map("r1", line_count_query());
    world.query_requests = vec![given_request(rules, Vec::new())];
}

/// Sets up a query harness configured to report syntax skips.
#[given(expr = "a query harness configured to report syntax skips")]
fn syntax_skips_harness(world: &mut Behavior) {
    let rules = single_rule_map("r1", line_count_query());
    world.query_requests = vec![given_request(rules, vec![("a.txt", "bad")])];
    world.scan_mode = BddScanMode::SyntaxRejected;
}

/// Sets up a query harness backed by an unreadable cache store.
#[given(expr = "a query harness backed by an unreadable cache store")]
fn unreadable_cache(world: &mut Behavior) {
    let rules = single_rule_map("r1", line_count_query());
    world.query_requests = vec![given_request(rules, vec![("a.txt", "abc")])];
    world.lookup_error = Some(CacheError::Unreadable {
        directory: CacheDirectory::from(PathBuf::from("/broken")),
        reason: CacheFailure::from("cache unreadable"),
    });
}

/// Executes the staged batch through `QueryUseCase`.
#[when(expr = "query runs the batch")]
fn run_batch(world: &mut Behavior) {
    bdd_query_run(world);
}

/// Reruns the unchanged request on a fresh use case sharing the cache.
#[when(expr = "query reruns the unchanged request on a fresh use case sharing the cache")]
fn rerun_unchanged(world: &mut Behavior) {
    bdd_query_run(world);
}

/// Reruns the request after editing one file.
#[when(expr = "query reruns after editing one file")]
fn rerun_edited(world: &mut Behavior) {
    let rules = single_rule_map("r1", line_count_query());
    world.query_requests = vec![given_request(
        rules,
        vec![("a.txt", "abc"), ("b.txt", "defgh12345")],
    )];
    bdd_query_run(world);
}

/// Verifies the emitted row count of the first report.
#[then(expr = "the first report contains {int} emitted rows")]
fn check_row_count(world: &mut Behavior, expected: usize) {
    let count = world
        .query_results
        .first()
        .and_then(|res| res.as_ref().ok())
        .map_or(usize::MAX, |rep| rep.rows.len());
    assert_eq!(count, expected, "unexpected emitted row count");
}

/// Verifies that slot 0 succeeded and slot 1 failed with `SourceLanguage`.
#[then(expr = "slot 0 succeeds and slot 1 fails with SourceLanguage")]
fn check_mixed_batch(world: &mut Behavior) {
    assert!(
        world.query_results.first().is_some_and(Result::is_ok),
        "slot 0 must succeed"
    );
    assert!(
        matches!(
            world.query_results.get(1_usize),
            Some(Err(QueryError::SourceLanguage { .. }))
        ),
        "slot 1 must fail with SourceLanguage"
    );
}

/// Verifies that slot 0 failed with `QueryError::Rule`.
#[then(expr = "slot 0 fails with QueryError Rule")]
fn check_rule_error(world: &mut Behavior) {
    assert!(
        matches!(
            world.query_results.first(),
            Some(Err(QueryError::Rule { .. }))
        ),
        "slot 0 must fail with QueryError::Rule"
    );
}

/// Verifies that the warm rerun skipped both loading and scanning.
#[then(expr = "the rerun succeeds with 0 load calls and 0 scan calls")]
fn check_warm_hit(world: &mut Behavior) {
    assert!(
        world.query_results.first().is_some_and(Result::is_ok),
        "warm rerun must succeed"
    );
    assert_eq!(world.last_load_calls, 0_usize, "warm hit skips load");
    assert_eq!(world.last_scan_calls, 0_usize, "warm hit skips scan");
}

/// Verifies that editing one file triggered reload, rescan, and updated rows.
#[then(expr = "the rerun recomputes with updated row values")]
fn check_edit_recompute(world: &mut Behavior) {
    assert_eq!(world.last_load_calls, 1_usize, "edit triggers reload");
    assert_eq!(world.last_scan_calls, 2_usize, "edit rescans files");
    let count = world
        .query_results
        .first()
        .and_then(|res| res.as_ref().ok())
        .map_or(0_usize, |rep| rep.rows.len());
    assert_eq!(count, 2_usize, "edited run emits updated rows");
}

/// Verifies the skipped entry count of the first report.
#[then(expr = "the first report contains {int} skipped entry")]
fn check_skipped_count(world: &mut Behavior, expected: usize) {
    let count = world
        .query_results
        .first()
        .and_then(|res| res.as_ref().ok())
        .map_or(usize::MAX, |rep| rep.skipped.len());
    assert_eq!(count, expected, "unexpected skipped count");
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
