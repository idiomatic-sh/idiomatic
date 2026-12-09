//! Unit tests for relation resolution, base steps, and context tables during expansion.

use crate::cases::single_pack;
use crate::expansion::interface::{Expand as _, ExpandRequest};
use crate::expansion::service::{ExpansionService, calls};
use crate::expansion::types::ExpansionAccess;
use crate::lower::types::RelationSource;
use instrumentation::Off;
use ryo_operators::{OperatorCall, OperatorCatalogService};
use ryo_relations::CatalogService;

#[test]
fn relation_resolution_records_catalog_base_steps() {
    let pack = single_pack(
        "r0",
        "let c = select id, file, span from \"comment\";\nemit c subject \"file\" key(\"span\");",
    );
    let expanded = ExpansionService::new(Off).expand(ExpandRequest {
        pack: &pack,
        context: &ExpansionAccess {
            catalog: &CatalogService,
            operators: &OperatorCatalogService::new(Off),
        },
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
