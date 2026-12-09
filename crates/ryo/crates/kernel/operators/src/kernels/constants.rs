//! Externally observed measurement points for kernel binding and execution.
use crate::operator_catalog::concepts::name::types::OperatorName;
use crate::operator_catalog::schema::collection;
use instrumentation::{PointName, point_literal};

/// Associate both measurement phases with the word declared by the catalog.
macro_rules! points {
    ($( $variant:ident($arguments:ident) => $module:ident, $word:literal; )+) => {
        /// Identify execution of this source operation.
        pub(crate) const fn kernel_point(name: OperatorName) -> PointName {
            match name {
                $(OperatorName::$variant => const { point_literal(concat!("operators.kernel.", $word).as_bytes()) },)+
                OperatorName::Join => const { point_literal(b"operators.kernel.select") },
            }
        }

        /// Identify binding of this source operation.
        pub(crate) const fn prepare_point(name: OperatorName) -> PointName {
            match name {
                $(OperatorName::$variant => const { point_literal(concat!("operators.prepare.", $word).as_bytes()) },)+
                OperatorName::Join => const { point_literal(b"operators.prepare.select") },
            }
        }
    };
}
collection!(points);

/// Measure a select while it probes a partner.
pub(crate) const SELECT_BAND: PointName = point_literal(b"operators.kernel.select.band");

/// Measure construction of the reachable graph for a seeded join.
pub(crate) const ADJACENCY: PointName = point_literal(b"operators.kernel.closure.adjacency");

/// Measure the keyed partner of an antijoin.
pub(crate) const ANTI_PROBE: PointName = point_literal(b"operators.kernel.antijoin.probe");

/// Measure the render call requested by a row operation.
pub(crate) const RENDER: PointName = point_literal(b"operators.render");
