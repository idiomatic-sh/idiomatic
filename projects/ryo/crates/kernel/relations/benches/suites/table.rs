//! Replay workload exercising `TableServicePort` over captured inputs.

use instrumentation::Instruments;
use ryo_relations::table::interface::TableServicePort;
use ryo_relations::table::types::Offset;
use ryo_replay::{Capture, OperationId, OracleChecks, Preparation, ReplayCase, ReplayError};
use std::str;

/// Replay case covering `TableServicePort::byte_span`.
pub(crate) struct TableReplay;

/// Prepared table service state for replay measurement.
pub(crate) struct PreparedTable<W: TableServicePort> {
    /// Table service under replay.
    worker: W,
    /// Captured start offset.
    start: Offset,
    /// Captured end offset.
    end: Offset,
}

impl<I: Instruments, W: TableServicePort + 'static> ReplayCase<I, W> for TableReplay {
    const OPERATION: OperationId = OperationId::new("table.byte_span");
    type Prepared = PreparedTable<W>;
    type Expected = u32;
    type Output<'a> = u32;

    fn prepare(
        capture: &Capture,
        kit: W,
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        let input_bytes = capture.file("input.txt")?;
        let input_text = str::from_utf8(input_bytes)
            .map_err(|err| ReplayError::new(format!("non-UTF-8 span input: {err}")))?;
        let mut parts = input_text.split_whitespace();
        let start_raw: u32 = parts
            .next()
            .ok_or_else(|| ReplayError::new("missing start offset"))?
            .parse()
            .map_err(|err| ReplayError::new(format!("invalid start offset: {err}")))?;
        let end_raw: u32 = parts
            .next()
            .ok_or_else(|| ReplayError::new("missing end offset"))?
            .parse()
            .map_err(|err| ReplayError::new(format!("invalid end offset: {err}")))?;
        let expected_bytes = capture.file("answer.txt")?;
        let expected_text = str::from_utf8(expected_bytes)
            .map_err(|err| ReplayError::new(format!("non-UTF-8 expected width: {err}")))?;
        let expected: u32 = expected_text
            .trim()
            .parse()
            .map_err(|err| ReplayError::new(format!("invalid expected width: {err}")))?;
        Ok(Preparation {
            prepared: PreparedTable {
                worker: kit,
                start: Offset::from(start_raw),
                end: Offset::from(end_raw),
            },
            expected,
        })
    }

    fn run(state: &mut Self::Prepared) -> Self::Output<'_> {
        let span = state.worker.byte_span(state.start, state.end);
        u32::from(span.end).saturating_sub(u32::from(span.start))
    }

    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        checks.check(
            "width",
            if actual == *expected {
                Ok(())
            } else {
                Err(ReplayError::new(format!(
                    "expected {expected}, got {actual}"
                )))
            },
        );
    }
}
