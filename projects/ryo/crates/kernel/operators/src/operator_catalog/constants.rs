//! The query-only join alias and the observed catalog lookup boundary.
use crate::run::types::OperatorsPoint;

/// The query alias that lowers to an executable select.
pub(super) const JOIN_SPELLING: &str = "join";
/// Measure the complete public schema calculation.
pub(super) const SHAPE_POINT: OperatorsPoint = OperatorsPoint::Shape;

/// Node identity used by the start and domain of an axis.
pub(crate) const AXIS_ID: ryo_table::NameText<'static> =
    ryo_table::table::service::name_literal(b"id");
/// Destination of a physical parent-to-child edge.
pub(crate) const AXIS_CHILD: ryo_table::NameText<'static> =
    ryo_table::table::service::name_literal(b"child");
/// Name of the node appended to an axis result.
pub(super) const AXIS_RELATED: ryo_table::NameText<'static> =
    ryo_table::table::service::name_literal(b"related");

/// Stable replay keys preserve capture attribution when kernel implementations move.
pub(crate) const COPY_MATCHING_POINT: &str =
    "ryo_operators::operator_catalog::concepts::columns::service::copy_matching";
/// Stable replay key for ordered input consumption, independent of source location.
pub(crate) const CONSUME_INPUTS_POINT: &str =
    "ryo_operators::operator_catalog::concepts::ordered_match_groups::service::consume_inputs";
/// Stable replay key for the ordered merge shared by both input sides.
pub(crate) const MERGE_KEYS_POINT: &str =
    "ryo_operators::operator_catalog::concepts::ordered_match_keys::service::merge_keys";
