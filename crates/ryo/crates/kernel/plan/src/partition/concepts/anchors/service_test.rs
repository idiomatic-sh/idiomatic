//! Unit tests for file-anchoring rules and base relation scope checks.

use crate::cases::{ALPHA_ROOT_QUERY, single_pack};
use crate::expansion::interface::{Expand as _, ExpandRequest};
use crate::expansion::service::ExpansionService;
use crate::expansion::types::ExpansionAccess;
use crate::partition::concepts::anchors::service::{
    all_bases_scope_only, anchors, is_wide_base, shape_has_anchor,
};
use crate::partition::concepts::anchors::types::{AnchorMode, AnchorStatus, BaseScope, ScopeOnly};
use instrumentation::Off;
use ryo_operators::{OperatorCatalogService, StepNumber};
use ryo_relations::CatalogService;
use ryo_table::{CellKind, ColumnName, Shape, ShapeColumn};

#[test]
fn anchor_rules_distinguish_ordinary_and_sliced_modes() {
    assert_eq!(
        anchors(AnchorMode::Ordinary, CellKind::Span),
        AnchorStatus::Anchored
    );
    assert_eq!(
        anchors(AnchorMode::Sliced, CellKind::Span),
        AnchorStatus::Free
    );
    let shape = Shape::from(vec![ShapeColumn {
        name: ColumnName::from(String::from("sym")),
        kind: CellKind::Symbol,
    }]);
    assert_eq!(
        shape_has_anchor(&shape, AnchorMode::Ordinary),
        AnchorStatus::Free
    );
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
    assert_eq!(all_bases_scope_only(&expanded.steps), ScopeOnly::No);
    assert_eq!(
        is_wide_base(&expanded.steps, StepNumber::from(0_usize), &[]),
        BaseScope::Local
    );
}
