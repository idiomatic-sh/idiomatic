//! Unit tests for cut-boundary single-source selection pushdown.

use crate::cases;
use crate::cases::{ALPHA_ROOT_QUERY, TestEventLog, count_enters, count_leaves};
use crate::cases_test::graph as setup;
use crate::cases_test::lower_fixture;
use crate::cases_test::lower_fixture::pack_rule;
use crate::expansion::interface::{ExpandRequest, ExpansionServicePort as _};
use crate::lower::interface::LowerServicePort as _;
use crate::lower::types::BindingNumber;
use crate::lower::types::BindingSlice;
use crate::lower::types::LowerRequest;
use crate::lower::types::PackPrograms;
use crate::partition::concepts::pushdown::interface::PushdownServicePort;
use crate::partition::types::{RuleCut, RuleSlice};
use crate::passes::interface::PassesServicePort as _;
use instrumentation::Off;
use ryo_operators::operands::types::ProbeMark;
use ryo_operators::operands::types::RowCondition;
use ryo_operators::operator_catalog::types::OperatorCall;
use ryo_operators::prepare::types::RuleOrdinal;
use ryo_operators::prepare::types::StepScope;
use ryo_plan::lower::types::StepNodes;

use ryo_table::table::types::Count;
use ryo_tree::tree_read::types::Presence;

#[test]
fn pushdown_cut_filters_is_noop_on_file_local_query() {
    let log = TestEventLog::default();
    let point = "ryo_plan::partition::concepts::pushdown::service::pushdown_cut_filters";
    assert_eq!(count_enters(&log.events(), point), 0);
    check(&super::factory::new(
        crate::expansion::concepts::state::factory::new(log.clone()),
        setup::columns(log.clone()),
        setup::origin(log.clone()),
        log.clone(),
        setup::locality(log.clone()),
    ));
    assert_eq!(count_enters(&log.events(), point), 1);
    assert_eq!(count_leaves(&log.events(), point), 1);
}

fn check(service: &impl PushdownServicePort) {
    let pack = lower_fixture::single_pack("local-only", ALPHA_ROOT_QUERY);
    let mut expanded =
        setup::expansion(setup::relations(Off), setup::operators(Off), Off).expand(ExpandRequest {
            pack: &pack,
            hosted: &[],
            declared: &[],
            bound_observations: &[],
        });
    let mut emit = expanded.rules[0].emit.clone();
    assert_eq!(
        service.pushdown_cut_filters(&mut expanded.steps, RuleOrdinal::from(0_u32), &mut emit),
        Presence::Absent
    );
}

