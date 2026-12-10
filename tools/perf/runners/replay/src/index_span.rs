//! Reproduce the table index-build instrumentation call retained from the Django reference.
use crate::{capture::Capture, error::ReplayError, operation::OperationId};
use instrumentation::{Instruments, MeasurementCount, PointName, count_literal, point_literal};

/// Name of the case that independently captured this point's totals.
pub const REFERENCE: OperationId = OperationId::new("capture.table.index_build");
/// The operation registered by the historic measure benchmark.
pub const OFF_REPLAY: OperationId = OperationId::new("measure.instruments.span");
/// Stable product point at the Ryo row-lookup boundary.
const BUILD_POINT: PointName = point_literal(b"table.row_lookup.build");

/// Input values observed in the original Ryo integration capture.
#[derive(Clone, Copy, Debug)]
pub struct CapturedIndexBuild {
    /// Ryo's named counters for this single completed call.
    counts: [MeasurementCount; 2],
}

/// Decode the verified input bytes from one authentic captured call.
///
/// # Errors
///
/// Fails if the wire record is malformed or the workload and operation count disagree.
pub fn restore(capture: &Capture) -> Result<CapturedIndexBuild, ReplayError> {
    let span = crate::composition::index_input(capture.single_artifact()?)?;
    let declared = capture.operation_count(OFF_REPLAY)?;
    if span.point.0 != <&str>::from(BUILD_POINT) || span.calls.0 != 1 || declared != span.calls.0 {
        return Err(crate::error::ReplayProblem::InvalidIndexSpan.into());
    }
    Ok(CapturedIndexBuild {
        counts: [
            MeasurementCount {
                name: count_literal(b"rows_in"),
                value: u64::from(span.rows_in).into(),
            },
            MeasurementCount {
                name: count_literal(b"rows_out"),
                value: u64::from(span.rows_out).into(),
            },
        ],
    })
}

/// Replays Ryo's index-build instrumentation call using the selected adapter.
#[derive(Debug)]
pub struct IndexSpan<I> {
    /// Adapter selected when constructing this workload.
    instruments: I,
}

impl<I: Instruments> IndexSpan<I> {
    /// Bind the adapter for every dispatch of this workload.
    pub const fn new(instruments: I) -> Self {
        Self { instruments }
    }

    /// Submit the point and named counts from one captured production call.
    pub fn dispatch(&self, span: &CapturedIndexBuild) {
        let start = self.instruments.enter(BUILD_POINT);
        self.instruments.leave(start, &span.counts);
    }
}
