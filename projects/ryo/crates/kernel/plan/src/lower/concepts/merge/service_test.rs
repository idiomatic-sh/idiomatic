//! Unit tests for worker logical graph merging and node deduplication.
use crate::cases;
use crate::cases::{ALPHA_ROOT_QUERY, NORMALIZE_SELECT, TestEventLog, count_enters, count_leaves};
use crate::cases_test::graph as setup;
use crate::cases_test::lower_fixture;
use crate::expansion::interface::{ExpandRequest, ExpansionServicePort as _};
use crate::expansion::types::EmitSubject;
use crate::expansion::types::PlanEmit;
use crate::expansion::types::RuleEmit;
use crate::lower::concepts::merge::interface::MergeServicePort;
use crate::lower::concepts::projection_bases::types::NodeCall;
use crate::lower::interface::LowerServicePort as _;
use crate::lower::types::BindingNumber;
use crate::lower::types::BindingSlice;
use crate::lower::types::LowerRequest;
use crate::lower::types::MergeKeys;
use crate::lower::types::Plan;
use crate::lower::types::PlannedRule;
use crate::lower::types::SharedPlanData;
use crate::lower::types::{LogicalInputs, PreparedLogical};
use crate::partition::types::{RuleCut, RuleSlice};
use instrumentation::Off;
use ryo_operators::compare::types::AliasName;
use ryo_operators::compare::types::Comparator;
use ryo_operators::compare::types::ExpressionColumn;
use ryo_operators::compare::types::ExpressionPair;
use ryo_operators::compare::types::LiteralText;
use ryo_operators::compare::types::PlanConstant;
use ryo_operators::compare::types::PlanExpression;
use ryo_operators::compare::types::RowComparison;
use ryo_operators::compare::types::SourceAlias;
use ryo_operators::operands::types::RowCondition;
use ryo_operators::operator_catalog::types::OperatorCall;
use ryo_operators::prepare::types::LogicalProgram;
use ryo_operators::prepare::types::StepScope;
use ryo_operators::steps::types::PlanNodeId;
use ryo_operators::steps::types::RelationInput;
use ryo_operators::steps::types::StepNumber;
use ryo_plan::lower::types::StepNodes;

use ryo_table::table::schema::ColumnNumber;
use ryo_table::table::types::ColumnName;
use ryo_table::table::types::Count;
use std::collections::{BTreeMap, HashMap};

#[test]
fn build_logical_plan_merges_equal_steps_across_bindings() {
    let log = TestEventLog::default();
    let service = lower_fixture::recording_lower_service(&log);
    let point = "ryo_plan::lower::concepts::merge::service::build_logical_plan";
    let pack = lower_fixture::single_pack("r0", ALPHA_ROOT_QUERY);
    let plan = service.lower(LowerRequest {
        packs: &[pack],
        hosted: &[],
        declared: &[],
        kinds: &cases::sample_kinds(),
    });
    let rules = [
        cases::worker_rule(0, 0, None, BindingSlice::Ordinary),
        cases::worker_rule(1, 0, None, BindingSlice::Ordinary),
    ];
    let step_count = plan.rules[0].steps.len();
    assert_eq!(count_enters(&log.events(), point), 0);
    {
        let step_map = StepNodes::from(service.logical(&plan, &rules));
        for step in 0..step_count {
            assert_eq!(
                step_map[(BindingNumber(Count::from(0_usize)), StepNumber::from(step))],
                step_map[(BindingNumber(Count::from(1_usize)), StepNumber::from(step))],
                "equal steps across bindings must share one merged logical node"
            );
        }
    }
    assert_eq!(count_enters(&log.events(), point), 1);
    assert_eq!(count_leaves(&log.events(), point), 1);
}

#[test]
fn merge_contract() {
    let operators = setup::operators(Off);
    let log = TestEventLog::default();
    let nested = TestEventLog::default();
    check(&setup::merge(
        setup::relations(Off),
        operators,
        log.clone(),
        crate::lower::concepts::canonical::factory::new(nested.clone()),
    ));
    let point = NORMALIZE_SELECT;
    assert_eq!(count_enters(&nested.events(), point), 2);
    assert_eq!(count_leaves(&nested.events(), point), 2);
    assert_eq!(count_enters(&log.events(), point), 0);
}

