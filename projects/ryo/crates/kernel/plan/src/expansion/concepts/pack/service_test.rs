//! Unit tests for two-pass pack expansion and deferred observer lowering.

use super::interface::ObserverAction;
use super::interface::PackServicePort;
use crate::cases::{ALPHA_ROOT_QUERY, TestEventLog, count_enters, count_leaves};
use crate::cases_test::graph as setup;
use crate::cases_test::lower_fixture;
use crate::expansion::concepts::state;
use crate::expansion::concepts::state::types::{
    ObservationVisibility, ObservedOutputKey, RelationLen, RollbackMark, StepLen,
};
use crate::expansion::concepts::state::types::{ProgramScope, StepBinding};
use crate::expansion::interface::{ExpandRequest, ExpansionServicePort as _};
use crate::expansion::types::EmitSubject;
use crate::expansion::types::ExpandedFailure;
use crate::expansion::types::PlanEmit;
use crate::expansion::types::RuleEmit;
use crate::expansion::types::RuleRole;
use crate::expansion::types::{ExpandedRule, ExpandedUnplanned};
use crate::lower::errors::PlanLoweringError;
use crate::lower::errors::WrittenText;
use crate::lower::types::ContextObservation;
use crate::lower::types::RuleContext;
use instrumentation::Off;
use ryo_operators::prepare::types::RuleOrdinal;
use ryo_operators::steps::types::StepNumber;
use ryo_relations::catalog::types::RelationLookup;

use ryo_ryoql::parse::types::RuleProgram;
use ryo_ryoql::query_tokens::types::ObservationName;
use ryo_table::table::schema::ColumnNumber;
use ryo_table::table::types::ColumnName;
use ryo_tree::tree_read::types::Presence;

#[test]
fn expand_pack_inner_expands_rule_and_records_emitted_step() {
    let pack = lower_fixture::single_pack("r0", ALPHA_ROOT_QUERY);
    let request = ExpandRequest {
        pack: &pack,
        hosted: &[],
        declared: &[],
        bound_observations: &[],
    };
    let empty = super::factory::new(Off, state::factory::new(Off))
        .begin_pack(&request, RelationLookup::NotARelation);
    assert_eq!(&empty.steps[..], []);

    let ops = setup::operators(Off);
    let log = TestEventLog::default();
    let owner = setup::expansion(setup::relations(Off), ops, log.clone());
    let point = "ryo_plan::expansion::concepts::pack::service::finish_written_program";
    assert_eq!(count_enters(&log.events(), point), 0);
    let expanded = owner.expand(request);
    assert_eq!(count_enters(&log.events(), point), 1);
    assert_eq!(count_leaves(&log.events(), point), 1);
    let RuleEmit::Written(emit) = &expanded.rules[0].emit else {
        panic!("missing written output")
    };
    assert_eq!(u32::from(emit.subject_column), 1);
    assert_eq!(expanded.unplanned, []);
    assert_eq!(expanded.rules.len(), 1);
    assert_ne!(&expanded.steps[..], []);
}

