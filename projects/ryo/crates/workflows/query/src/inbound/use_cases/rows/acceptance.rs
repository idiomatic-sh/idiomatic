//! Cucumber acceptance steps for the `rows` use case.
use super::Behavior;
use cucumber::{given, then, when};
use ryo_query::outbound::memory::types::MemoryFailure;
use ryo_query::{
    Heading, MemoryBytes, MemoryError, Message, Port, QueryHeadingsError, RowLimit, RowsError,
};
use ryo_table::table::types::RowCount;

/// Configures a rows harness within memory budget emitting 3 rows per file.
#[given(expr = "a rows harness within budget emitting 3 rows per file")]
fn within_budget(world: &mut Behavior) {
    world.rows_files = vec!["a.txt".to_owned()];
    world.rows_per_file = 3_usize;
    world.rows_budget = Some(Ok(MemoryBytes::from(1000_u64)));
    world.rows_resident = Some(Ok(MemoryBytes::from(200_u64)));
    world.rows_queries = super::line_count_query().into_iter().collect();
    world.rows_headings = vec![Ok(vec![Heading::from("line_count")])];
}

/// Configures a rows harness whose resident memory exceeds its budget.
#[given(expr = "a rows harness whose resident memory exceeds its budget")]
fn over_budget(world: &mut Behavior) {
    world.rows_files = vec!["a.txt".to_owned()];
    world.rows_per_file = 1_usize;
    world.rows_budget = Some(Ok(MemoryBytes::from(500_u64)));
    world.rows_resident = Some(Ok(MemoryBytes::from(900_u64)));
    world.rows_queries = super::line_count_query().into_iter().collect();
    world.rows_headings = vec![Ok(vec![Heading::from("line_count")])];
}

/// Configures a rows harness where the second query is refused by headings.
#[given(expr = "a rows harness where the second of two queries is refused by headings")]
fn second_refused(world: &mut Behavior) {
    world.rows_files = vec!["a.txt".to_owned()];
    world.rows_per_file = 1_usize;
    world.rows_budget = Some(Ok(MemoryBytes::from(1000_u64)));
    world.rows_resident = Some(Ok(MemoryBytes::from(100_u64)));
    world.rows_queries = super::line_count_query()
        .into_iter()
        .chain(super::line_count_query())
        .collect();
    world.rows_headings = vec![
        Ok(vec![Heading::from("line_count")]),
        Err(QueryHeadingsError::Refused {
            reason: Message::from("invalid projection"),
        }),
    ];
}

/// Configures a rows harness with zero files and checked `line_count` heading.
#[given(expr = "a rows harness with zero files and heading line_count")]
fn zero_files(world: &mut Behavior) {
    world.rows_files = Vec::new();
    world.rows_per_file = 0_usize;
    world.rows_budget = Some(Ok(MemoryBytes::from(1000_u64)));
    world.rows_resident = Some(Ok(MemoryBytes::from(100_u64)));
    world.rows_queries = super::line_count_query().into_iter().collect();
    world.rows_headings = vec![Ok(vec![Heading::from("line_count")])];
}

/// Configures a rows harness whose memory probe is unreadable.
#[given(expr = "a rows harness whose memory probe is unreadable")]
fn unreadable_memory(world: &mut Behavior) {
    world.rows_files = vec!["a.txt".to_owned()];
    world.rows_per_file = 1_usize;
    world.rows_budget = Some(Err(MemoryError::Unreadable {
        reason: MemoryFailure::from("mem probe failed".to_owned()),
    }));
    world.rows_resident = Some(Ok(MemoryBytes::from(0_u64)));
    world.rows_queries = super::line_count_query().into_iter().collect();
    world.rows_headings = vec![Ok(vec![Heading::from("line_count")])];
}

/// Executes the staged `rows` request with `limit`.
#[when(expr = "rows runs with limit {int}")]
fn run_rows(world: &mut Behavior, limit: usize) {
    world.rows_limit = RowLimit::from(limit);
    super::bdd_rows_run(world);
}

/// Verifies `total` and `shown` row counts on a successful report.
#[then(expr = "rows succeeds with total {int} and shown {int}")]
fn check_totals(world: &mut Behavior, total: usize, shown: usize) {
    let report = world.rows_result.as_ref().and_then(|res| res.as_ref().ok());
    assert!(report.is_some(), "rows must succeed");
    if let Some(rep) = report {
        assert_eq!(rep.total, RowCount::from(total), "total mismatch");
        assert_eq!(rep.shown, RowCount::from(shown), "shown mismatch");
    }
}

/// Verifies `RowsError::MemoryBudgetExceeded`.
#[then(expr = "rows fails with MemoryBudgetExceeded")]
fn check_over_budget(world: &mut Behavior) {
    assert!(
        matches!(
            world.rows_result,
            Some(Err(RowsError::MemoryBudgetExceeded { .. }))
        ),
        "rows must fail with MemoryBudgetExceeded"
    );
}

/// Verifies rule-2 refusal wording and confirms memory was never probed.
#[then(expr = "rows fails with Query naming rule 2 and never reads memory")]
fn check_rule_two_refusal(world: &mut Behavior) {
    assert_eq!(
        world.rows_result,
        Some(Err(RowsError::Query {
            reason: Message::from("rule `2`: invalid projection"),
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
                Heading::from("line_count"),
                Heading::from("line"),
                Heading::from("column"),
            ],
            "checked headings must survive zero rows"
        );
        assert_eq!(rep.total, RowCount::from(0_usize), "total must be zero");
    }
}

/// Verifies `RowsError::Io` naming `Port::Memory`.
#[then(expr = "rows fails with RunError Io for Memory")]
fn check_memory_io(world: &mut Behavior) {
    assert!(
        matches!(
            world.rows_result,
            Some(Err(RowsError::Io {
                what: Port::Memory,
                ..
            }))
        ),
        "memory failure must map to RowsError::Io(Port::Memory)"
    );
}
