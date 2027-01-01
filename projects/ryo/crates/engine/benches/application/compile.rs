//! Replay workload exercising `CompileService` through the workflow composition root.

use crate::inbound::use_cases::query::{ObservedWorkflow, PreparedQuery, QueryReplay};
use instrumentation::Instruments;
use ryo_engine::inbound::use_cases::query::errors::QueryError;
use ryo_engine::inbound::use_cases::query::interface::{QueryUseCase, StreamingEnabledServicePort};
use ryo_engine::inbound::use_cases::query::types::{
    BatchBytes, BatchFiles, BatchPath, BatchRequest, BuiltRuleEntry, CompilePackRequest,
    CompiledPack, FileContextMeta, FileModulePath, ProfileRecording, RejectedFilePolicy, RuleName,
    SourceFile,
};
use ryo_language::Flag;
use ryo_plan::query_builder::schema::{
    AutoAnchor, CaptureBinding, EmitExtent, QueryClause, QuerySpec, RuleArm,
};
use ryo_plan::query_builder::types::SuppressionPolicy;
use ryo_replay::{Capture, OperationId, OracleChecks, Preparation, ReplayCase, ReplayError};

/// Compiled pack paired with borrowed replay context verified outside timed `run`.
pub(crate) struct CompileReplayOutput<'a, W> {
    /// Compiled pack returned by `CompileService`.
    pack: Result<CompiledPack, QueryError>,
    /// Workflow used during verification to prove the compiled pack executes accurately.
    worker: &'a W,
    /// Capture source bytes evaluated against the freshly compiled pack in `verify`.
    input_bytes: &'a [u8],
}

/// Replay case exercising `CompileService` pack compilation.
pub(crate) struct CompileReplay;

impl<I: Instruments, W: QueryUseCase + 'static> ReplayCase<I, ObservedWorkflow<W>> for CompileReplay
where
    W::Transport: StreamingEnabledServicePort,
{
    const OPERATION: OperationId = OperationId::new("query.compile");
    type Prepared = PreparedQuery<ObservedWorkflow<W>>;
    type Expected = usize;
    type Output<'a> = CompileReplayOutput<'a, ObservedWorkflow<W>>;

    fn prepare(
        capture: &Capture,
        kit: ObservedWorkflow<W>,
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        <QueryReplay as ReplayCase<I, ObservedWorkflow<W>>>::prepare(capture, kit)
    }

    fn run(state: &mut Self::Prepared) -> Self::Output<'_> {
        let mut root = AutoAnchor::kind("item");
        root.auto_bind = CaptureBinding::Named("x".into());
        let pack = state.worker.compile(CompilePackRequest::FromBuilt {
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
        });
        CompileReplayOutput {
            pack,
            worker: &state.worker,
            input_bytes: &state.input_bytes,
        }
    }

    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        let verdict = match actual.pack {
            Ok(pack) => {
                let rules = pack.domain.rule_count.0;
                let clauses = pack.profile.clauses.0;
                if rules != 1_usize || clauses != 1_usize {
                    Err(ReplayError::new(format!(
                        "expected 1 compiled rule and 1 clause, got rules={rules} clauses={clauses}"
                    )))
                } else {
                    match actual.worker.query(BatchRequest {
                        program: pack,
                        files: BatchFiles::Memory(vec![SourceFile {
                            path: BatchPath(String::from("sample.txt")),
                            source: BatchBytes(actual.input_bytes.to_vec()),
                            meta: FileContextMeta {
                                executable: Flag::Lowered,
                                readable: Flag::Raised,
                                module: FileModulePath(Box::from("")),
                            },
                        }]),
                        additional_files: Vec::new(),
                        recording: ProfileRecording::Off,
                        rejected_policy: RejectedFilePolicy::ExcludeFromComparison,
                    }) {
                        Ok(report) => {
                            let findings: usize =
                                report.files.iter().map(|file| file.hits.len()).sum();
                            if findings == *expected {
                                Ok(())
                            } else {
                                Err(ReplayError::new(format!(
                                    "expected {expected} findings from compiled pack, got {findings}"
                                )))
                            }
                        }
                        Err(err) => Err(ReplayError::new(format!(
                            "executing compiled pack failed: {err}"
                        ))),
                    }
                }
            }
            Err(err) => Err(ReplayError::new(format!("compile failed: {err}"))),
        };
        checks.check("findings", verdict);
    }
}
