//! Cucumber acceptance steps for the unified `query` use case (batch findings and tabular rows).
use super::bdd::BddRowsQueries;
use super::{BddScanMode, Behavior, bdd};
use cucumber::{given, then, when};
use ryo_query::inbound::use_cases::query::errors::QueryError;
use ryo_query::inbound::use_cases::query::types::{
    FailedPort, MaxRows, QueryCell, QueryLanguage, QueryNumber, QueryRow, QuerySlot,
    RefusalAttribution,
};
use ryo_table::table::types::ColumnName;

/// Sets up a query harness with two in-memory files.
#[given(expr = "a query harness with two in-memory files")]
fn two_files(world: &mut Behavior) -> Result<(), String> {
    let rules = bdd::single_rule_map("r1", bdd::line_count_query()?)?;
    world.query_requests = vec![bdd::given_request(
        rules,
        vec![("a.txt", "hello"), ("b.txt", "world!")],
    )];
    Ok(())
}

/// Sets up a mixed batch with one valid request and one unknown source language request.
#[given(expr = "a batch with one valid request and one unknown source language request")]
fn mixed_batch(world: &mut Behavior) -> Result<(), String> {
    let rules = bdd::single_rule_map("r1", bdd::line_count_query()?)?;
    let good = bdd::given_request(rules.clone(), vec![("a.txt", "hello")]);
    let mut bad = bdd::given_request(rules, vec![("b.txt", "world")]);
    bad.language = QueryLanguage::Named(bdd::language_name("missing"));
    world.query_requests = vec![good, bad];
    Ok(())
}

/// Sets up a query harness with a broken rule and a spanned refusal callback.
#[given(expr = "a query harness with a broken rule and a spanned refusal callback")]
fn broken_rule_spanned(world: &mut Behavior) -> Result<(), String> {
    let rules = bdd::single_rule_map("bad", bdd::broken_query()?)?;
    world.query_requests = vec![bdd::given_request(rules, vec![("a.txt", "abc")])];
    world.spanned_refusal = Some(RefusalAttribution::Spanned(bdd::syntax_refusal(
        "syntax error",
        0_usize,
        4_usize,
    )));
    Ok(())
}

/// Primes a query harness with one completed cold run.
#[given(expr = "a query harness primed with one completed cold run")]
fn primed_cold_run(world: &mut Behavior) -> Result<(), String> {
    let rules = bdd::single_rule_map("r1", bdd::line_count_query()?)?;
    world.query_requests = vec![bdd::given_request(
        rules,
        vec![("a.txt", "abc"), ("b.txt", "defgh")],
    )];
    super::bdd_query_run(world)?;
    assert!(
        matches!(world.query_results.first(), Some(Ok(_))),
        "cold priming run must succeed, got {:?}",
        world.query_results.first()
    );
    if let Some(Ok(cold)) = world.query_results.first() {
        world.cold_rows = cold.rows.clone();
    }
    assert_eq!(world.cold_rows.len(), 2_usize, "cold run emits 2 rows");
    Ok(())
}

/// Sets up a query harness with an empty given corpus.
#[given(expr = "a query harness with an empty given corpus")]
fn empty_given_corpus(world: &mut Behavior) -> Result<(), String> {
    let rules = bdd::single_rule_map("r1", bdd::line_count_query()?)?;
    world.query_requests = vec![bdd::given_request(rules, Vec::new())];
    Ok(())
}

/// Sets up a query harness configured to report syntax skips and partial unknowns.
#[given(expr = "a query harness configured to report syntax skips and partial unknowns")]
fn syntax_skips_harness(world: &mut Behavior) -> Result<(), String> {
    let rules = bdd::single_rule_map("r1", bdd::line_count_query()?)?;
    world.query_requests = vec![bdd::given_request(
        rules,
        vec![("a.txt", "bad"), ("b.txt", "ok")],
    )];
    world.scan_mode = BddScanMode::SyntaxRejectedAndPartial;
    Ok(())
}

/// Sets up a query harness backed by an unreadable cache store.
#[given(expr = "a query harness backed by an unreadable cache store")]
fn unreadable_cache(world: &mut Behavior) -> Result<(), String> {
    let rules = bdd::single_rule_map("r1", bdd::line_count_query()?)?;
    world.query_requests = vec![bdd::given_request(rules, vec![("a.txt", "abc")])];
    world.unreadable_cache = true;
    Ok(())
}