#[test]
fn pushes_single_source_equality_in_or_and_glob_any_across_cut() {
    let service = lower_fixture::lower_service();
    let kinds = cases::sample_kinds();
    let query = "\
let nodes = select id, file, span, kind, text from \"syntax-tree\";
let deps = select source, target, span from \"source-dependency\";
let joined = select l.id, l.file, l.span, r.target from nodes as l join deps as r on l.file = r.source where glob_any(l.kind, \"{alpha-root,alpha-item}\") and (l.text = \"a\" or l.text = \"b\") and l.kind in [\"alpha-root\", \"alpha-item\"];
emit joined subject \"file\" key(\"span\");";

    let plan = service.lower(LowerRequest {
        packs: &[lower_fixture::single_pack("push-filters", query)],
        hosted: &[],
        declared: &[],
        kinds: &kinds,
    });
    assert!(plan.unplanned.is_empty(), "{:?}", plan.unplanned);
    let rule = &plan.rules[0];
    let RuleCut::Split(cut) = &rule.cut else {
        panic!("expected Split cut, got {:?}", rule.cut);
    };
    assert_eq!(cut.crossing.len(), 1);
    let crossing_step = cut.crossing[0].step;
    let Some(OperatorCall::Select(pushed)) = rule.steps.get(usize::from(crossing_step)) else {
        panic!("expected crossing step to be a pushed Select");
    };
    assert_eq!(pushed.sources.len(), 1);
    assert!(
        matches!(pushed.condition, RowCondition::Tested(_)),
        "pushed local select must carry the factored single-source predicates"
    );
    assert_eq!(
        rule.scopes[usize::from(crossing_step)],
        StepScope::PerFile,
        "pushed filter must execute PerFile"
    );
    let wide_select = rule
        .steps
        .iter()
        .enumerate()
        .find_map(|(idx, call)| {
            if let OperatorCall::Select(sel) = call
                && rule.scopes[idx] == StepScope::CrossFile
                && sel.sources.len() == 2
            {
                Some(sel)
            } else {
                None
            }
        })
        .expect("cross-file join select");
    assert_eq!(wide_select.sources.len(), 2);
    assert_eq!(wide_select.sources[0].step, crossing_step);
}

#[test]
fn self_join_pushes_each_alias_independently_without_conflation() {
    let service = lower_fixture::lower_service();
    let kinds = cases::sample_kinds();
    // Self-join on non-anchoring `text` across two aliases of `syntax-tree` is CrossFile.
    let query = "\
let nodes = select id, file, span, kind, text from \"syntax-tree\";
let pairs = select l.id, l.file, l.span, r.id as other_id from nodes as l join nodes as r on l.text = r.text where l.kind = \"alpha-root\" and r.kind = \"alpha-item\";
emit pairs subject \"file\" key(\"span\");";

    let plan = service.lower(LowerRequest {
        packs: &[lower_fixture::single_pack("self-join", query)],
        hosted: &[],
        declared: &[],
        kinds: &kinds,
    });
    assert!(plan.unplanned.is_empty(), "{:?}", plan.unplanned);
    let rule = &plan.rules[0];
    let RuleCut::Split(cut) = &rule.cut else {
        panic!("expected Split cut, got {:?}", rule.cut);
    };
    assert_eq!(
        cut.crossing.len(),
        2,
        "each self-join alias with a distinct predicate must produce its own local crossing"
    );
    let left_cross = cut.crossing[0].step;
    let right_cross = cut.crossing[1].step;
    assert_ne!(left_cross, right_cross);
    assert!(matches!(
        rule.steps[usize::from(left_cross)],
        OperatorCall::Select(_)
    ));
    assert!(matches!(
        rule.steps[usize::from(right_cross)],
        OperatorCall::Select(_)
    ));
}

#[test]
fn refuses_pushdown_for_fallible_regex_and_counted_selects() {
    let service = lower_fixture::lower_service();
    let kinds = cases::sample_kinds();

    // 1. Fallible regex (`matches`) in the outer select must NOT push predicates across the cut.
    let regex_query = "\
let nodes = select id, file, span, kind, text from \"syntax-tree\";
let deps = select source, target, span from \"source-dependency\";
let joined = select l.id, l.file, l.span, r.target from nodes as l join deps as r on l.file = r.source where l.kind = \"alpha-root\" and matches(l.text, \"[\");
emit joined subject \"file\" key(\"span\");";
    let regex_plan = service.lower(LowerRequest {
        packs: &[lower_fixture::single_pack("regex-refuse", regex_query)],
        hosted: &[],
        declared: &[],
        kinds: &kinds,
    });
    assert!(
        regex_plan.unplanned.is_empty(),
        "{:?}",
        regex_plan.unplanned
    );
    let RuleCut::Split(regex_cut) = &regex_plan.rules[0].cut else {
        panic!("expected Split cut");
    };
    for crossing in &regex_cut.crossing {
        let call = &regex_plan.rules[0].steps[usize::from(crossing.step)];
        if let OperatorCall::Select(sel) = call {
            assert!(
                matches!(sel.condition, RowCondition::Every),
                "must not push predicates out of a select containing fallible matches()"
            );
        }
    }

    // 2. CountMark::Counted select (feeding non-distinct group-count) must NOT push predicates.
    let counted_query = "\
let nodes = select id, file, span, kind from \"syntax-tree\";
let deps = select source, target, span from \"source-dependency\";
let joined = select l.file, l.span from nodes as l join deps as r on l.file = r.source where l.kind = \"alpha-root\";
let counts = group-count(from=joined, keys=[\"file\"], count=\"n\");
emit counts subject \"file\" key(\"n\");";
    let counted_plan = service.lower(LowerRequest {
        packs: &[lower_fixture::single_pack("counted-refuse", counted_query)],
        hosted: &[],
        declared: &[],
        kinds: &kinds,
    });
    assert!(
        counted_plan.unplanned.is_empty(),
        "{:?}",
        counted_plan.unplanned
    );
    let RuleCut::Split(counted_cut) = &counted_plan.rules[0].cut else {
        panic!("expected Split cut");
    };
    for crossing in &counted_cut.crossing {
        let call = &counted_plan.rules[0].steps[usize::from(crossing.step)];
        if let OperatorCall::Select(sel) = call {
            assert!(
                matches!(sel.condition, RowCondition::Every),
                "must not push predicates out of a CountMark::Counted select"
            );
        }
    }
}

#[test]
fn identical_pushed_filters_deduplicate_across_rules_in_logical_merge() {
    let service = lower_fixture::lower_service();
    let kinds = cases::sample_kinds();
    let q0 = "\
let n0 = select id, file, span, kind from \"syntax-tree\";
let d0 = select source, target, span from \"source-dependency\";
let j0 = select a.id, a.file, a.span, b.target from n0 as a join d0 as b on a.file = b.source where a.kind = \"alpha-root\";
emit j0 subject \"file\" key(\"span\");";
    let q1 = "\
let n1 = select id, file, span, kind from \"syntax-tree\";
let d1 = select source, target, span from \"source-dependency\";
let j1 = select x.id, x.file, x.span, y.target from n1 as x join d1 as y on x.file = y.source where x.kind = \"alpha-root\";
emit j1 subject \"file\" key(\"span\");";

    let pack = PackPrograms {
        rules: vec![pack_rule(0, "r0", q0), pack_rule(1, "r1", q1)],
        fragments: lower_fixture::parse_modules(&[]),
    };
    let plan = service.lower(LowerRequest {
        packs: &[pack],
        hosted: &[],
        declared: &[],
        kinds: &kinds,
    });
    assert!(plan.unplanned.is_empty(), "{:?}", plan.unplanned);
    let RuleCut::Split(cut0) = &plan.rules[0].cut else {
        panic!("expected Split cut for r0");
    };
    let RuleCut::Split(cut1) = &plan.rules[1].cut else {
        panic!("expected Split cut for r1");
    };
    let cross0 = cut0.crossing[0].step;
    let cross1 = cut1.crossing[0].step;

    let workers = [
        cases::worker_rule(0, 0, None, BindingSlice::Ordinary),
        cases::worker_rule(1, 1, None, BindingSlice::Ordinary),
    ];
    let merged = StepNodes::from(service.logical(&plan, &workers));
    let node0 = merged[(BindingNumber(Count::from(0_usize)), cross0)];
    let node1 = merged[(BindingNumber(Count::from(1_usize)), cross1)];
    assert_eq!(
        node0, node1,
        "identical pushed PerFile filters across rules must share one merged PlanNodeId"
    );
}

#[test]
fn pushes_probe_filtered_and_preserves_file_slice() {
    let service = lower_fixture::lower_service();
    let kinds = cases::sample_kinds();

    let filtered_probe_q = "\
let nodes = select id, file, span, kind from \"syntax-tree\";
let mods = select file, path from \"module-identity\";
let joined = select l.id, l.file, l.span, l.kind, r.path from nodes as l join mods as r on l.file = r.file;
let only_roots = select id, file, span, path from joined where kind = \"alpha-root\";
emit only_roots subject \"file\" key(\"span\");";
    let fp_pack = lower_fixture::single_pack("probe-filtered", filtered_probe_q);
    let mut fp_expanded = setup::expansion(setup::relations(Off), setup::operators(Off), Off)
        .expand(ExpandRequest {
            pack: &fp_pack,
            hosted: &[],
            declared: &[],
            bound_observations: &[],
        });
    setup::passes(Off).mark(&mut fp_expanded.steps);
    assert!(
        fp_expanded.steps[..].iter().any(|call| matches!(
            call,
            OperatorCall::Select(sel)
                if sel.sources.len() == 2 && matches!(sel.probe, ProbeMark::Filtered(_))
        )),
        "passes must mark the outer join with ProbeMark::Filtered before pushdown"
    );
    let mut fp_emit = fp_expanded.rules[0].emit.clone();
    assert_eq!(
        setup::pushdown(Off).pushdown_cut_filters(
            &mut fp_expanded.steps,
            RuleOrdinal::from(0_u32),
            &mut fp_emit
        ),
        Presence::Present
    );
    assert!(
        fp_expanded.steps[..].iter().any(|call| matches!(
            call,
            OperatorCall::Select(sel)
                if sel.sources.len() == 2 && sel.probe == ProbeMark::Unmarked
        )),
        "pushdown must fold cleared ProbeMark::Filtered back to ProbeMark::Unmarked"
    );

    let fp_plan = service.lower(LowerRequest {
        packs: &[fp_pack],
        hosted: &[],
        declared: &[],
        kinds: &kinds,
    });
    assert!(fp_plan.unplanned.is_empty(), "{:?}", fp_plan.unplanned);
    let RuleCut::Split(fp_cut) = &fp_plan.rules[0].cut else {
        panic!("expected Split cut");
    };
    let fp_cross = fp_cut.crossing[0].step;
    let Some(OperatorCall::Select(fp_pushed)) = fp_plan.rules[0].steps.get(usize::from(fp_cross))
    else {
        panic!("expected pushed Select crossing");
    };
    assert!(
        matches!(fp_pushed.condition, RowCondition::Tested(_)),
        "ProbeMark::Filtered single-source predicate must push across the cut"
    );
    assert!(
        matches!(fp_plan.rules[0].slice, RuleSlice::Sliced(_)),
        "file-keyed project relation rule must preserve RuleSlice::Sliced after pushdown"
    );
}

#[test]
fn pushes_probed_semijoin_predicates() {
    let service = lower_fixture::lower_service();
    let kinds = cases::sample_kinds();
    let probed_q = "\
let nodes = select id, file, span, kind from \"syntax-tree\";
let deps = select source, target, span from \"source-dependency\";
let joined = select l.id, l.file, l.span from nodes as l join deps as r on l.file = r.source where l.kind = \"alpha-root\";
emit joined subject \"file\" key(\"span\");";
    let probed_plan = service.lower(LowerRequest {
        packs: &[lower_fixture::single_pack("probe-semijoin", probed_q)],
        hosted: &[],
        declared: &[],
        kinds: &kinds,
    });
    assert!(
        probed_plan.unplanned.is_empty(),
        "{:?}",
        probed_plan.unplanned
    );
    let RuleCut::Split(probed_cut) = &probed_plan.rules[0].cut else {
        panic!("expected Split cut");
    };
    assert!(
        probed_plan.rules[0].steps.iter().any(|call| matches!(
            call,
            OperatorCall::Select(sel)
                if sel.sources.len() == 2 && matches!(sel.probe, ProbeMark::Probed(_))
        )),
        "outer join must carry ProbeMark::Probed"
    );
    let probed_cross = probed_cut.crossing[0].step;
    let Some(OperatorCall::Select(probed_pushed)) =
        probed_plan.rules[0].steps.get(usize::from(probed_cross))
    else {
        panic!("expected pushed Select crossing");
    };
    assert!(
        matches!(probed_pushed.condition, RowCondition::Tested(_)),
        "ProbeMark::Probed semijoin single-source predicate must push across the cut"
    );
}
