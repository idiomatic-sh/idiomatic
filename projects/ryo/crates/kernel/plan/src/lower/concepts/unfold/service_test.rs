//! Unit tests for 1-to-1 base-projection unfolding.
use super::interface::UnfoldServicePort;
use crate::cases::{TestEventLog, count_enters, count_leaves};
use crate::expansion::types::{Steps, StepsInner};
use crate::lower::types::MergeKeys;
use ryo_plan::lower::types::StepNodes;
use ryo_relations::catalog::types::RelationLookup;

use crate::cases;
use crate::cases_test::lower_fixture;
use crate::cases_test::lower_fixture::pack_rule;
use crate::cases_test::prepare;
use crate::expansion::types::RuleEmit;
use crate::lower::interface::LowerServicePort as _;
use crate::lower::types::BindingNumber;
use crate::lower::types::BindingSlice;
use crate::lower::types::LogicalInputs;
use crate::lower::types::LowerRequest;
use crate::lower::types::PackPrograms;
use instrumentation::Off;
use ryo_operators::operands::types::RowCondition;
use ryo_operators::operator_catalog::types::OperatorCall;
use ryo_operators::prepare::interface::PrepareServicePort as _;
use ryo_operators::steps::types::StepNumber;
use ryo_symbols::intern::interface::InternServicePort;
use ryo_symbols::lookup::types::FrozenDictionary;
use ryo_table::table::schema::Shape;
use ryo_table::table::types::Count;
use std::collections::HashMap;

#[test]
fn unfold_base_projections_merges_helper_projected_and_direct_syntax_scans() {
    let r0 = "let nodes = select id, kind, file, span from \"syntax-tree\";\n\
              let hits = select id, file, span from nodes where kind = \"alpha-root\";\n\
              emit hits subject \"file\" key(\"span\");";
    let r1 = "let hits = select id, file, span from \"syntax-tree\" where kind = \"alpha-root\";\n\
              emit hits subject \"file\" key(\"span\");";

    let service = lower_fixture::lower_service();
    let pack = PackPrograms {
        rules: vec![pack_rule(0, "r0", r0), pack_rule(1, "r1", r1)],
        fragments: lower_fixture::parse_modules(&[]),
    };
    let plan = service.lower(LowerRequest {
        packs: &[pack],
        hosted: &[],
        declared: &[],
        kinds: &cases::sample_kinds(),
    });
    assert_eq!(plan.rules.len(), 2);
    let rules = [
        cases::worker_rule(0, 0, None, BindingSlice::Ordinary),
        cases::worker_rule(1, 1, None, BindingSlice::Ordinary),
    ];
    {
        let step_map = StepNodes::from(service.logical(&plan, &rules));
        let r0_emit = step_map[(
            BindingNumber(Count::from(0_usize)),
            match &plan.rules[0].emit {
                RuleEmit::Written(written) => written.step,
                RuleEmit::Unwritten => StepNumber::from(0_usize),
            },
        )];
        let r1_emit = step_map[(
            BindingNumber(Count::from(1_usize)),
            match &plan.rules[1].emit {
                RuleEmit::Written(written) => written.step,
                RuleEmit::Unwritten => StepNumber::from(0_usize),
            },
        )];
        assert_eq!(
            r0_emit, r1_emit,
            "unfolded helper-projected scan must merge identically with direct-base scan"
        );
    };
}

#[test]
fn unfold_base_projections_no_ops_on_empty_steps() {
    let log = TestEventLog::default();
    check(
        &super::factory::new(
            log.clone(),
            crate::lower::concepts::canonical::factory::new(log.clone()),
        ),
        &log,
    );
}
fn check(owner: &impl UnfoldServicePort, log: &TestEventLog) {
    let mut empty = Steps(StepsInner {
        calls: Vec::new(),
        inputs: Vec::new(),
        readers: Vec::new(),
        emitted: Vec::new(),
        emits: HashMap::new(),
        shapes: Vec::new(),
        bases: Vec::new(),
        unwritten: RuleEmit::Unwritten,
        empty_shape: Shape::from(Vec::new()),
        file_inventory: RelationLookup::NotARelation,
    });

    let point = "ryo_plan::lower::concepts::unfold::service::unfold_base_projections";
    assert_eq!(count_enters(&log.events(), point), 0);
    owner.unfold_base_projections(&mut empty, &[], &MergeKeys::default());
    assert_eq!(count_enters(&log.events(), point), 1);
    assert_eq!(count_leaves(&log.events(), point), 1);
    assert_eq!(empty.0.calls.len(), 0);
}

fn prepare_single_rule(query: &str) -> crate::lower::types::Plan {
    let service = lower_fixture::lower_service();
    let pack = PackPrograms {
        rules: vec![pack_rule(0, "r0", query)],
        fragments: lower_fixture::parse_modules(&[]),
    };
    let plan = service.lower(LowerRequest {
        packs: &[pack],
        hosted: &[],
        declared: &[],
        kinds: &cases::sample_kinds(),
    });
    assert!(plan.unplanned.is_empty(), "{:?}", plan.unplanned);
    assert_eq!(plan.rules.len(), 1);
    let rules = [cases::worker_rule(0, 0, None, BindingSlice::Ordinary)];
    let logical = service.logical(&plan, &rules);
    let inputs = LogicalInputs::from(&logical);
    let program = service.program(&inputs);
    let prep = prepare::preparation(Off);
    let mut dict = InternServicePort::layer(&prepare::symbols(Off), &FrozenDictionary::default());
    let _prepared = prep
        .prepare(&program, &[], &mut dict)
        .expect("rewritten plan must prepare cleanly");
    plan
}

