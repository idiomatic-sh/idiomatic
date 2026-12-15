//! The query-only join alias and the observed catalog lookup boundary.
use crate::run::types::OperatorsPoint;
use ryo_table::table::types::NameText;

/// The query alias that lowers to an executable select.
pub(super) const JOIN_SPELLING: &str = "join";
/// Measure the complete public schema calculation.
pub(super) const SHAPE_POINT: OperatorsPoint = OperatorsPoint::Shape;

/// Node identity used by the start and domain of an axis.
pub(crate) const AXIS_ID: NameText<'static> = NameText("id");
/// Destination of a physical parent-to-child edge.
pub(crate) const AXIS_CHILD: NameText<'static> = NameText("child");
/// Name of the node appended to an axis result.
pub(super) const AXIS_RELATED: NameText<'static> = NameText("related");
