//! Replay the production Off adapter with arguments observed during a Django table index build.
use ryo_measure::{Instruments, PointName, RowsIn, RowsOut, Unmeasured, instruments::service::off};
use ryo_replay::{Capture, OperationId, RecordingKit, ReplayCase, ReplayError};
use std::hint::black_box;

/// The public port accepts a static point name. The runner verifies the captured bytes before parsing.
const SPANS: &str = include_str!("../../tests/fixtures/instruments/django-index-build/spans.tsv");
const REFERENCE: OperationId = OperationId::new("capture.table.index_build");

pub(crate) struct SpanReplay;

pub(crate) struct Span {
    point: PointName,
    input: RowsIn,
    output: RowsOut,
}

fn dispatch<I: Instruments>(adapter: &I, span: &Span) -> I::Start
where
    I::Start: Clone,
{
    let start = adapter.enter(black_box(span.point));
    adapter.leave(start.clone(), black_box(span.input), black_box(span.output));
    start
}

impl<I: Instruments> ReplayCase<I> for SpanReplay {
    const OPERATION: OperationId = OperationId::new("measure.instruments.span");
    type Prepared = Span;
    type Expected = Unmeasured;
    type Output<'a> = Unmeasured;

    fn prepare(capture: &Capture, _kit: I) -> Result<(Span, Unmeasured), ReplayError> {
        if capture.file("spans.tsv")? != SPANS.as_bytes() {
            return Err(ReplayError::new(
                "the static point names differ from the captured bytes",
            ));
        }
        let mut lines = SPANS.lines();
        if lines.next() != Some("point\tcalls\trows_in\trows_out") {
            return Err(ReplayError::new("unrecognized span columns"));
        }
        let line = lines
            .next()
            .ok_or_else(|| ReplayError::new("missing captured span"))?;
        if lines.next().is_some()
            || capture.operation_count(<Self as ReplayCase<I>>::OPERATION)? != 1
        {
            return Err(ReplayError::new("expected one completed span"));
        }
        let mut fields = line.split('\t');
        let (Some(point), Some("1"), Some(input), Some(output), None) = (
            fields.next(),
            fields.next(),
            fields.next(),
            fields.next(),
            fields.next(),
        ) else {
            return Err(ReplayError::new("invalid completed span"));
        };
        let count = |value: &str| {
            value
                .parse::<u64>()
                .map_err(|e| ReplayError::new(e.to_string()))
        };
        let span = Span {
            point: point.into(),
            input: count(input)?.into(),
            output: count(output)?.into(),
        };
        // Check the exact calls with an observable adapter before timing the production no-op.
        let audit = RecordingKit::default();
        let _start = dispatch(&audit, &span);
        audit.verify_points(capture, REFERENCE)?;
        Ok((span, Unmeasured))
    }

    fn run(span: &mut Span) -> Unmeasured {
        dispatch(&off(), span)
    }

    fn verify<'a>(expected: &Unmeasured, actual: Unmeasured) -> Result<(), ReplayError>
    where
        Self::Prepared: 'a,
    {
        if *expected != actual {
            return Err(ReplayError::new(
                "the default adapter returned a measured start",
            ));
        }
        Ok(())
    }
}