#[test]
fn finish_written_program_reports_the_unresolved_emit_and_closes_the_measurement() {
    let pack = lower_fixture::single_pack(
        "r0",
        "let n = select id, file, span from \"syntax-tree\";\nemit missing subject file key(span);",
    );
    let log = TestEventLog::default();
    let owner = setup::expansion(setup::relations(Off), setup::operators(Off), log.clone());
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
    check(&super::factory::new(Off, state::factory::new(Off)));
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
    assert_eq!(
        service
            .begin_pack(&request, RelationLookup::NotARelation)
            .observations_open,
        ObservationVisibility::Closed
    );
    let mut graph = service.begin_pack(&request, RelationLookup::NotARelation);
    let mut scope = ProgramScope::default();
    let error = ExpandedFailure::Lowering(PlanLoweringError::UnknownStep(WrittenText::from(
        String::from("n"),
    )));
    assert_eq!(
        service.finish_written_program(&mut graph, &scope, rule, parsed.as_ref()),
        Err(error.clone())
    );
    let catalog = setup::operators(Off);
    graph.steps = setup::expansion(setup::relations(Off), catalog, Off)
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
        Ok(emit.clone())
    );
    graph.steps.as_mut().emits.clear();
    graph.steps.as_mut().emitted.fill(Presence::Absent);
    let refused = ExpandedUnplanned {
        ordinal: RuleOrdinal::from(0_u32),
        role: RuleRole::Emits,
        failure: error.clone(),
    };
    assert_eq!(
        service.record_rule(&mut graph, rule, Err(error)),
        Err(refused)
    );
    assert_eq!(graph.steps.as_ref().emits.len(), 0);
    let planned = ExpandedRule {
        ordinal: RuleOrdinal::from(0_u32),
        role: RuleRole::Emits,
        emit: emit.clone(),
    };
    assert_eq!(service.record_rule(&mut graph, rule, Ok(emit)), Ok(planned));
    assert_eq!(graph.steps.as_ref().emits.len(), 1);
    assert_eq!(
        graph.steps.as_ref().emitted,
        [Presence::Absent, Presence::Present]
    );
    graph.steps.as_mut().emits.clear();
    graph.steps.as_mut().emitted.fill(Presence::Absent);
    let mark = RollbackMark {
        step_count: StepLen(0),
        relation_count: RelationLen(0),
    };
    let context = RuleContext {
        observations: vec![ContextObservation {
            name: ObservationName::from(String::from("seen")),
            columns: Vec::new(),
            producers: Vec::new(),
        }],
        ..RuleContext::default()
    };
    let absent = WrittenText::from(String::from("absent"));
    assert_eq!(
        service.defer_observer(&mut graph, &mark, &context, &absent),
        ObserverAction::Record
    );
    assert_eq!(graph.steps[..].len(), 2);
    let missing = WrittenText::from(String::from("seen"));
    graph.observations_open = ObservationVisibility::Open;
    assert_eq!(
        service.defer_observer(&mut graph, &mark, &context, &missing),
        ObserverAction::Record
    );
    assert_eq!(graph.steps[..].len(), 2);
    graph.observations_open = ObservationVisibility::Closed;
    assert_eq!(
        service.defer_observer(&mut graph, &mark, &context, &missing),
        ObserverAction::Retry
    );
    assert_eq!(&graph.steps[..], []);
}

#[test]
fn emit_subject_column_uses_its_zero_based_shape_slot() {
    let pack = lower_fixture::single_pack(
        "subject",
        r#"let n = select id, span, file from "syntax-tree"; emit n subject file key(span);"#,
    );
    let catalog = setup::operators(Off);
    let expanded = setup::expansion(setup::relations(Off), catalog, Off).expand(ExpandRequest {
        pack: &pack,
        hosted: &[],
        declared: &[],
        bound_observations: &[],
    });
    let RuleEmit::Written(emit) = &expanded.rules[0].emit else {
        panic!("written emit")
    };
    assert_eq!(emit.subject_column, ColumnNumber::from(2_u32));
}

#[test]
fn a_refused_producer_cannot_publish_a_resolved_observation() {
    let service = super::factory::new(Off, state::factory::new(Off));
    for tail in [
        r#"observe missing as "second"; emit roots subject "file" key("span");"#,
        r#"emit missing subject "file" key("span");"#,
    ] {
        let source = format!(
            r#"let roots = select id, file, span from "syntax-tree";
            observe roots as "seen-roots"; {tail}"#
        );
        let pack = lower_fixture::single_pack("refused", &source);
        let rule = &pack.rules[0];
        let RuleProgram::Parsed(program) = &rule.program else {
            panic!("parsed producer")
        };
        let request = ExpandRequest {
            pack: &pack,
            hosted: &[],
            declared: &[],
            bound_observations: &[],
        };
        let mut graph = service.begin_pack(&request, RelationLookup::NotARelation);
        let earlier = ObservedOutputKey {
            rule: RuleOrdinal::from(7_u32),
            output: ObservationName::from(String::from("seen-roots")),
        };
        let shared = StepNumber::from(0_usize);
        let _existing = graph.observed.insert(earlier.clone(), shared);
        let mut scope = ProgramScope::default();
        let _prior = scope
            .steps
            .insert(StepBinding("roots"), StepNumber::from(0_usize));
        assert_eq!(
            service.finish_written_program(&mut graph, &scope, rule, program.as_ref()),
            Err(ExpandedFailure::Lowering(PlanLoweringError::UnknownStep(
                WrittenText::from(String::from("missing"))
            )))
        );
        assert_eq!(graph.observed.len(), 1, "partial publication after {tail}");
        assert_eq!(graph.observed.get(&earlier), Some(&shared));
    }
}
