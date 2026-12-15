//! The query-only join alias and the observed catalog lookup boundary.
use crate::run::types::OperatorsPoint;

/// The query alias that lowers to an executable select.
pub(super) const JOIN_SPELLING: &str = "join";
/// Measure the complete public schema calculation.
pub(super) const SHAPE_POINT: OperatorsPoint = OperatorsPoint::Shape;

/// Node identity used by the start and domain of an axis.
pub(crate) const AXIS_ID: ryo_table::table::types::NameText<'static> =
    ryo_table::table::types::NameText("id");
/// Destination of a physical parent-to-child edge.
pub(crate) const AXIS_CHILD: ryo_table::table::types::NameText<'static> =
    ryo_table::table::types::NameText("child");
/// Name of the node appended to an axis result.
pub(super) const AXIS_RELATED: ryo_table::table::types::NameText<'static> =
    ryo_table::table::types::NameText("related");
