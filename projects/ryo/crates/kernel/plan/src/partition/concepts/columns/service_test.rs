//! Unit tests for partition column lookup and shape matching helpers.

use crate::cases::{ALPHA_ROOT_QUERY, TestEventLog, count_enters, count_leaves};
use crate::expansion::interface::{Expand as _, ExpandRequest};
use crate::lower_fixture::single_pack;
use crate::partition::concepts::columns::interface::ColumnsServicePort;
use crate::partition::concepts::columns::service::{
    find_column_index, find_column_kind, same_column_names, shape_column,
};
use crate::partition::concepts::columns::types::{ShapeMatch, SubjectUse};
use instrumentation::Off;
use ryo_operators::{OperatorCatalogService, RuleOrdinal};
use ryo_relations::CatalogService;
use ryo_table::table::{
    schema::{ColumnNumber, Shape},
    types::{CellKind, ColumnName, NameText, ShapeColumn},
};
use std::collections::BTreeSet;

#[test]
fn column_lookup_and_shape_matching_resolve_by_name() {
    let shape = Shape::from(vec![
        ShapeColumn {
            name: ColumnName::from(String::from("id")),
            kind: CellKind::Node,
        },
        ShapeColumn {
            name: ColumnName::from(String::from("file")),
            kind: CellKind::File,
        },
    ]);
    assert_eq!(
        find_column_index(&shape, NameText::from("file")),
        Some(ColumnNumber::from(1_u32))
    );
    assert_eq!(
        find_column_kind(&shape, NameText::from("id")),
        Some(CellKind::Node)
    );
    assert_eq!(
        shape_column(&shape, ColumnNumber::from(0_u32)).map(|col| col.kind),
        Some(CellKind::Node)
    );
    assert_eq!(same_column_names(&shape, &shape), ShapeMatch::Same);
}

#[test]
fn propagate_file_subject_back_to_the_input() {
    let log = TestEventLog::default();
    let point = "ryo_plan::partition::concepts::columns::service::compute_subject_scopes";
    assert_eq!(count_enters(&log.events(), point), 0);
    check(&super::factory::new(log.clone()));
    assert_eq!(count_enters(&log.events(), point), 1);
    assert_eq!(count_leaves(&log.events(), point), 1);
}

fn check(service: &impl ColumnsServicePort) {
    let pack = single_pack("r0", ALPHA_ROOT_QUERY);
    let ops = OperatorCatalogService::new(ryo_operators::OperatorItems::all(), Off);
    let expanded =
        crate::lower_fixture::expansion(CatalogService, ops, Off).expand(ExpandRequest {
            pack: &pack,
            hosted: &[],
            declared: &[],
            bound_observations: &[],
        });
    let rule = RuleOrdinal::from(0_u32);
    assert_eq!(
        service.compute_subject_scopes(&expanded.steps, rule, &BTreeSet::new()),
        [
            SubjectUse::File(ColumnNumber::from(3_u32)),
            SubjectUse::File(ColumnNumber::from(1_u32))
        ]
    );
}
