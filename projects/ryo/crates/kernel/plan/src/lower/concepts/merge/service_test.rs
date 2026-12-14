//! Unit tests for worker logical graph merging and node deduplication.

use super::interface::MergeServicePort;
use crate::cases::{
    ALPHA_ROOT_QUERY, TestEventLog, count_enters, count_leaves, recording_lower_service,
    sample_kinds, single_pack, worker_rule,
};
use crate::expansion::interface::{Expand as _, ExpandRequest};
use crate::lower::concepts::intern::types::SharedPlanData;
use crate::lower::interface::Lower as _;
use crate::lower::service::node;
use crate::lower::types::{BindingNumber, BindingSlice, LowerRequest};
use crate::lower::types::{Plan, PlannedRule, RuleEmit};
use crate::partition::types::{RuleCut, RuleSlice};
use instrumentation::Off;
use ryo_operators::{OperatorCall, RelationInput, StepNumber, StepScope};
use ryo_operators::{OperatorCatalogService, OperatorItems, PlanNodeId};
use ryo_relations::CatalogService;
use ryo_table::Count;

#[test]
fn build_logical_plan_merges_equal_steps_across_bindings() {
    let log = TestEventLog::default();
    let service = recording_lower_service(log.clone());
    let point = "ryo_plan::lower::concepts::merge::service::build_logical_plan";
    let pack = single_pack("r0", ALPHA_ROOT_QUERY);
    let plan = service.lower(LowerRequest {
        packs: &[pack],
        hosted: &[],
        declared: &[],
        kinds: &sample_kinds(),
    });
    let rules = [
        worker_rule(0, 0, None, BindingSlice::Ordinary),
        worker_rule(1, 0, None, BindingSlice::Ordinary),
    ];
    let step_count = plan.rules[0].steps.len();
    assert_eq!(count_enters(&log.events(), point), 0);
    service.logical(&plan, &rules, |_program, step_map| {
        for step in 0..step_count {
            assert_eq!(
                node(
                    &step_map,
                    BindingNumber(Count::from(0_usize)),
                    StepNumber::from(step)
                ),
                node(
                    &step_map,
                    BindingNumber(Count::from(1_usize)),
                    StepNumber::from(step)
                ),
                "equal steps across bindings must share one merged logical node"
            );
        }
    });
    assert_eq!(count_enters(&log.events(), point), 1);
    assert_eq!(count_leaves(&log.events(), point), 1);
}

#[test]
fn merge_contract() {
    let operators = OperatorCatalogService::new(OperatorItems::all(), Off);
    let log = TestEventLog::default();
    let nested = TestEventLog::default();
    check(&super::factory::new(
        &CatalogService,
        &operators,
        &log,
        crate::lower::concepts::canonical::factory::new(&nested),
    ));
    let point = "ryo_plan::lower::concepts::canonical::service::normalize_select";
    assert_eq!(count_enters(&nested.events(), point), 2);
    assert_eq!(count_leaves(&nested.events(), point), 2);
    assert_eq!(count_enters(&log.events(), point), 0);
}

fn check(service: &impl MergeServicePort) {
    use ryo_operators::{AliasName, SourceAlias};
    let pack = single_pack("root", ALPHA_ROOT_QUERY);
    let mut expanded = crate::cases::expansion(
        CatalogService,
        OperatorCatalogService::new(OperatorItems::all(), Off),
        Off,
    )
    .expand(ExpandRequest {
        pack: &pack,
        hosted: &[],
        declared: &[],
        bound_observations: &[],
    });
    let rule = &expanded.rules[0];
    let base = OperatorCall::Base(RelationInput::from(0_u32));
    let mut plan = Plan {
        relations: expanded.relations,
        rules: vec![PlannedRule {
            rule: rule.ordinal,
            steps: vec![base.clone(), base],
            scopes: vec![StepScope::CrossFile, StepScope::PerFile],
            cut: RuleCut::FileLocal,
            slice: RuleSlice::Unsliced,
            emit: RuleEmit::Unwritten,
        }],
        indices: std::collections::HashMap::from([(rule.ordinal, Count::from(0_usize))]),
        unplanned: Vec::new(),
    };
    let authored = expanded.steps.as_ref().calls.clone();
    let mut shared = SharedPlanData::default();
    let keys = [Some(ryo_table::NameText::from("id"))];
    assert_eq!(
        service.normalize_pack(&mut expanded.steps, &plan, &mut shared),
        keys
    );
    let OperatorCall::Select(select) = &expanded.steps.as_ref().calls[1] else {
        panic!("expected normalized scan")
    };
    assert_eq!(
        select.sources[0].alias,
        SourceAlias::Written(AliasName::from("$0".to_owned()))
    );
    let expected_emit = RuleEmit::Written(crate::lower::types::PlanEmit {
        step: StepNumber::from(1_usize),
        subject: crate::lower::types::EmitSubject::from("file".to_owned()),
        key: vec![ryo_table::ColumnName::from("span".to_owned())],
        subject_column: ryo_table::ColumnNumber::from(1_u32),
    });
    assert_eq!(
        service
            .normalize_rewritten_rule(
                &mut expanded.steps,
                &plan,
                &keys,
                &mut shared,
                rule.ordinal,
                &rule.emit
            )
            .emit,
        expected_emit
    );
    let rules = [worker_rule(0, 0, None, BindingSlice::Ordinary)];
    let expected =
        std::collections::BTreeMap::from([(rules[0].binding, vec![PlanNodeId::from(0_u32); 2])]);
    assert_eq!(service.build_logical_plan(&plan, &rules).bindings, expected);
    let prepared = service.build_logical_plan(&plan, &rules);
    assert_eq!(prepared.nodes.len(), 1);
    assert_eq!(prepared.nodes[0].scope, StepScope::PerFile);
    plan.rules[0].steps = authored;
    let OperatorCall::Select(original) = &plan.rules[0].steps[1] else {
        panic!("expected authored select");
    };
    let mut renamed = original.clone();
    for name in ["first", "second"] {
        renamed.sources[0].alias = SourceAlias::Written(AliasName::from(name.to_owned()));
        plan.rules[0]
            .steps
            .push(OperatorCall::Select(renamed.clone()));
        plan.rules[0].scopes.push(StepScope::PerFile);
    }
    let merged = service.build_logical_plan(&plan, &rules);
    assert_eq!(merged.nodes.len(), 2);
    assert_eq!(
        merged.bindings[&rules[0].binding],
        [0_u32, 1, 1, 1].map(PlanNodeId::from)
    );
}
