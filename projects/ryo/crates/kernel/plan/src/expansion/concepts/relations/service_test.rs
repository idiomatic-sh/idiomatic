//! Unit tests for relation resolution, base steps, and context tables during expansion.

use super::interface::RelationsServicePort;
use crate::cases::ALPHA_ROOT_QUERY;
use crate::cases::{TestEventLog, count_enters, count_leaves};
use crate::cases_test::graph as setup;
use crate::cases_test::lower_fixture;
use crate::expansion::concepts::pack;
use crate::expansion::concepts::pack::interface::PackServicePort as _;
use crate::expansion::concepts::state;
use crate::expansion::concepts::state::types::{
    ObservationVisibility, ObservedOutputKey, StepBinding, UnboundStepKind,
};
use crate::expansion::concepts::state::types::{RelationKeyRef, ResolvedRelation};
use crate::expansion::interface::{ExpandRequest, ExpansionServicePort as _};
use crate::expansion::types::ExpandedFailure;
use crate::expansion::types::RelationSource;
use crate::lower::errors::PlanLoweringError;
use crate::lower::errors::WrittenText;
use crate::lower::types::ContextEntry;
use crate::lower::types::ContextObservation;
use crate::lower::types::ContextTable;
use crate::lower::types::ContextValue;
use crate::lower::types::DeclaredShape;
use crate::lower::types::ObservationProducer;
use crate::lower::types::RuleContext;
use crate::partition::types::BaseUse;
use instrumentation::Off;
use ryo_operators::compare::types::ExpressionColumn;
use ryo_operators::compare::types::LiteralText;
use ryo_operators::compare::types::PlanExpression;
use ryo_operators::compare::types::SourceAlias;
use ryo_operators::operands::types::ConstantRow;
use ryo_operators::operands::types::CountMark;
use ryo_operators::operands::types::ProbeMark;
use ryo_operators::operands::types::RowCondition;
use ryo_operators::operands::types::SelectItem;
use ryo_operators::operands::types::SelectSource;
use ryo_operators::operands::types::SelectedColumns;
use ryo_operators::operator_catalog::types::OperatorCall;
use ryo_operators::operator_catalog::types::RowsArguments;
use ryo_operators::operator_catalog::types::SelectArguments;
use ryo_operators::operator_catalog::types::SharedRows;
use ryo_operators::prepare::types::RuleOrdinal;
use ryo_operators::steps::types::RelationInput;
use ryo_operators::steps::types::StepNumber;
use ryo_relations::catalog::types::RelationLookup;

use ryo_relations::catalog::types::Relation;
use ryo_relations::description::types::RelationName;
use ryo_ryoql::query_tokens::types::ObservationName;
use ryo_table::table::schema::Shape;
use ryo_table::table::types::ColumnName;

#[test]
fn relation_resolution_records_catalog_base_steps() {
    let projected = super::factory::new(setup::relations(Off), Off).producer_select(
        StepNumber::from(0_usize),
        &[ColumnName::from(String::from("file"))],
    );
    assert!(matches!(projected, OperatorCall::Select(_)));

    let pack = lower_fixture::single_pack(
        "r0",
        "let c = select id, file, span from \"comment\";\nemit c subject \"file\" key(\"span\");",
    );
    let ops = setup::operators(Off);
    let expanded = setup::expansion(setup::relations(Off), ops, Off).expand(ExpandRequest {
        pack: &pack,
        hosted: &[],
        declared: &[],
        bound_observations: &[],
    });
    assert_eq!(expanded.unplanned, []);
    assert_eq!(expanded.relations.len(), 1);
    assert!(matches!(
        expanded.relations[0].source,
        RelationSource::Catalog(_)
    ));
    assert!(
        expanded.steps[..]
            .iter()
            .any(|call| matches!(call, OperatorCall::Base(_)))
    );
}

#[test]
fn missing_relation_closes_resolution_without_interning_an_input() {
    let pack = lower_fixture::single_pack(
        "r0",
        "let hits = select id, file, span from \"missing-relation\"; emit hits subject file key(span);",
    );
    let log = TestEventLog::default();
    let owner = setup::expansion(setup::relations(Off), setup::operators(Off), log.clone());
    let point = "ryo_plan::expansion::concepts::relations::service::resolve_relation";
    assert_eq!(count_enters(&log.events(), point), 0);
    let expanded = owner.expand(ExpandRequest {
        pack: &pack,
        hosted: &[],
        declared: &[],
        bound_observations: &[],
    });
    assert_eq!(expanded.unplanned.len(), 1);
    assert!(
        matches!(&expanded.unplanned[0].failure, ExpandedFailure::Lowering(PlanLoweringError::RelationArgument(name)) if name.as_ref()=="missing-relation")
    );
    assert_eq!(expanded.relations.len(), 0);
    assert_eq!(count_enters(&log.events(), point), 1);
    assert_eq!(count_leaves(&log.events(), point), 1);
}

