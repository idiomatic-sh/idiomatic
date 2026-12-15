//! Unit tests for relation resolution, base steps, and context tables during expansion.

use crate::expansion::concepts::relations::service::producer_select;
use crate::expansion::interface::{Expand as _, ExpandRequest};
use crate::expansion::service::calls;
use crate::lower::service_test::lower_fixture::single_pack;
use crate::lower::types::RelationSource;
use instrumentation::Off;
use ryo_operators::{OperatorCall, OperatorCatalogService, StepNumber};
use ryo_relations::CatalogService;
use ryo_table::table::types::ColumnName;

#[test]
fn relation_resolution_records_catalog_base_steps() {
    let projected = producer_select(
        StepNumber::from(0_usize),
        &[ColumnName::from(String::from("file"))],
    );
    assert!(matches!(projected, OperatorCall::Select(_)));

    let pack = single_pack(
        "r0",
        "let c = select id, file, span from \"comment\";\nemit c subject \"file\" key(\"span\");",
    );
    let ops = OperatorCatalogService::new(ryo_operators::OperatorItems::all(), Off);
    let expanded = crate::lower::service_test::lower_fixture::expansion(CatalogService, ops, Off)
        .expand(ExpandRequest {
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
    use crate::cases::{TestEventLog, count_enters, count_leaves};
    use crate::expansion::types::ExpandedFailure;
    use crate::lower::types::PlanLoweringError;
    let pack = single_pack(
        "r0",
        "let hits = select id, file, span from \"missing-relation\"; emit hits subject file key(span);",
    );
    let log = TestEventLog::default();
    let owner = crate::lower::service_test::lower_fixture::expansion(
        CatalogService,
        OperatorCatalogService::new(ryo_operators::OperatorItems::all(), Off),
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
