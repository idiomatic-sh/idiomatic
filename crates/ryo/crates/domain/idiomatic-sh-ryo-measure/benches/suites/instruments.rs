//! Replay the recorded public adapter calls independently of the table package.
use ryo_measure::{Instruments, PointName, RowsIn, RowsOut};
use ryo_replay::{Capture, OperationId, ReplayCase, ReplayError};

/// The external point name has the static lifetime required by the production interface.
const SPANS: &str = include_str!("../../tests/fixtures/instruments/django-index-build/spans.tsv");

pub(crate) struct SpanReplay;

pub(crate) struct Span {
    point: PointName,
    input: RowsIn,
    output: RowsOut,
}

impl<I: Instruments> ReplayCase<I> for SpanReplay {
    const OPERATION: OperationId = OperationId::new("measure.instruments.span");
    type Prepared = (I, Vec<Span>);
    type Expected = usize;
    type Output<'a> = usize;

    fn prepare(capture: &Capture, kit: I) -> Result<(Self::Prepared, usize), ReplayError> {
        if capture.file("spans.tsv")? != SPANS.as_bytes() {
            return Err(ReplayError::new(
                "the recorded spans differ from this fixture",
            ));
        }
        let mut lines = SPANS.lines();
        if lines.next() != Some("point\tcalls\trows_in\trows_out") {
            return Err(ReplayError::new("unrecognized span columns"));
        }
        let mut spans = Vec::new();
        for line in lines {
            let mut fields = line.split('\t');
            let (Some(name), Some("1"), Some(input), Some(output), None) = (
                fields.next(),
                fields.next(),
                fields.next(),
                fields.next(),
                fields.next(),
            ) else {
                return Err(ReplayError::new("expected one completed span per row"));
            };
            let count = |value: &str| {
                value
                    .parse::<u64>()
                    .map_err(|e| ReplayError::new(e.to_string()))
            };
            spans.push(Span {
                point: name.into(),
                input: count(input)?.into(),
                output: count(output)?.into(),
            });
        }
        if spans.is_empty() {
            return Err(ReplayError::new("empty span trace"));
        }
        let expected = spans.len();
        Ok(((kit, spans), expected))
    }

    fn run((kit, spans): &mut Self::Prepared) -> usize {
        let mut calls = 0;
        for span in spans.iter() {
            let start = kit.enter(span.point);
            kit.leave(start, span.input, span.output);
            calls += 1;
        }
        calls
    }

    fn verify<'a>(expected: &usize, actual: usize) -> Result<(), ReplayError>
    where
        Self::Prepared: 'a,
    {
        if *expected != actual {
            return Err(ReplayError::new("incomplete span trace"));
        }
        Ok(())
    }
}
