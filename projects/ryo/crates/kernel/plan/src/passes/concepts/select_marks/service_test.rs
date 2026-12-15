//! Unit tests for semijoin, count, and scalar predicate pushdown select marks.

use crate::cases::{LogEvent, TestEventLog};
use crate::expansion::interface::{Expand as _, ExpandRequest};
use crate::expansion::service::calls;
use crate::lower::service_test::lower_fixture::single_pack;
use crate::passes::concepts::expressions::service::FilterExpressions;
use crate::passes::concepts::select_marks::service::{SelectMarks, flatten_unions, mark_counts};
use instrumentation::Off;
use ryo_operators::{OperatorCall, OperatorCatalogService, ProbeMark};
use ryo_relations::CatalogService;

#[test]
fn select_marks_marks_semijoin_and_pushdown() {
    let query = "let a = select id, file, span from \"syntax-tree\";\n\
                 let b = select id from \"syntax-tree\";\n\
                 let j = select a.id as id, a.file as file, a.span as span from a as a join b as b on a.id = b.id;\n\
                 let p = project(from=j, columns=[\"id\", \"file\", \"span\"]);\n\
                 emit p subject \"file\" key(\"span\");";
    let pack = single_pack("r0", query);
    let ops = OperatorCatalogService::new(ryo_operators::OperatorItems::all(), Off);
    let mut expanded =
        crate::lower::service_test::lower_fixture::expansion(CatalogService, ops, Off).expand(
            ExpandRequest {
                pack: &pack,
                hosted: &[],
                declared: &[],
                bound_observations: &[],
            },
        );
    let log = TestEventLog::default();
    let marks = SelectMarks::new(log.clone());
    assert_eq!(log.events(), Vec::<LogEvent>::new());
    marks.mark_semijoins(&mut expanded.steps);
    assert_eq!(log.events(), semijoin_events(1));
    assert_eq!(mark_counts(&mut expanded.steps).0, 0);
    assert_eq!(
        FilterExpressions::new(Off)
            .mark_pushdowns(&mut expanded.steps)
            .0,
        0
    );
    assert!(calls(&expanded.steps).iter().any(|call| matches!(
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
    let pack = single_pack("r0", query);
    let ops = OperatorCatalogService::new(ryo_operators::OperatorItems::all(), Off);
    let mut expanded =
        crate::lower::service_test::lower_fixture::expansion(CatalogService, ops, Off).expand(
            ExpandRequest {
                pack: &pack,
                hosted: &[],
                declared: &[],
                bound_observations: &[],
            },
        );
    let log = TestEventLog::default();
    SelectMarks::new(log.clone()).mark_semijoins(&mut expanded.steps);
    assert_eq!(log.events(), semijoin_events(0));
    let filter_log = TestEventLog::default();
    let filters = FilterExpressions::new(filter_log.clone());
    let point = "ryo_plan::passes::concepts::expressions::service::mark_pushdowns";
    assert_eq!(filter_log.events(), Vec::<LogEvent>::new());
    assert_eq!(filters.mark_pushdowns(&mut expanded.steps).0, 1);
    assert_eq!(crate::cases::count_enters(&filter_log.events(), point), 1);
    assert_eq!(crate::cases::count_leaves(&filter_log.events(), point), 1);
    assert!(calls(&expanded.steps).iter().any(|call| matches!(
        call,
        OperatorCall::Select(select) if matches!(select.probe, ProbeMark::Filtered(_))
    )));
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
    let pack = single_pack("r0", query);
    let ops = OperatorCatalogService::new(ryo_operators::OperatorItems::all(), Off);
    let mut expanded =
        crate::lower::service_test::lower_fixture::expansion(CatalogService, ops, Off).expand(
            ExpandRequest {
                pack: &pack,
                hosted: &[],
                declared: &[],
                bound_observations: &[],
            },
        );
    assert!(flatten_unions(&mut expanded.steps).0 >= 2);
    let top_union = calls(&expanded.steps)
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
