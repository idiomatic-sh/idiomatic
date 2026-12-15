//! Unit tests for relation resolution, base steps, and context tables during expansion.
use super::interface::RelationsServicePort;
use crate::cases::ALPHA_ROOT_QUERY;
use crate::cases::{TestEventLog, count_enters, count_leaves};
use crate::expansion::concepts::pack::service as pack;
use crate::expansion::concepts::relations::service as relations;
use crate::expansion::concepts::state::types::{RelationKeyRef, ResolvedRelation};
use crate::expansion::interface::{ExpandRequest, ExpansionServicePort as _};
use crate::expansion::service::calls;
use crate::expansion::types::ExpandedFailure;
use crate::lower::types::{DeclaredShape, WrittenText};
use crate::lower::types::{PlanLoweringError, RelationSource};
use crate::lower_fixture;
use crate::partition::types::BaseUse;
use instrumentation::Off;
use ryo_operators::RelationInput;
use ryo_operators::{OperatorCall, OperatorCatalogService, OperatorItems, StepNumber};
use ryo_relations::CatalogService;
use ryo_relations::catalog::types::Relation;
use ryo_relations::description::types::RelationName;
use ryo_table::table::schema::Shape;
use ryo_table::table::types::ColumnName;

#[test]
fn relation_resolution_records_catalog_base_steps() {
    let projected = relations::producer_select(
        StepNumber::from(0_usize),
        &[ColumnName::from(String::from("file"))],
    );
    assert!(matches!(projected, OperatorCall::Select(_)));

    let pack = lower_fixture::single_pack(
        "r0",
        "let c = select id, file, span from \"comment\";\nemit c subject \"file\" key(\"span\");",
    );
    let ops = OperatorCatalogService::new(OperatorItems::all(), Off);
    let expanded = lower_fixture::expansion(CatalogService, ops, Off).expand(ExpandRequest {
        pack: &pack,
        hosted: &[],
        declared: &[],
        bound_observations: &[],
    });
    assert!(expanded.unplanned.is_empty());
    assert_eq!(expanded.relations.len(), 1);
    assert!(matches!(
        expanded.relations[0].source,
        RelationSource::Catalog(_)
    ));
    assert!(
        calls(&expanded.steps)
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
    let owner = lower_fixture::expansion(
        CatalogService,
        OperatorCatalogService::new(OperatorItems::all(), Off),
        log.clone(),
    );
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
    check(&super::factory::new(CatalogService, Off));
}
fn check(service: &impl RelationsServicePort) {
    assert_eq!(service.file_inventory(), Some(Relation::FilesystemFile));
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
    let mut graph = pack::new_expander(&request, None);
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
}