fn check(service: &impl MergeServicePort) {
    let pack = lower_fixture::single_pack("root", ALPHA_ROOT_QUERY);
    let mut expanded =
        setup::expansion(setup::relations(Off), setup::operators(Off), Off).expand(ExpandRequest {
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
        indices: HashMap::from([(rule.ordinal, Count::from(0_usize))]),
        unplanned: Vec::new(),
    };
    let authored = expanded.steps.as_ref().calls.clone();
    let mut shared = SharedPlanData::default();
    let keys = MergeKeys(vec![Some(ryo_table::table::types::NameText::from("id"))]);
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
    let expected_emit = RuleEmit::Written(PlanEmit {
        step: StepNumber::from(1_usize),
        subject: EmitSubject::from("file".to_owned()),
        key: vec![ColumnName::from("span".to_owned())],
        subject_column: ColumnNumber::from(1_u32),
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
    let rules = [cases::worker_rule(0, 0, None, BindingSlice::Ordinary)];
    let expected = BTreeMap::from([(rules[0].binding, vec![PlanNodeId::from(0_u32); 2])]);
    assert_eq!(
        service.build_logical_plan(&plan, &rules).bindings,
        StepNodes::from(expected)
    );
    let prepared = service.build_logical_plan(&plan, &rules);
    assert_eq!(prepared.nodes.len(), 1);
    assert_eq!(prepared.nodes[0].scope, StepScope::PerFile);
    plan.rules[0].steps = authored;
    assert_stored_alias(service, &mut plan);
}

fn assert_stored_alias(service: &impl MergeServicePort, plan: &mut Plan) {
    let OperatorCall::Select(original) = &plan.rules[0].steps[1] else {
        panic!("expected authored select");
    };
    let scan = |alias: SourceAlias| {
        let mut select = original.clone();
        select.sources[0].alias = alias.clone();
        let predicate = PlanExpression::Compare(RowComparison {
            comparator: Comparator::Equal,
            left: Box::new(PlanExpression::Column(ExpressionColumn {
                column: ColumnName::from("kind".to_owned()),
                alias,
            })),
            right: Box::new(PlanExpression::Literal(PlanConstant::Text(
                LiteralText::from("alpha-root".to_owned()),
            ))),
        });
        select.condition = RowCondition::Tested(predicate.into());
        select
    };
    let first = scan(SourceAlias::Written(AliasName::from("first".to_owned())));
    let second = scan(SourceAlias::Written(AliasName::from("second".to_owned())));
    let unqualified = scan(SourceAlias::Unwritten);
    let mut redundant = first.clone();
    let RowCondition::Tested(predicate) = &first.condition else {
        panic!("expected predicate");
    };
    let term = predicate.as_ref();
    redundant.condition = RowCondition::Tested(
        PlanExpression::And(ExpressionPair {
            left: Box::new(term.clone()),
            right: Box::new(term.clone()),
        })
        .into(),
    );
    let rule = &mut plan.rules[0];
    rule.steps[1] = OperatorCall::Select(redundant);
    rule.steps.extend([
        OperatorCall::Select(second),
        OperatorCall::Select(unqualified),
    ]);
    rule.scopes.extend([StepScope::PerFile; 2]);
    let rules = [cases::worker_rule(0, 0, None, BindingSlice::Ordinary)];
    let merged = service.build_logical_plan(plan, &rules);
    assert_eq!(merged.nodes.len(), 2);
    assert_eq!(
        merged.bindings.as_ref()[&rules[0].binding],
        [0_u32, 1, 1, 1].map(PlanNodeId::from)
    );
    let NodeCall::Owned(stored) = &merged.nodes[1].call else {
        panic!("the simplified predicate requires an owned select");
    };
    assert_eq!(stored.as_ref(), &OperatorCall::Select(first));
}

#[test]
fn repeated_lowering_uses_the_normalizer_chosen_for_each_fixture() {
    let shared = TestEventLog::default();
    let first = TestEventLog::default();
    let second = TestEventLog::default();
    let left = setup::lower_with(
        shared.clone(),
        ryo_plan::lower::concepts::canonical::factory::new(first.clone()),
        setup::passes(Off),
        setup::partition(Off),
    );
    let right = setup::lower_with(
        shared.clone(),
        ryo_plan::lower::concepts::canonical::factory::new(second.clone()),
        setup::passes(Off),
        setup::partition(Off),
    );
    for (service, expected) in [(&left, [1, 0]), (&right, [1, 1]), (&left, [2, 1])] {
        let plan = service.lower(LowerRequest {
            packs: &[lower_fixture::single_pack("selected", ALPHA_ROOT_QUERY)],
            hosted: &[],
            declared: &[],
            kinds: &cases::sample_kinds(),
        });
        assert!(plan.unplanned.is_empty());
        assert_eq!(plan.rules.len(), 1);
        let OperatorCall::Select(select) = &plan.rules[0].steps[1] else {
            panic!("expected a normalized scan")
        };
        assert_eq!(
            select.sources[0].alias,
            SourceAlias::Written(AliasName::from("$0".to_owned()))
        );
        for (log, calls) in [(&first, expected[0]), (&second, expected[1]), (&shared, 0)] {
            let events = log.events();
            assert_eq!(count_enters(&events, NORMALIZE_SELECT), calls);
            assert_eq!(count_leaves(&events, NORMALIZE_SELECT), calls);
        }
    }
}

#[test]
fn graph_inputs_and_bindings_stay_together_while_borrowed() {
    let log = TestEventLog::default();
    let service = lower_fixture::recording_lower_service(&log);
    let plan = service.lower(LowerRequest {
        packs: &[lower_fixture::single_pack("r0", ALPHA_ROOT_QUERY)],
        hosted: &[],
        declared: &[],
        kinds: &cases::sample_kinds(),
    });
    let rules = [cases::worker_rule(0, 0, None, BindingSlice::Ordinary)];
    let full = service.logical(&plan, &rules);
    let empty = service.logical(&plan, &[]);
    let full_inputs = LogicalInputs::from(&full);
    let empty_inputs = LogicalInputs::from(&empty);
    let program = service.program(&full_inputs);
    let empty_program = service.program(&empty_inputs);
    let bindings: &StepNodes = full.as_ref();
    assert_eq!(
        bindings.as_ref()[&rules[0].binding].len(),
        plan.rules[0].steps.len()
    );
    assert_eq!(empty.as_ref(), PreparedLogical::default().as_ref());
    assert_eq!(empty_program, LogicalProgram::default());
    assert_ne!(program, empty_program);
}