#[test]
fn unfold_base_projections_eliminates_projections_feeding_joins_and_axis() {
    let query = "let locs = select id, span, \"start-line\" as line, file from \"source-location\";\n\
                 let locs2 = select id, line, file from locs;\n\
                 let tree = select id, file from \"syntax-tree\";\n\
                 let roots = select id, file, span from \"syntax-tree\" where kind = \"alpha-root\";\n\
                 let nexts = axis(from=roots, relation=\"syntax-child\", direction=next-sibling, domain=tree);\n\
                 let joined = select l.id as id, l.file as file, l.span as span, r.line as line from nexts as l join locs2 as r on l.related = r.id;\n\
                 emit joined subject \"file\" key(\"span\");";
    let plan = prepare_single_rule(query);
    let unfiltered_single_selects = plan.rules[0]
        .steps
        .iter()
        .filter(|call| {
            matches!(
                call,
                OperatorCall::Select(sel)
                    if sel.sources.len() == 1_usize && matches!(sel.condition, RowCondition::Every)
            )
        })
        .count();
    assert_eq!(
        unfiltered_single_selects, 0,
        "all 1-to-1 base projections feeding joins, transitive chains, and axis domain must unfold"
    );
}

#[test]
fn view_pushdown_eliminates_unfiltered_base_join_view() {
    let query = "let nodes = select id, kind, file, span from \"syntax-tree\";\n\
                 let children = select l.parent as parent, l.child as child, l.field as field, r.kind as kind, r.file as file, r.span as span from \"syntax-child\" as l join nodes as r on l.parent = r.id;\n\
                 let filtered = select parent, child, file, span from children where kind = \"alpha-root\" and field = \"body\";\n\
                 emit filtered subject \"file\" key(\"span\");";
    let plan = prepare_single_rule(query);
    let two_source_selects: Vec<_> = plan.rules[0]
        .steps
        .iter()
        .filter_map(|call| {
            if let OperatorCall::Select(sel) = call
                && sel.sources.len() == 2_usize
            {
                Some(sel)
            } else {
                None
            }
        })
        .collect();
    assert_eq!(
        two_source_selects.len(),
        1,
        "predicate pushdown must fuse filter into Base x Base join and drop broad view"
    );
    assert!(
        two_source_selects[0].sources.iter().all(|src| matches!(
            plan.rules[0].steps[usize::from(src.step)],
            OperatorCall::Base(_)
        )),
        "pushed two-source join must read native Base steps directly"
    );
}

#[test]
fn join_reassociation_eliminates_broad_weak_filtered_base_join() {
    let query = "let significant = select id, kind, span from \"syntax-tree\" where kind != \"alpha-item\" and kind != \"alpha-call\";\n\
                 let slots = select l.parent as tree, l.child as id, l.ordinal as ordinal, r.kind as kind, r.span as span from \"syntax-child\" as l join significant as r on l.child = r.id;\n\
                 let tokens = select id, file from \"syntax-tree\" where kind = \"alpha-root\";\n\
                 let starts = select l.id as id, l.file as file, r.parent as tree, r.ordinal as ordinal from tokens as l join \"syntax-child\" as r on l.id = r.child;\n\
                 let later = select l.id as id, l.file as file, r.id as next, r.ordinal as ordinal, r.kind as kind, r.span as span from starts as l join slots as r on l.tree = r.tree where r.ordinal > l.ordinal;\n\
                 emit later subject \"file\" key(\"span\");";
    let plan = prepare_single_rule(query);
    let has_broad_negative_scan = plan.rules[0].steps.iter().any(|call| {
        matches!(
            call,
            OperatorCall::Select(sel)
                if sel.sources.len() == 1_usize
                    && matches!(sel.condition, RowCondition::Tested(_))
                    && sel.sources.first().is_some_and(|src| {
                        matches!(plan.rules[0].steps[usize::from(src.step)], OperatorCall::Base(_))
                    })
                    && format!("{:?}", sel.condition).contains("NotEqual")
        )
    });
    assert!(
        !has_broad_negative_scan,
        "reassociation must fold negative-filtered base scan into second probe join and drop it"
    );
}

#[test]
fn view_filter_pushdown_and_probed_reassociation_eliminate_shared_edges_view() {
    let query = "let edges = select l.parent as parent, l.child as child, l.field as field, r.kind as kind from \"syntax-child\" as l join \"syntax-tree\" as r on l.parent = r.id;\n\
                 let seeds = select id from \"syntax-tree\" where kind = \"alpha-root\";\n\
                 let probed_hits = select l.child as id from edges as l join seeds as r on l.parent = r.id where l.kind = \"alpha-call\";\n\
                 let base_hits = select l.child as id from edges as l join \"syntax-tree\" as r on l.child = r.id where l.kind = \"alpha-item\" and r.kind = \"item-def\";\n\
                 let both = union(left=probed_hits, right=base_hits);\n\
                 let out = select l.id as id, r.file as file, r.span as span from both as l join \"syntax-tree\" as r on l.id = r.id;\n\
                 emit out subject \"file\" key(\"span\");";
    let plan = prepare_single_rule(query);
    let unfiltered_base_joins = plan.rules[0]
        .steps
        .iter()
        .filter(|call| {
            let OperatorCall::Select(sel) = call else {
                return false;
            };
            sel.sources.len() == 2_usize
                && sel.sources.iter().all(|src| {
                    matches!(
                        plan.rules[0].steps[usize::from(src.step)],
                        OperatorCall::Base(_)
                    )
                })
                && !format!("{:?}", sel.condition).contains("Literal")
        })
        .count();
    assert_eq!(
        unfiltered_base_joins, 0,
        "both probed reassociation and Base-partner view-filter pushdown must eliminate broad edges view"
    );
}
