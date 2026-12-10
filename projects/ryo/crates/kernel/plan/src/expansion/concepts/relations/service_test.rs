//! Unit tests for relation resolution, base steps, and context tables during expansion.

use crate::cases::single_pack;
use crate::expansion::concepts::relations::service::producer_select;
use crate::expansion::interface::{Expand as _, ExpandRequest};
use crate::expansion::service::{ExpansionService, calls};
use crate::lower::types::RelationSource;
use instrumentation::Off;
use ryo_operators::{OperatorCall, OperatorCatalogService, StepNumber};
use ryo_relations::CatalogService;
use ryo_table::ColumnName;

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
    let ops = OperatorCatalogService::new(Off);
    let expanded = ExpansionService::new(&CatalogService, &ops, Off).expand(ExpandRequest {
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
