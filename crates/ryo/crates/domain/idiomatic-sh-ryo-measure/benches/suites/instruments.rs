//! Replay the production Off adapter with arguments observed during a Django table index build.
use ryo_measure::{Instruments, PointName, RowsIn, RowsOut, Unmeasured, instruments::service::off};
use ryo_replay_core::{Capture, OperationId, Preparation, ReplayCase, ReplayError};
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
        let audit = SpanAudit::default();
        let _start = dispatch(&audit, &span);
        audit.0.verify_points(capture, REFERENCE)?;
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

/// Measure's bench-local instrumentation witness. Its production library has no replay dependency.
#[derive(Clone, Debug, Default)]
pub(crate) struct SpanAudit(ryo_replay_core::ReplayObservations);

impl From<ryo_replay_core::ReplayObservations> for SpanAudit {
    fn from(value: ryo_replay_core::ReplayObservations) -> Self {
        Self(value)
    }
}

impl Instruments for SpanAudit {
    type Start = ryo_replay_core::ObservationStart;
    fn enter(&self, point: PointName) -> Self::Start {
        self.0.enter(<&str>::from(point).into())
    }
    fn leave(&self, start: Self::Start, rows_in: RowsIn, rows_out: RowsOut) {
        self.0
            .leave(start, u64::from(rows_in).into(), u64::from(rows_out).into());
    }
    fn outcome(&self, point: PointName, outcome: ryo_measure::OutcomeName) {
        self.0
            .outcome(<&str>::from(point).into(), <&str>::from(outcome).into());
    }
}

/// Bind this bootstrap case to a real measurement implementation and the shared recorder.
///
/// # Errors
///
/// Reports a failed capture or replay verification.
pub(crate) fn register<W>(
    suite: &mut ryo_replay_core::Suite<W>,
    manifest: &std::path::Path,
) -> Result<(), ReplayError>
where
    W: std::io::Write,
{
    fn bind<I>(observed: ryo_replay_core::ReplayObservations) -> I
    where
        I: Instruments + From<ryo_replay_core::ReplayObservations>,
    {
        I::from(observed)
    }
    suite.run::<SpanReplay, SpanAudit>(manifest, bind::<SpanAudit>)
}
