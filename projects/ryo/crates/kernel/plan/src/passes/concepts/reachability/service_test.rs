//! Unit tests for multiplicity blindness and semijoin source analysis.
use crate::cases::{TestEventLog, count_enters, count_leaves};
use crate::expansion::interface::{Expand as _, ExpandRequest};
use crate::expansion::service as expansion;
use crate::lower_fixture;
use crate::passes::concepts::reachability::service as reachability;
use crate::passes::concepts::reachability::service::{
    SemijoinAnalysis, multiplicity_view, probed_source, row_behavior,
};
use crate::passes::concepts::reachability::types::{
    JoinTestPolicy, KeptSource, MultiplicityView, RowBehavior, Worked,
};
use instrumentation::Off;
use ryo_operators::{
    OperatorCall, OperatorCatalogService, OperatorItems, SourceOrdinal, StepNumber,
};
use ryo_relations::CatalogService;

#[test]
fn kept_source_and_multiplicity_view_identify_semijoin_candidates() {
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
    let log = TestEventLog::default();
    let owner = SemijoinAnalysis::new(log.clone());
    let point = "ryo_plan::passes::concepts::reachability::service::find_probes";
    assert_eq!(count_enters(&log.events(), point), 0);
    let probes = owner.find_probes(&expanded.steps);
    let [probe] = probes.as_slice() else {
        panic!("one eligible probe")
    };
    assert_eq!(probe.step, StepNumber::from(join_idx));
    assert_eq!(probe.probed, SourceOrdinal::from(1_usize));
    assert_eq!(count_enters(&log.events(), point), 1);
    assert_eq!(count_leaves(&log.events(), point), 1);
    let kept = reachability::kept_source(select, JoinTestPolicy::Required).expect("kept source");
    assert_eq!(kept, KeptSource::First);
    assert_eq!(probed_source(kept), SourceOrdinal::from(1_usize));
    let mut memo = vec![Worked::Open; all.len()];
    assert_eq!(
        multiplicity_view(&expanded.steps, &mut memo, StepNumber::from(join_idx)),
        MultiplicityView::Blind
    );
    assert_eq!(row_behavior(&all[join_idx]), RowBehavior::Other);
}