/// Sets up a query harness backed by an unavailable scheduler.
#[given(expr = "a query harness backed by an unavailable scheduler")]
fn unavailable_scheduler(world: &mut Behavior) -> Result<(), String> {
    let rules = bdd::single_rule_map("r1", bdd::line_count_query()?)?;
    world.query_requests = vec![bdd::given_request(rules, vec![("a.txt", "abc")])];
    world.fail_scheduler = true;
    Ok(())
}

/// Extracts numeric subject values from emitted rows in emitted order.
fn emitted_numbers(rows: &[QueryRow]) -> Vec<i64> {
    rows.iter()
        .filter_map(|row| match row.subject {
            QuerySlot::Value(QueryCell::Number(QueryNumber(num))) => Some(num),
            QuerySlot::Value(_) | QuerySlot::Nothing => None,
        })
        .collect()
}

/// Executes the staged batch through `QueryUseCase::query`.
#[when(expr = "query runs the batch")]
fn run_batch(world: &mut Behavior) -> Result<(), String> {
    super::bdd_query_run(world)
}

/// Reruns the unchanged request on a fresh use case sharing the cache.
#[when(expr = "query reruns the unchanged request on a fresh use case sharing the cache")]
fn rerun_unchanged(world: &mut Behavior) -> Result<(), String> {
    super::bdd_query_run(world)
}

