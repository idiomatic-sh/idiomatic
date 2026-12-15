//! Unit tests for file-anchoring rules and base relation scope checks.

use crate::cases::{ALPHA_ROOT_QUERY, TestEventLog, count_enters, count_leaves};
use crate::expansion::interface::{Expand as _, ExpandRequest};
use crate::lower_fixture::single_pack;
use crate::partition::concepts::anchors::interface::AnchorsServicePort;
use crate::partition::concepts::anchors::service::{
    all_bases_scope_only, anchors, is_wide_base, shape_has_anchor,
};
use crate::partition::concepts::anchors::types::{AnchorMode, AnchorStatus, BaseScope, ScopeOnly};
use instrumentation::Off;
use ryo_operators::{OperatorCatalogService, StepNumber};
use ryo_relations::{CatalogService, catalog::types::Relation};
use ryo_table::table::{
    schema::Shape,
    types::{CellKind, ColumnName, ShapeColumn},
};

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
    let ops = OperatorCatalogService::new(ryo_operators::OperatorItems::all(), Off);
    let expanded =
        crate::lower_fixture::expansion(CatalogService, ops, Off).expand(ExpandRequest {
            pack: &pack,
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

#[test]
fn collect_only_project_relations_across_local_and_repeated_reads() {
    let log = TestEventLog::default();
    let point = "ryo_plan::partition::concepts::anchors::service::project_catalog_relations";
    assert_eq!(count_enters(&log.events(), point), 0);
    check(&super::factory::new(log.clone()));
    assert_eq!(count_enters(&log.events(), point), 1);
    assert_eq!(count_leaves(&log.events(), point), 1);
}

fn check(service: &impl AnchorsServicePort) {
    let pack = single_pack(
        "mixed",
        r#"
let n = select id, file from "syntax-tree";
let a = select file, path from "module-identity";
let b = select file from "module-identity";
let joined = select l.file, l.id from n as l join a as r on l.file = r.file;
let answer = select l.file, l.id from joined as l join b as r on l.file = r.file;
emit answer subject file key(id);"#,
    );
    let expanded = crate::lower_fixture::expansion(
        CatalogService,
        OperatorCatalogService::new(ryo_operators::OperatorItems::all(), Off),
        Off,
    )
    .expand(ExpandRequest {
        pack: &pack,
        hosted: &[],
        declared: &[],
        bound_observations: &[],
    });
    assert_eq!(
        service.project_catalog_relations(&expanded.steps),
        [Relation::ModuleIdentity]
    );
}
