//! Unit tests for two-pass pack expansion and deferred observer lowering.
use super::interface::PackServicePort;
use crate::cases::{ALPHA_ROOT_QUERY, TestEventLog, count_enters, count_leaves};
use crate::expansion::concepts::pack::service as pack;
use crate::expansion::concepts::state::types::{ProgramScope, StepBinding};
use crate::expansion::concepts::state::types::{RelationLen, RollbackMark, StepLen};
use crate::expansion::interface::{ExpandRequest, ExpansionServicePort as _};
use crate::expansion::service::calls;
use crate::expansion::types::ExpandedFailure;
use crate::lower::types::{EmitSubject, PlanEmit, WrittenText};
use crate::lower::types::{PlanLoweringError, RuleEmit};
use crate::lower_fixture;
use instrumentation::Off;
use ryo_operators::StepNumber;
use ryo_operators::{OperatorCatalogService, OperatorItems};
use ryo_relations::CatalogService;
use ryo_ryoql::RuleProgram;
use ryo_table::table::schema::ColumnNumber;
use ryo_table::table::types::ColumnName;

#[test]
fn expand_pack_inner_expands_rule_and_records_emitted_step() {
    let pack = lower_fixture::single_pack("r0", ALPHA_ROOT_QUERY);
    let request = ExpandRequest {
        pack: &pack,
        hosted: &[],
        declared: &[],
        bound_observations: &[],
    };
    let mut empty = pack::new_expander(&request, None);
    pack::rollback(
        &mut empty,
        &RollbackMark {
            step_count: StepLen(0),
            relation_count: RelationLen(0),
        },
    );
    assert_eq!(calls(&empty.steps), []);

    let ops = OperatorCatalogService::new(OperatorItems::all(), Off);
    let log = TestEventLog::default();
    let owner = lower_fixture::expansion(CatalogService, ops, log.clone());
    let point = "ryo_plan::expansion::concepts::pack::service::finish_written_program";
    assert_eq!(count_enters(&log.events(), point), 0);
    let expanded = owner.expand(request);
    assert_eq!(count_enters(&log.events(), point), 1);
    assert_eq!(count_leaves(&log.events(), point), 1);
    let RuleEmit::Written(emit) = &expanded.rules[0].emit else {
        panic!("missing written output")
    };
    assert_eq!(u32::from(emit.subject_column), 1);
    assert!(expanded.unplanned.is_empty());
    assert_eq!(expanded.rules.len(), 1);
    assert_ne!(calls(&expanded.steps), []);
}

#[test]
fn finish_written_program_reports_the_unresolved_emit_and_closes_the_measurement() {
    let pack = lower_fixture::single_pack(
        "r0",
        "let n = select id, file, span from \"syntax-tree\";\nemit missing subject file key(span);",
    );
    let log = TestEventLog::default();
    let owner = lower_fixture::expansion(
        CatalogService,
        OperatorCatalogService::new(OperatorItems::all(), Off),
        log.clone(),
    );
    let expanded = owner.expand(ExpandRequest {
        pack: &pack,
        hosted: &[],
        declared: &[],
        bound_observations: &[],
    });
    assert_eq!(expanded.unplanned.len(), 1);
    assert!(
        matches!(&expanded.unplanned[0].failure,ExpandedFailure::Lowering(PlanLoweringError::UnknownStep(name)) if name.as_ref()=="missing")
    );
    let point = "ryo_plan::expansion::concepts::pack::service::finish_written_program";
    assert_eq!(count_enters(&log.events(), point), 1);
    assert_eq!(count_leaves(&log.events(), point), 1);
}

#[test]
fn written_outputs_need_a_bound_step_and_resolve_its_subject() {
    check(&super::factory::new(Off));
}
fn check(service: &impl PackServicePort) {
    let pack = lower_fixture::single_pack("bound", ALPHA_ROOT_QUERY);
    let rule = &pack.rules[0];
    let RuleProgram::Parsed(parsed) = &rule.program else {
        panic!("parsed root")
    };
    let request = ExpandRequest {
        pack: &pack,
        hosted: &[],
        declared: &[],
        bound_observations: &[],
    };
    let mut graph = pack::new_expander(&request, None);
    let mut scope = ProgramScope::default();
    let error = ExpandedFailure::Lowering(PlanLoweringError::UnknownStep(WrittenText::from(
        String::from("n"),
    )));
    assert_eq!(
        service.finish_written_program(&mut graph, &scope, rule, parsed.as_ref()),
        Err(error)
    );
    let catalog = OperatorCatalogService::new(OperatorItems::all(), Off);
    graph.steps = lower_fixture::expansion(CatalogService, catalog, Off)
        .expand(request)
        .steps;
    let _previous = scope
        .steps
        .insert(StepBinding("n"), StepNumber::from(1_usize));
    let emit = RuleEmit::Written(PlanEmit {
        step: StepNumber::from(1_usize),
        subject: EmitSubject::from(String::from("file")),
        key: vec![ColumnName::from(String::from("span"))],
        subject_column: ColumnNumber::from(1_u32),
    });
    assert_eq!(
        service.finish_written_program(&mut graph, &scope, rule, parsed.as_ref()),
        Ok(emit)
    );
}