/// Reruns the request after editing one file.
#[when(expr = "query reruns after editing one file")]
fn rerun_edited(world: &mut Behavior) -> Result<(), String> {
    let rules = bdd::single_rule_map("r1", bdd::line_count_query()?)?;
    world.query_requests = vec![bdd::given_request(
        rules,
        vec![("a.txt", "abc"), ("b.txt", "defgh12345")],
    )];
    super::bdd_query_run(world)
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
        let expected = bdd::syntax_refusal("syntax error", 0_usize, 4_usize);
        assert_eq!(*refused, expected, "spanned refusal must match verbatim");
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
                .is_some_and(|unknown| unknown.detail.0.contains("incomplete facts")),
            "partial unknown detail must propagate verbatim"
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

/// Configures a rows harness within memory budget emitting 3 rows per file.
#[given(expr = "a rows harness within budget emitting 3 rows per file")]
fn within_budget(world: &mut Behavior) -> Result<(), String> {
    world.rows_files = vec!["a.txt".to_owned()];
    world.rows_per_file = 3_usize;
    world.rows_budget = Some(Ok(1000_u64));
    world.rows_resident = Some(Ok(200_u64));
    world.rows_queries = BddRowsQueries(vec![bdd::line_count_query()?]);
    world.rows_headings = vec![Ok(vec![ColumnName::from("line_count".to_owned())])];
    Ok(())
}

/// Configures a rows harness whose resident memory exceeds its budget.
#[given(expr = "a rows harness whose resident memory exceeds its budget")]
fn over_budget(world: &mut Behavior) -> Result<(), String> {
    world.rows_files = vec!["a.txt".to_owned()];
    world.rows_per_file = 1_usize;
    world.rows_budget = Some(Ok(500_u64));
    world.rows_resident = Some(Ok(900_u64));
    world.rows_queries = BddRowsQueries(vec![bdd::line_count_query()?]);
    world.rows_headings = vec![Ok(vec![ColumnName::from("line_count".to_owned())])];
    Ok(())
}

/// Configures a rows harness where the second query is refused by headings.
#[given(expr = "a rows harness where the second of two queries is refused by headings")]
fn second_refused(world: &mut Behavior) -> Result<(), String> {
    world.rows_files = vec!["a.txt".to_owned()];
    world.rows_per_file = 1_usize;
    world.rows_budget = Some(Ok(1000_u64));
    world.rows_resident = Some(Ok(100_u64));
    world.rows_queries = BddRowsQueries(vec![bdd::line_count_query()?, bdd::line_count_query()?]);
    world.rows_headings = vec![
        Ok(vec![ColumnName::from("line_count".to_owned())]),
        Err("invalid projection".to_owned()),
    ];
    Ok(())
}

/// Configures a rows harness with zero files and checked `line_count` heading.
#[given(expr = "a rows harness with zero files and heading line_count")]
fn zero_files(world: &mut Behavior) -> Result<(), String> {
    world.rows_files = Vec::new();
    world.rows_per_file = 0_usize;
    world.rows_budget = Some(Ok(1000_u64));
    world.rows_resident = Some(Ok(100_u64));
    world.rows_queries = BddRowsQueries(vec![bdd::line_count_query()?]);
    world.rows_headings = vec![Ok(vec![ColumnName::from("line_count".to_owned())])];
    Ok(())
}

/// Configures a rows harness whose memory probe is unreadable.
#[given(expr = "a rows harness whose memory probe is unreadable")]
fn unreadable_memory(world: &mut Behavior) -> Result<(), String> {
    world.rows_files = vec!["a.txt".to_owned()];
    world.rows_per_file = 1_usize;
    world.rows_budget = Some(Err("mem probe failed".to_owned()));
    world.rows_resident = Some(Ok(0_u64));
    world.rows_queries = BddRowsQueries(vec![bdd::line_count_query()?]);
    world.rows_headings = vec![Ok(vec![ColumnName::from("line_count".to_owned())])];
    Ok(())
}

/// Executes the staged `rows` request with `limit`.
#[when(expr = "rows runs with limit {int}")]
fn run_rows(world: &mut Behavior, limit: usize) -> Result<(), String> {
    world.rows_limit = MaxRows::from(limit);
    super::bdd_rows_run(world)
}

/// Verifies `total` and `shown` row counts on a successful report.
#[then(expr = "rows succeeds with total {int} and shown {int}")]
fn check_totals(world: &mut Behavior, total: usize, shown: usize) {
    let report = world.rows_result.as_ref().and_then(|res| res.as_ref().ok());
    assert!(report.is_some(), "rows must succeed");
    if let Some(rep) = report {
        assert_eq!(rep.total, bdd::row_count(total), "total mismatch");
        assert_eq!(rep.shown, bdd::row_count(shown), "shown mismatch");
    }
}

/// Verifies `QueryError::MemoryBudgetExceeded`.
#[then(expr = "rows fails with MemoryBudgetExceeded")]
fn check_over_budget(world: &mut Behavior) {
    assert!(
        matches!(
            world.rows_result,
            Some(Err(QueryError::MemoryBudgetExceeded { .. }))
        ),
        "rows must fail with MemoryBudgetExceeded"
    );
}

/// Verifies rule-2 refusal wording and confirms memory was never probed.
#[then(expr = "rows fails with Query naming rule 2 and never reads memory")]
fn check_rule_two_refusal(world: &mut Behavior) {
    assert_eq!(
        world.rows_result,
        Some(Err(QueryError::Query {
            reason: "rule `2`: invalid projection".to_owned(),
        })),
        "second refused query must name rule 2"
    );
    assert_eq!(
        world.rows_memory_budget_calls, 0_usize,
        "memory must not be probed after heading refusal"
    );
}

/// Verifies checked headings are preserved when zero rows are emitted.
#[then(expr = "rows succeeds with headings line_count, line, column and total 0")]
fn check_zero_row_headings(world: &mut Behavior) {
    let report = world.rows_result.as_ref().and_then(|res| res.as_ref().ok());
    assert!(report.is_some(), "zero-row rows call must succeed");
    if let Some(rep) = report {
        assert_eq!(
            rep.columns,
            vec![
                ColumnName::from("line_count".to_owned()),
                ColumnName::from("line".to_owned()),
                ColumnName::from("column".to_owned()),
            ],
            "checked headings must survive zero rows"
        );
        assert_eq!(rep.total, bdd::row_count(0_usize), "total must be zero");
    }
}

/// Verifies `QueryError::Io` naming `FailedPort::Memory`.
#[then(expr = "rows fails with QueryError Io for Memory")]
fn check_memory_io(world: &mut Behavior) {
    assert!(
        matches!(
            world.rows_result,
            Some(Err(QueryError::Io {
                what: FailedPort::Memory,
                ..
            }))
        ),
        "memory failure must map to QueryError::Io(FailedPort::Memory)"
    );
}
