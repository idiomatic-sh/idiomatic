//! Replay workload exercising `StreamSinkService` through the workflow composition root.

use crate::inbound::use_cases::query::{
    ObservedWorkflow, PreparedQuery, ReplayDeliverySnapshot, STREAM_REPLAY_NODE_COUNT,
};
use instrumentation::Instruments;
use ryo_engine::inbound::use_cases::query::interface::{QueryUseCase, StreamingEnabledServicePort};
use ryo_engine::inbound::use_cases::query::types::{
    BatchPath, BuiltRuleEntry, ByteLength, CompilePackRequest, ProfileRecording, RecordedProfile,
    RejectedFilePolicy, RuleName, StreamFileEntry, StreamQueryRequest,
};
use ryo_language::connection::errors::WalkError;
use ryo_language::{KindBits, Offset};
use ryo_operators::direct_match::interface::DirectHitSinkServicePort;
use ryo_operators::direct_match::schema::{DirectHit, NodeIdentity, RuleOrdinal};
use ryo_plan::query_builder::schema::{
    AutoAnchor, CaptureBinding, EmitExtent, QueryClause, QuerySpec, RuleArm,
};
use ryo_plan::query_builder::types::SuppressionPolicy;
use ryo_replay::{Capture, OperationId, OracleChecks, Preparation, ReplayCase, ReplayError};
use std::str;

/// Maximum bounded chunk size enforced by `StreamSinkService`.
const MAX_BOUNDED_CHUNK_HITS: usize = 8_192_usize;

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

/// Independent mid-file chunk, terminal tail, and profile observations for `StreamSinkReplay`.
pub(crate) struct StreamSinkOutput {
    /// Snapshot of independent `on_file_chunk` and `on_file` delivery counts.
    delivery: ReplayDeliverySnapshot,
    /// Emitted hit count reported by `RecordedProfile::Recorded`.
    profile_emitted_hits: usize,
    /// Executed file count reported by `StreamQueryReport`.
    files_executed: usize,
}

/// Replay case exercising mid-file streaming hit-sink lifecycle via `QueryUseCase::query_stream`.
pub(crate) struct StreamSinkReplay;

impl<I: Instruments, W: QueryUseCase + 'static> ReplayCase<I, ObservedWorkflow<W>>
    for StreamSinkReplay
where
    W::Transport: StreamingEnabledServicePort,
{
    const OPERATION: OperationId = OperationId::new("query.stream_sink");
    type Prepared = PreparedQuery<ObservedWorkflow<W>>;
    type Expected = usize;
    type Output<'a> = StreamSinkOutput;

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
        let input_bytes = capture.file("sample.txt")?.to_vec();
        let expected_bytes = capture.file("answer.txt")?;
        let expected_text = str::from_utf8(expected_bytes)
            .map_err(|err| ReplayError::new(format!("non-UTF-8 expected finding count: {err}")))?;
        let unit_expected: usize = expected_text
            .trim()
            .parse()
            .map_err(|err| ReplayError::new(format!("invalid expected finding count: {err}")))?;
        let expected = unit_expected
            .checked_mul(STREAM_REPLAY_NODE_COUNT)
            .ok_or_else(|| ReplayError::new("expected streaming hit count overflowed"))?;
        let mut root = AutoAnchor::kind("item");
        root.auto_bind = CaptureBinding::Named("x".into());
        let pack = kit
            .compile(CompilePackRequest::FromBuilt {
                rules: vec![BuiltRuleEntry {
                    name: RuleName(Box::from("r0")),
                    spec: QuerySpec::of(RuleArm::Emit {
                        clause: QueryClause::matching(root),
                        primary: "x".into(),
                        extent: EmitExtent::Primary,
                        suppression: SuppressionPolicy::None,
                    })
                    .into(),
                }],
                settings: Vec::new(),
            })
            .map_err(|err| ReplayError::new(format!("stream replay compile failed: {err}")))?;
        Ok(Preparation {
            prepared: PreparedQuery {
                worker: kit,
                pack,
                input_bytes,
            },
            expected,
        })
    }

    fn run(state: &mut Self::Prepared) -> Self::Output<'_> {
        state.worker.reset_delivered();
        let estimated_bytes =
            u64::try_from(STREAM_REPLAY_NODE_COUNT.saturating_mul(2_usize)).unwrap_or(0_u64);
        match state.worker.query_stream(StreamQueryRequest {
            stream_program: state.pack.clone(),
            entries: vec![StreamFileEntry {
                path: BatchPath(String::from("sample.txt")),
                estimated_bytes: ByteLength(estimated_bytes),
            }],
            additional_files: Vec::new(),
            stream_recording: ProfileRecording::On,
            rejected_policy: RejectedFilePolicy::ExcludeFromComparison,
        }) {
            Ok(report) => {
                let delivery = state.worker.delivery_snapshot();
                let profile_emitted_hits = match report.profile {
                    RecordedProfile::Recorded(prof) => prof.emitted_hits.0,
                    RecordedProfile::Off => 0_usize,
                };
                StreamSinkOutput {
                    delivery,
                    profile_emitted_hits,
                    files_executed: report.stats.files_executed.0,
                }
            }
            Err(_) => StreamSinkOutput {
                delivery: ReplayDeliverySnapshot {
                    chunk_hits: 0_usize,
                    chunk_calls: 0_usize,
                    max_chunk_len: 0_usize,
                    tail_hits: 0_usize,
                },
                profile_emitted_hits: 0_usize,
                files_executed: 0_usize,
            },
        }
    }

    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        let delivery = actual.delivery;
        let total = delivery.chunk_hits.saturating_add(delivery.tail_hits);
        checks.check(
            "stream_chunks",
            if delivery.chunk_calls > 0_usize
                && delivery.chunk_hits > 0_usize
                && delivery.tail_hits > 0_usize
                && delivery.max_chunk_len > 0_usize
                && delivery.max_chunk_len <= MAX_BOUNDED_CHUNK_HITS
            {
                Ok(())
            } else {
                Err(ReplayError::new(format!(
                    "expected mid-file bounded chunks and non-empty tail, got chunk_calls={} chunk_hits={} max_chunk_len={} tail_hits={}",
                    delivery.chunk_calls,
                    delivery.chunk_hits,
                    delivery.max_chunk_len,
                    delivery.tail_hits
                )))
            },
        );
        checks.check(
            "findings",
            if actual.files_executed == 1_usize
                && total == *expected
                && actual.profile_emitted_hits == *expected
            {
                Ok(())
            } else {
                Err(ReplayError::new(format!(
                    "expected {expected} findings across 1 file, got total={total} (chunk_hits={}, tail_hits={}) profile_emitted={} files_executed={}",
                    delivery.chunk_hits,
                    delivery.tail_hits,
                    actual.profile_emitted_hits,
                    actual.files_executed
                )))
            },
        );
    }
}
