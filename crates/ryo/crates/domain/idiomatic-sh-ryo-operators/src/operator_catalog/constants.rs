//! The query-only join alias and the observed catalog lookup boundary.
use instrumentation::{PointName, point_literal};

/// The query alias that lowers to an executable select.
pub(super) const JOIN_SPELLING: &str = "join";
/// Measure the complete public schema calculation.
pub(super) const SHAPE_POINT: PointName = point_literal(b"operators.catalog.shape");

/// Node identity used by the start and domain of an axis.
pub(super) const AXIS_ID: ryo_table::NameText<'static> =
    ryo_table::table::service::name_literal(b"id");
/// Destination of a physical parent-to-child edge.
pub(super) const AXIS_CHILD: ryo_table::NameText<'static> =
    ryo_table::table::service::name_literal(b"child");
/// Name of the node appended to an axis result.
pub(super) const AXIS_RELATED: ryo_table::NameText<'static> =
    ryo_table::table::service::name_literal(b"related");
