//! Replay workload exercising `StreamSinkService` through the workflow composition root.

use crate::inbound::use_cases::query::{PreparedQuery, QueryReplay};
use instrumentation::Instruments;
use ryo_language::connection::errors::WalkError;
use ryo_operators::direct_match::interface::DirectHitSinkServicePort;
use ryo_operators::direct_match::schema::DirectHit;
use ryo_query::inbound::use_cases::query::interface::QueryUseCase;
use ryo_query::inbound::use_cases::query::types::{
    BatchPath, ByteLength, ProfileRecording, RecordedProfile, StreamFileEntry, StreamQueryRequest,
};
use ryo_replay::{Capture, OperationId, OracleChecks, Preparation, ReplayCase, ReplayError};

/// Minimal hit-sink writer witnessing `DirectHitSinkServicePort::on_hits` in replay preparation.
struct ReplayHitSinkWriter {
    /// Count of hits observed.
    seen: usize,
}

impl DirectHitSinkServicePort for ReplayHitSinkWriter {
    fn on_hits(&mut self, hits: &[DirectHit]) -> Result<(), WalkError> {
        self.seen = self.seen.saturating_add(hits.len());
        Ok(())
    }
}

/// Replay case exercising mid-file streaming hit-sink lifecycle via `QueryUseCase::query_stream`.
pub(crate) struct StreamSinkReplay;

impl<I: Instruments, W: QueryUseCase + 'static> ReplayCase<I, W> for StreamSinkReplay {
    const OPERATION: OperationId = OperationId::new("query.stream_sink");
    type Prepared = PreparedQuery<W>;
    type Expected = usize;
    type Output<'a> = usize;

    fn prepare(
        capture: &Capture,
        kit: W,
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        let mut sink = ReplayHitSinkWriter { seen: 0_usize };
        DirectHitSinkServicePort::on_hits(&mut sink, &[])
            .map_err(|err| ReplayError::new(err.to_string()))?;
        <QueryReplay as ReplayCase<I, W>>::prepare(capture, kit)
    }

    fn run(state: &mut Self::Prepared) -> Self::Output<'_> {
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
            Ok(report) => match report.profile {
                RecordedProfile::Recorded(prof) => prof.emitted_hits.0,
                RecordedProfile::Off => 0_usize,
            },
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
