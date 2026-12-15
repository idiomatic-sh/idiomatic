//! Unit tests for semijoin, count, and scalar predicate pushdown select marks.
use super::interface::SelectMarksServicePort;
use crate::cases::{LogEvent, TestEventLog};
use crate::expansion::interface::{ExpandRequest, ExpansionServicePort as _};
use crate::expansion::service as expansion;
use crate::lower_fixture;
use crate::passes::concepts::plan_expressions::interface::PlanExpressionsServicePort as _;
use crate::passes::concepts::plan_expressions::types::MarkCount;
use crate::passes::concepts::{plan_expressions, reachability};

use instrumentation::Off;
use ryo_operators::{OperatorCall, OperatorCatalogService, OperatorItems, ProbeMark};
use ryo_relations::CatalogService;

#[test]
fn select_marks_marks_semijoin_and_pushdown() {
    let log = TestEventLog::default();
    let expressions = plan_expressions::factory::new(log.clone());
    let analysis = reachability::factory::new(log.clone(), expressions);
    check(
        &super::factory::new(TestEventLog::clone(&log), analysis),
        &log,
    );
}

fn check(owner: &impl SelectMarksServicePort, log: &TestEventLog) {
    let query = "let a = select id, file, span from \"syntax-tree\";\n\
                 let b = select id from \"syntax-tree\";\n\
                 let j = select a.id as id, a.file as file, a.span as span from a as a join b as b on a.id = b.id;\n\
                 let p = project(from=j, columns=[\"id\", \"file\", \"span\"]);\n\
                 emit p subject \"file\" key(\"span\");";
    let pack = lower_fixture::single_pack("r0", query);
    let ops = OperatorCatalogService::new(OperatorItems::all(), Off);
    let mut expanded = lower_fixture::expansion(CatalogService, ops, Off).expand(ExpandRequest {
        pack: &pack,
        hosted: &[],
        declared: &[],
        bound_observations: &[],
    });

    assert_eq!(log.events(), Vec::<LogEvent>::new());
    assert_eq!(owner.flatten_unions(&mut expanded.steps), MarkCount(0));
    let expected = semijoin_events(1);
    assert_eq!(log.events(), Vec::<LogEvent>::new());
    assert_ne!(log.events(), expected);
    owner.mark_semijoins(&mut expanded.steps);
    assert_eq!(log.events(), expected);
    assert_eq!(owner.mark_counts(&mut expanded.steps), MarkCount(0));
    assert_eq!(
        plan_expressions::factory::new(Off)
            .mark_pushdowns(&mut expanded.steps)
            .0,
        0
    );
    assert!(expansion::calls(&expanded.steps).iter().any(|call| matches!(
        call,
        OperatorCall::Select(select) if matches!(select.probe, ProbeMark::Probed(side) if usize::from(side) == 1)
    )));
}

#[test]
fn select_marks_pushes_consumer_filter_and_cross_equality_into_multikey_join() {
    let query = "let a = select id, file, span from \"syntax-tree\";\n\
                 let b = select id, file, kind from \"syntax-tree\";\n\
                 let j = select a.id as aid, b.id as bid, a.file as file, a.span as span, b.kind as kind \
                         from a as a join b as b on a.file = b.file;\n\
                 let f = select aid as id, file, span from j where aid = bid and kind = \"call\";\n\
                 emit f subject \"file\" key(\"span\");";
    let pack = lower_fixture::single_pack("r0", query);
    let ops = OperatorCatalogService::new(OperatorItems::all(), Off);
    let mut expanded = lower_fixture::expansion(CatalogService, ops, Off).expand(ExpandRequest {
        pack: &pack,
        hosted: &[],
        declared: &[],
        bound_observations: &[],
    });
    let log = TestEventLog::default();
    let expressions = plan_expressions::factory::new(log.clone());
    let analysis = reachability::factory::new(log.clone(), expressions);
    super::factory::new(log.clone(), analysis).mark_semijoins(&mut expanded.steps);
    assert_eq!(log.events(), semijoin_events(0));
    let filter_log = TestEventLog::default();
    let filters = plan_expressions::factory::new(filter_log.clone());
    let point = "ryo_plan::passes::concepts::expressions::service::mark_pushdowns";
    assert_eq!(filter_log.events(), Vec::<LogEvent>::new());
    assert_eq!(filters.mark_pushdowns(&mut expanded.steps).0, 1);
    assert_eq!(crate::cases::count_enters(&filter_log.events(), point), 1);
    assert_eq!(crate::cases::count_leaves(&filter_log.events(), point), 1);
    assert!(
        expansion::calls(&expanded.steps)
            .iter()
            .any(|call| matches!(
                call,
                OperatorCall::Select(select) if matches!(select.probe, ProbeMark::Filtered(_))
            ))
    );
}

#[test]
fn flatten_unions_collapses_single_consumer_chains_and_deduplicates_inputs() {
    let query = "let a = select id, file, span from \"syntax-tree\" where kind = \"a\";\n\
                 let b = select id, file, span from \"syntax-tree\" where kind = \"b\";\n\
                 let c = select id, file, span from \"syntax-tree\" where kind = \"c\";\n\
                 let u0 = union(left=a, right=b);\n\
                 let u1 = union(left=u0, right=c);\n\
                 let u2 = union(left=u1, right=a);\n\
                 emit u2 subject \"file\" key(\"span\");";
    let pack = lower_fixture::single_pack("r0", query);
    let ops = OperatorCatalogService::new(OperatorItems::all(), Off);
    let mut expanded = lower_fixture::expansion(CatalogService, ops, Off).expand(ExpandRequest {
        pack: &pack,
        hosted: &[],
        declared: &[],
        bound_observations: &[],
    });
    let expressions = plan_expressions::factory::new(Off);
    let analysis = reachability::factory::new(Off, expressions);
    let marks = super::factory::new(Off, analysis);
    assert!(marks.flatten_unions(&mut expanded.steps).0 >= 2);
    let top_union = expansion::calls(&expanded.steps)
        .iter()
        .rev()
        .find_map(|call| {
            if let OperatorCall::Union(args) = call {
                Some(args)
            } else {
                None
            }
        })
        .expect("flattened top union");
    // 3 unique inputs (a, b, c): left + right + 1 extra (duplicate `a` dropped).
    assert_eq!(top_union.extra.len(), 1);
}

/// Candidate analysis must be wholly inside the marking pass, including the no-op case.
fn semijoin_events(rows: u64) -> Vec<LogEvent> {
    let pass = "plan.passes.semijoins";
    let analysis = "ryo_plan::passes::concepts::reachability::service::find_probes";
    vec![
        LogEvent::Enter(pass.to_owned()),
        LogEvent::Enter(analysis.to_owned()),
        LogEvent::Leave {
            point: analysis.to_owned(),
            counts: Vec::new(),
        },
        LogEvent::Leave {
            point: pass.to_owned(),
            counts: vec![("rows_out".to_owned(), rows)],
        },
    ]
}
