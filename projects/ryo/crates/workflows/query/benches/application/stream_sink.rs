//! Replay workload exercising `StreamSinkService` through the workflow composition root.

use crate::inbound::use_cases::query::{ObservedWorkflow, PreparedQuery, QueryReplay};
use instrumentation::Instruments;
use ryo_language::connection::errors::WalkError;
use ryo_language::{KindBits, Offset};
use ryo_operators::direct_match::interface::DirectHitSinkServicePort;
use ryo_operators::direct_match::schema::{DirectHit, NodeIdentity, RuleOrdinal};
use ryo_query::inbound::use_cases::query::interface::QueryUseCase;
use ryo_query::inbound::use_cases::query::types::{
    BatchPath, ByteLength, ProfileRecording, RecordedProfile, StreamFileEntry, StreamQueryRequest,
};
use ryo_replay::{Capture, OperationId, OracleChecks, Preparation, ReplayCase, ReplayError};

/// Counting hit-sink witness covering `DirectHitSinkServicePort::on_hits` in replay preparation.
struct ReplayHitSinkWitness {
    /// Total hits observed across `on_hits` calls.
    seen: usize,
}

impl DirectHitSinkServicePort for ReplayHitSinkWitness {
    fn on_hits(&mut self, hits: &[DirectHit]) -> Result<(), WalkError> {
        self.seen = self.seen.saturating_add(hits.len());
        Ok(())
    }
}

/// Replay case exercising mid-file streaming hit-sink lifecycle via `QueryUseCase::query_stream`.
pub(crate) struct StreamSinkReplay;

impl<I: Instruments, W: QueryUseCase + 'static> ReplayCase<I, ObservedWorkflow<W>>
    for StreamSinkReplay
{
    const OPERATION: OperationId = OperationId::new("query.stream_sink");
    type Prepared = PreparedQuery<ObservedWorkflow<W>>;
    type Expected = usize;
    type Output<'a> = usize;

    fn prepare(
        capture: &Capture,
        kit: ObservedWorkflow<W>,
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        let mut witness = ReplayHitSinkWitness { seen: 0_usize };
        let sample = DirectHit {
            rule: RuleOrdinal(0_usize),
            id: NodeIdentity {
                start: Offset::from(0_u32),
                end: Offset::from(1_u32),
                kind: KindBits::from(0_u16),
            },
            start: Offset::from(0_u32),
            end: Offset::from(1_u32),
        };
        DirectHitSinkServicePort::on_hits(&mut witness, &[sample])
            .map_err(|err| ReplayError::new(err.to_string()))?;
        if witness.seen != 1_usize {
            return Err(ReplayError::new("hit sink witness failed to count hit"));
        }
        <QueryReplay as ReplayCase<I, ObservedWorkflow<W>>>::prepare(capture, kit)
    }

    fn run(state: &mut Self::Prepared) -> Self::Output<'_> {
        state.worker.reset_delivered();
        match state.worker.query_stream(StreamQueryRequest {
            stream_program: state.pack.clone(),
            entries: vec![StreamFileEntry {
                path: BatchPath(String::from("sample.txt")),
                estimated_bytes: ByteLength(
                    u64::try_from(state.input_bytes.len()).unwrap_or(0_u64),
                ),
            }],
            stream_recording: ProfileRecording::On,
        }) {
            Ok(report) => {
                let delivered = state.worker.delivered_hits();
                match report.profile {
                    RecordedProfile::Recorded(prof)
                        if report.stats.files_executed.0 == 1_usize
                            && delivered == prof.emitted_hits.0 =>
                    {
                        delivered
                    }
                    RecordedProfile::Recorded(_) | RecordedProfile::Off => 0_usize,
                }
            }
            Err(_) => 0_usize,
        }
    }

    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        checks.check(
            "findings",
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
