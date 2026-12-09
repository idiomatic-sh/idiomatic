//! Unit tests for fixed-point step locality classification.

use crate::cases::{ALPHA_ROOT_QUERY, single_pack};
use crate::expansion::interface::{Expand as _, ExpandRequest};
use crate::expansion::service::{ExpansionService, calls};
use crate::expansion::types::ExpansionAccess;
use crate::partition::concepts::anchors::types::AnchorMode;
use crate::partition::concepts::columns::types::Locality;
use crate::partition::concepts::locality::service::compute_local_steps;
use instrumentation::Off;
use ryo_operators::{OperatorCatalogService, RuleOrdinal};
use ryo_relations::CatalogService;

#[test]
fn compute_local_steps_marks_file_local_rule_steps_local() {
    let pack = single_pack("r0", ALPHA_ROOT_QUERY);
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
    let local = compute_local_steps(
        &expanded.steps,
        RuleOrdinal::from(0_u32),
        AnchorMode::Ordinary,
        &[],
    );
    assert_eq!(local.len(), calls(&expanded.steps).len());
    assert!(local.iter().all(|&loc| loc == Locality::Local));
}
