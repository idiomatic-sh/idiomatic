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
use crate::expansion::types::RuleEmit;
use crate::lower::interface::LowerServicePort as _;
use crate::lower::types::BindingNumber;
use crate::lower::types::BindingSlice;
use crate::lower::types::LowerRequest;
use crate::lower::types::PackPrograms;
use ryo_operators::steps::types::StepNumber;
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
    let mut empty = Steps::from(StepsInner {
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
    assert_eq!(empty.as_ref().calls.len(), 0);
}
