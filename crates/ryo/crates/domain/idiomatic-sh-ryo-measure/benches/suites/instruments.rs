//! Replay the production Off adapter with arguments observed during a Django table index build.
use ryo_measure::{Instruments, PointName, RowsIn, RowsOut, Unmeasured, instruments::service::off};
use ryo_replay::{Capture, OperationId, Preparation, RecordingKit, ReplayCase, ReplayError};
use serde::Deserialize;
use std::hint::black_box;

/// The public port accepts a static point name. The runner verifies the captured bytes before parsing.
const CAPTURED_SPAN: &str =
    include_str!("../../tests/fixtures/instruments/django-index-build/span.toml");
/// Case whose captured point totals independently verify the test recorder.
const REFERENCE: OperationId = OperationId::new("capture.table.index_build");

/// Real captured arguments replayed through the shipped Off adapter.
pub(crate) struct SpanReplay;

/// Typed production call restored before each sample.
pub(crate) struct Span {
    /// Name of the dispatched instrumentation point.
    point: PointName,
    /// Rows consumed in the captured dispatch.
    input: RowsIn,
    /// Rows produced in the captured dispatch.
    output: RowsOut,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
/// Observed record read from the pinned Django capture.
struct CapturedSpan<'a> {
    /// Reference point identifier.
    point: &'a str,
    /// Number of completed reference calls.
    calls: u64,
    /// Rows consumed by those calls.
    rows_in: u64,
    /// Rows produced by those calls.
    rows_out: u64,
}

/// Issue the captured entry and exit through the selected instruments implementation.
fn dispatch<I>(adapter: &I, span: &Span) -> I::Start
where
    I: Instruments,
    I::Start: Clone,
{
    let start = adapter.enter(black_box(span.point));
    adapter.leave(start.clone(), black_box(span.input), black_box(span.output));
    start
}

impl<I: Instruments> ReplayCase<I> for SpanReplay {
    const OPERATION: OperationId = OperationId::new("measure.instruments.span");
    type Prepared = Span;
    type Expected = ();
    type Output<'a> = Unmeasured;

    fn prepare(capture: &Capture, _kit: I) -> Result<Preparation<Span, ()>, ReplayError> {
        if capture.only_input()? != CAPTURED_SPAN.as_bytes() {
            return Err(ReplayError::new(
                "the static span differs from the verified input",
            ));
        }
        let captured: CapturedSpan<'static> =
            toml::from_str(CAPTURED_SPAN).map_err(|error| ReplayError::new(error.to_string()))?;
        if captured.calls != 1
            || capture.operation_count(<Self as ReplayCase<I>>::OPERATION)? != captured.calls
        {
            return Err(ReplayError::new("expected one completed span"));
        }
        let span = Span {
            point: captured.point.into(),
            input: captured.rows_in.into(),
            output: captured.rows_out.into(),
        };
        // Check the exact calls with an observable adapter before timing the production no-op.
        let audit = RecordingKit::default();
        let _start = dispatch(&audit, &span);
        audit.verify_points(capture, REFERENCE)?;
        Ok(Preparation {
            prepared: span,
            expected: (),
        })
    }

    fn run(state: &mut Span) -> Unmeasured {
        dispatch(&off(), state)
    }

    fn verify<'a>((): &(), _actual: Unmeasured) -> Result<(), ReplayError>
    where
        Self::Prepared: 'a,
    {
        // Off's return type is the complete public result. Preparation checks the dispatch witness.
        Ok(())
    }
}
