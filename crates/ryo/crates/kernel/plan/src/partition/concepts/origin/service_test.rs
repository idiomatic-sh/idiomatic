//! Unit tests for backward node-origin tracing and native child-extent recognition.

use crate::cases::single_pack;
use crate::expansion::interface::{Expand as _, ExpandRequest};
use crate::expansion::service::{ExpansionService, calls};
use crate::expansion::types::ExpansionAccess;
use crate::partition::concepts::columns::types::Locality;
use crate::partition::concepts::origin::service::{
    ORIGIN_DEPTH, axis_orientation, native_child_extent, node_origin, union_demands,
};
use crate::partition::concepts::origin::types::AxisOrientation;
use crate::partition::types::NodeDemand;
use instrumentation::Off;
use ryo_operators::{Direction, OperatorCatalogService, StepNumber};
use ryo_relations::CatalogService;
use ryo_table::ColumnNumber;

#[test]
fn node_origin_and_axis_orientation_classify_directions_and_demands() {
    assert_eq!(
        axis_orientation(Direction::Ancestor),
        Some(AxisOrientation::Ancestor)
    );
    assert_eq!(
        axis_orientation(Direction::Descendant),
        Some(AxisOrientation::Descendant)
    );
    let single = NodeDemand::Column {
        step: StepNumber::from(0_usize),
        column: ColumnNumber::from(0_u32),
        keys: Vec::new(),
    };
    assert!(matches!(
        union_demands(vec![single]),
        NodeDemand::Column { .. }
    ));

    let pack = single_pack(
        "r0",
        "let e = select parent, child from \"syntax-child\";\nemit e subject \"parent\" key(\"child\");",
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
    let _extent = native_child_extent(&expanded.steps, StepNumber::from(0_usize));
    let local = vec![Locality::Local; calls(&expanded.steps).len()];
    let origin = node_origin(
        &expanded.steps,
        &local,
        StepNumber::from(0_usize),
        ColumnNumber::from(0_u32),
        ORIGIN_DEPTH,
    );
    assert!(origin.is_some());
}
