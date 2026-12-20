//! Unit tests for file-anchoring rules and base relation scope checks.
use crate::cases::{ALPHA_ROOT_QUERY, TestEventLog, count_enters, count_leaves};
use crate::cases_test::graph as setup;
use crate::cases_test::lower_fixture;
use crate::expansion::interface::{ExpandRequest, ExpansionServicePort as _};
use crate::partition::concepts::anchors::interface::AnchorsServicePort;

use crate::partition::concepts::anchors::types::{AnchorMode, AnchorStatus, BaseScope, ScopeOnly};
use instrumentation::Off;
use ryo_operators::steps::types::StepNumber;

use ryo_relations::catalog::types::Relation;
use ryo_table::table::schema::Shape;
use ryo_table::table::types::CellKind;
use ryo_table::table::types::ColumnName;
use ryo_table::table::types::ShapeColumn;

#[test]
fn anchor_rules_distinguish_ordinary_and_sliced_modes() {
    assert_eq!(
        setup::anchors(Off).anchors(AnchorMode::Ordinary, CellKind::Span),
        AnchorStatus::Anchored
    );
    assert_eq!(
        setup::anchors(Off).anchors(AnchorMode::Sliced, CellKind::Span),
        AnchorStatus::Free
    );
    let shape = Shape::from(vec![ShapeColumn {
        name: ColumnName::from(String::from("sym")),
        kind: CellKind::Symbol,
    }]);
    assert_eq!(
        setup::anchors(Off).shape_has_anchor(&shape, AnchorMode::Ordinary),
        AnchorStatus::Free
    );
    let pack = lower_fixture::single_pack("r0", ALPHA_ROOT_QUERY);
    let ops = setup::operators(Off);
    let expanded = setup::expansion(setup::relations(Off), ops, Off).expand(ExpandRequest {
        pack: &pack,
        hosted: &[],
        declared: &[],
        bound_observations: &[],
    });
    assert_eq!(
        setup::anchors(Off).all_bases_scope_only(&expanded.steps),
        ScopeOnly::No
    );
    assert_eq!(
        setup::anchors(Off).is_wide_base(&expanded.steps, StepNumber::from(0_usize), &[]),
        BaseScope::Local
    );
}

#[test]
fn collect_only_project_relations_across_local_and_repeated_reads() {
    let log = TestEventLog::default();
    let point = "ryo_plan::partition::concepts::anchors::service::project_catalog_relations";
    assert_eq!(count_enters(&log.events(), point), 0);
    check(&super::factory::new(
        setup::columns(log.clone()),
        log.clone(),
    ));
    assert_eq!(count_enters(&log.events(), point), 1);
    assert_eq!(count_leaves(&log.events(), point), 1);
}

fn check(service: &impl AnchorsServicePort) {
    let pack = lower_fixture::single_pack(
        "mixed",
        r#"
let n = select id, file from "syntax-tree";
let a = select file, path from "module-identity";
let b = select file from "module-identity";
let joined = select l.file, l.id from n as l join a as r on l.file = r.file;
let answer = select l.file, l.id from joined as l join b as r on l.file = r.file;
emit answer subject file key(id);"#,
    );
    let expanded =
        setup::expansion(setup::relations(Off), setup::operators(Off), Off).expand(ExpandRequest {
            pack: &pack,
            hosted: &[],
            declared: &[],
            bound_observations: &[],
        });
    assert_eq!(
        service.project_catalog_relations(&expanded.steps).0,
        [Relation::ModuleIdentity]
    );
}
