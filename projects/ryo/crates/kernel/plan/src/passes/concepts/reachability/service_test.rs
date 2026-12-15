//! Unit tests for multiplicity blindness and semijoin source analysis.
use super::interface::ReachabilityServicePort;
use crate::cases::{TestEventLog, count_enters, count_leaves};
use crate::expansion::interface::{ExpandRequest, ExpansionServicePort as _};
use crate::expansion::service as expansion;
use crate::lower_fixture;
use crate::passes::concepts::plan_expressions;
use crate::passes::concepts::reachability::types::{
    JoinTestPolicy, KeptSource, MultiplicityView, ProbePatch, RowBehavior, Worked,
};
use instrumentation::Off;
use ryo_operators::{
    OperatorCall, OperatorCatalogService, OperatorItems, SourceOrdinal, StepNumber,
};
use ryo_relations::CatalogService;

#[test]
fn kept_source_and_multiplicity_view_identify_semijoin_candidates() {
    let log = TestEventLog::default();
    check(
        &super::factory::new(log.clone(), plan_expressions::factory::new(log.clone())),
        &log,
    );
}

fn check(owner: &impl ReachabilityServicePort, log: &TestEventLog) {
    let query = "let a = select id, file, span from \"syntax-tree\";\n\
                 let b = select id from \"syntax-tree\";\n\
                 let j = select a.id as id, a.file as file, a.span as span from a as a join b as b on a.id = b.id;\n\
                 let p = project(from=j, columns=[\"id\", \"file\", \"span\"]);\n\
                 emit p subject \"file\" key(\"span\");";
    let pack = lower_fixture::single_pack("r0", query);
    let ops = OperatorCatalogService::new(OperatorItems::all(), Off);
    let expanded = lower_fixture::expansion(CatalogService, ops, Off).expand(ExpandRequest {
        pack: &pack,
        hosted: &[],
        declared: &[],
        bound_observations: &[],
    });
    let all = expansion::calls(&expanded.steps);
    let (join_idx, select) = all
        .iter()
        .enumerate()
        .find_map(|(pos, call)| {
            if let OperatorCall::Select(sel) = call
                && sel.sources.len() == 2
            {
                Some((pos, sel))
            } else {
                None
            }
        })
        .expect("two-source select");

    let point = "ryo_plan::passes::concepts::reachability::service::find_probes";
    assert_eq!(count_enters(&log.events(), point), 0);
    assert_eq!(
        owner.find_probes(&expanded.steps),
        [ProbePatch {
            step: StepNumber::from(join_idx),
            probed: SourceOrdinal::from(1_usize)
        }]
    );
    assert_eq!(count_enters(&log.events(), point), 1);
    assert_eq!(count_leaves(&log.events(), point), 1);
    assert_eq!(
        owner.kept_source(select, JoinTestPolicy::Required),
        Some(KeptSource::First)
    );
    assert_eq!(
        owner.probed_source(KeptSource::First),
        SourceOrdinal::from(1_usize)
    );
    let mut memo = vec![Worked::Open; all.len()];
    assert_eq!(
        owner.multiplicity_view(&expanded.steps, &mut memo, StepNumber::from(join_idx)),
        MultiplicityView::Blind
    );
    assert_eq!(owner.row_behavior(&all[join_idx]), RowBehavior::Other);
}
