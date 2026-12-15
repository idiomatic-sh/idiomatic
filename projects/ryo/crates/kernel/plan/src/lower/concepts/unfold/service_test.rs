//! Unit tests for 1-to-1 base-projection unfolding.

use crate::cases::{TestEventLog, count_enters, count_leaves};
use crate::cases::{lower_service, pack_rule, parse_modules, sample_kinds, worker_rule};
use crate::expansion::types::{Steps, StepsInner};
use crate::lower::concepts::unfold::service::BaseProjections;
use crate::lower::interface::LowerServicePort as _;
use crate::lower::service::node;
use crate::lower::types::{BindingNumber, BindingSlice, LowerRequest, PackPrograms};
use ryo_operators::StepNumber;
use ryo_table::table::types::Count;

#[test]
fn unfold_base_projections_merges_helper_projected_and_direct_syntax_scans() {
    let r0 = "let nodes = select id, kind, file, span from \"syntax-tree\";\n\
              let hits = select id, file, span from nodes where kind = \"alpha-root\";\n\
              emit hits subject \"file\" key(\"span\");";
    let r1 = "let hits = select id, file, span from \"syntax-tree\" where kind = \"alpha-root\";\n\
              emit hits subject \"file\" key(\"span\");";

    let service = lower_service();
    let pack = PackPrograms {
        rules: vec![pack_rule(0, "r0", r0), pack_rule(1, "r1", r1)],
        fragments: parse_modules(&[]),
    };
    let plan = service.lower(LowerRequest {
        packs: &[pack],
        hosted: &[],
        declared: &[],
        kinds: &sample_kinds(),
    });
    assert_eq!(plan.rules.len(), 2);
    let rules = [
        worker_rule(0, 0, None, BindingSlice::Ordinary),
        worker_rule(1, 1, None, BindingSlice::Ordinary),
    ];
    service.logical(&plan, &rules, |_program, step_map| {
        let r0_emit = node(
            &step_map,
            BindingNumber(Count::from(0_usize)),
            match &plan.rules[0].emit {
                crate::lower::types::RuleEmit::Written(written) => written.step,
                crate::lower::types::RuleEmit::Unwritten => StepNumber::from(0_usize),
            },
        );
        let r1_emit = node(
            &step_map,
            BindingNumber(Count::from(1_usize)),
            match &plan.rules[1].emit {
                crate::lower::types::RuleEmit::Written(written) => written.step,
                crate::lower::types::RuleEmit::Unwritten => StepNumber::from(0_usize),
            },
        );
        assert_eq!(
            r0_emit, r1_emit,
            "unfolded helper-projected scan must merge identically with direct-base scan"
        );
    });
}

#[test]
fn unfold_base_projections_no_ops_on_empty_steps() {
    let mut empty = Steps::from(StepsInner {
        calls: Vec::new(),
        inputs: Vec::new(),
        readers: Vec::new(),
        emitted: Vec::new(),
        emits: std::collections::HashMap::new(),
        shapes: Vec::new(),
        bases: Vec::new(),
        unwritten: crate::lower::types::RuleEmit::Unwritten,
        empty_shape: ryo_table::table::schema::Shape::from(Vec::new()),
        file_inventory: None,
    });
    let log = TestEventLog::default();
    let owner = BaseProjections::new(&log, crate::lower::concepts::canonical::factory::new(&log));
    let point = "ryo_plan::lower::concepts::unfold::service::unfold_base_projections";
    assert_eq!(count_enters(&log.events(), point), 0);
    owner.unfold_base_projections(&mut empty, &[], &[]);
    assert_eq!(count_enters(&log.events(), point), 1);
    assert_eq!(count_leaves(&log.events(), point), 1);
    assert_eq!(empty.as_ref().calls.len(), 0);
}