#[test]
fn declared_sources_are_interned_and_unknown_sources_refused() {
    check(&super::factory::new(setup::relations(Off), Off));
}
fn check(service: &impl RelationsServicePort) {
    check_inventory(service);
    let pack = lower_fixture::single_pack("declared", ALPHA_ROOT_QUERY);
    let declared = DeclaredShape {
        name: RelationName::from(String::from("declared")),
        shape: Shape::from(Vec::new()),
    };
    let request = ExpandRequest {
        pack: &pack,
        hosted: &[],
        declared: &[declared],
        bound_observations: &[],
    };
    let mut graph = pack::factory::new(Off, state::factory::new(Off))
        .begin_pack(&request, RelationLookup::NotARelation);
    let expected = ResolvedRelation {
        input: RelationInput::from(0_u32),
        base_use: BaseUse::Declared(RelationName::from(String::from("declared"))),
        shape: Shape::from(Vec::new()),
    };
    assert_eq!(
        service.resolve_relation(&mut graph, RelationKeyRef("declared")),
        Ok(expected)
    );
    let error = ExpandedFailure::Lowering(PlanLoweringError::RelationArgument(WrittenText::from(
        String::from("missing"),
    )));
    assert_eq!(
        service.resolve_relation(&mut graph, RelationKeyRef("missing")),
        Err(error)
    );
    assert_eq!(graph.relations.len(), 1);
    let column = ColumnName::from(String::from("file"));
    let table = ContextTable {
        relation: RelationName::from(String::from("metadata")),
        columns: vec![column.clone()],
        entries: vec![ContextEntry(vec![ContextValue::from(String::from("a.rs"))])],
    };
    let rows = OperatorCall::Rows(SharedRows::from(RowsArguments {
        columns: vec![column.clone()],
        rows: vec![ConstantRow {
            cells: vec![LiteralText::from(String::from("a.rs"))],
        }],
    }));
    assert_eq!(service.context_table_call(&table), rows);
    let observation = ContextObservation {
        name: ObservationName::from(String::from("seen")),
        columns: vec![column.clone()],
        producers: vec![ObservationProducer {
            rule: RuleOrdinal::from(1_u32),
            output: ObservationName::from(String::from("out")),
        }],
    };
    let context = RuleContext {
        observations: vec![observation.clone()],
        ..RuleContext::default()
    };
    let binding = StepBinding("seen");
    assert_eq!(
        service.classify_unbound_step(&graph, &context, binding),
        UnboundStepKind::Unknown
    );
    graph.observations_open = ObservationVisibility::Open;
    assert_eq!(
        service.classify_unbound_step(&graph, &context, binding),
        UnboundStepKind::RuleObservation(&observation)
    );
    assert_eq!(
        service.observation_producer_steps(&graph, &observation),
        state::types::ProducerSteps(Vec::new())
    );
    let key = ObservedOutputKey {
        rule: RuleOrdinal::from(1_u32),
        output: ObservationName::from(String::from("out")),
    };
    let step = StepNumber::from(2_usize);
    let _previous = graph.observed.insert(key, step);
    assert_eq!(
        service.observation_producer_steps(&graph, &observation).0,
        vec![step]
    );
    let select = OperatorCall::Select(SelectArguments {
        sources: vec![SelectSource {
            step,
            alias: SourceAlias::Unwritten,
        }],
        columns: SelectedColumns::Items(
            vec![SelectItem {
                name: column.clone(),
                value: PlanExpression::Column(ExpressionColumn {
                    column,
                    alias: SourceAlias::Unwritten,
                }),
            }]
            .into(),
        ),
        condition: RowCondition::Every,
        probe: ProbeMark::Unmarked,
        count: CountMark::Unmarked,
    });
    assert_eq!(service.producer_select(step, &observation.columns), select);
}
fn check_inventory(service: &impl RelationsServicePort) {
    assert_eq!(
        service.file_inventory(),
        RelationLookup::Found(Relation::FilesystemFile)
    );
}
