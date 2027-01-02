//! Independent component replays for `direct_match` and its 8 executable subconcepts.

use crate::composition::{self, FixtureProvider};
use instrumentation::{Instruments, Off};
use ryo_language::author::types::ByteSlice;
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::syntax_tree_provider::interface::SyntaxTreeProviderServicePort as _;
use ryo_language::{ByteSpan, Count, Flag, NameText, Offset};
use ryo_operators::compare::schema::{ExtractProgram, ExtractedRowList};
use ryo_operators::direct_match::concepts::compiler::interface::CompilerServicePort;
use ryo_operators::direct_match::concepts::evaluator::interface::EvaluatorServicePort;
use ryo_operators::direct_match::concepts::flow_reachability::interface::FlowReachabilityServicePort;
use ryo_operators::direct_match::concepts::screener::interface::ScreenerServicePort;
use ryo_operators::direct_match::concepts::vm_ir::schema::SourceBytes;
use ryo_operators::direct_match::concepts::{
    compiler, decision_dag, evaluator, flow_reachability, matcher, screener, token_roots,
};
use ryo_operators::direct_match::interface::{
    DirectHitSinkServicePort, DirectMatchServicePort, DirectMatchStreamServicePort,
};
use ryo_operators::direct_match::schema::{
    DirectHit, DirectProgram, ExecutionProfile, FileContext,
};
use ryo_operators::direct_match::types::{
    DirectExtractPlan, ProfiledStreamExecutionRequest, StreamBind, StreamExecutionRequest,
};
use ryo_operators::direct_walk::schema::WalkAction;
use ryo_operators::walk_runner;
use ryo_replay::{
    Capture, OperationId, OracleChecks, Preparation, RecordingKit, ReplayCase, ReplayError,
};

/// Counting hit sink writer used to verify streaming `DirectMatchStreamServicePort` surfaces.
struct BenchHitSinkWriter {
    /// Total streamed hit count observed across chunks.
    count: usize,
}

impl DirectHitSinkServicePort for BenchHitSinkWriter {
    fn on_hits(&mut self, hits: &[DirectHit]) -> Result<(), WalkError> {
        self.count += hits.len();
        Ok(())
    }
}

/// Shared prepared state for executing a compiled `DirectProgram` against the frozen fixture.
pub(crate) struct CompiledFixture {
    /// Frozen source text loaded from the capture.
    pub(crate) source: String,
    /// Compiled `DirectProgram` built for the capture.
    pub(crate) program: DirectProgram,
    /// Recording instrumentation kit for replay verification.
    pub(crate) kit: RecordingKit,
}

/// Decode the frozen input text and expected numeric count from a capture directory.
pub(crate) fn load_text_and_count(capture: &Capture) -> Result<(String, usize), ReplayError> {
    let source = str::from_utf8(capture.file("input.txt")?)
        .map_err(|error| ReplayError::new(error.to_string()))?
        .trim()
        .to_owned();
    let expected = str::from_utf8(capture.file("expected.txt")?)
        .map_err(|error| ReplayError::new(error.to_string()))?
        .trim()
        .parse::<usize>()
        .map_err(|error| ReplayError::new(error.to_string()))?;
    Ok((source, expected))
}

/// Compile the sample pack once during `prepare` so timed `run` measures only execution.
pub(crate) fn prepare_compiled(
    capture: &Capture,
    kit: RecordingKit,
) -> Result<Preparation<CompiledFixture, usize>, ReplayError> {
    let (source, expected) = load_text_and_count(capture)?;
    let (grammar, plans) = composition::build_sample_pack(&source);
    let comp = compiler::factory::new(Off);
    let caps = FixtureProvider::for_source(source.as_bytes()).capabilities();
    let program = CompilerServicePort::compile_with_capabilities(&comp, &grammar, caps, &plans)
        .map_err(|error| ReplayError::new(error.to_string()))?;
    Ok(Preparation {
        prepared: CompiledFixture {
            source,
            program,
            kit,
        },
        expected,
    })
}

/// Record one exact numeric count verdict under `label`.
pub(crate) fn verify_count(
    checks: &mut OracleChecks,
    label: &str,
    expected: usize,
    actual: Result<usize, ReplayError>,
) {
    let verdict = match actual {
        Ok(got) if got == expected => Ok(()),
        Ok(got) => Err(ReplayError::new(format!("expected {expected}, got {got}"))),
        Err(err) => Err(err),
    };
    checks.check(label, verdict);
}

/// Exercise all `DirectMatchStreamServicePort` streaming entry points on `exec`.
fn verify_streaming_surface<E: DirectMatchServicePort>(
    exec: &mut E,
    program: &DirectProgram,
    source: &str,
    profile: &mut ExecutionProfile,
) -> Result<(), ReplayError> {
    let mut sink = BenchHitSinkWriter { count: 0 };
    DirectHitSinkServicePort::on_hits(&mut sink, &[])
        .map_err(|error| ReplayError::new(error.to_string()))?;
    let mut stream = E::StreamSession::from(StreamBind {
        service: exec,
        sink: &mut sink,
    });
    let s1 = DirectMatchStreamServicePort::execute_and_extract_streaming(
        &mut stream,
        StreamExecutionRequest {
            program,
            extract: DirectExtractPlan::None,
            file: FileContext::from("sample.rs"),
            source: ByteSlice::from(source.as_bytes()),
        },
    )
    .map_err(|error| ReplayError::new(error.to_string()))?;
    let s2 = DirectMatchStreamServicePort::execute_and_extract_diagnosed_streaming(
        &mut stream,
        StreamExecutionRequest {
            program,
            extract: DirectExtractPlan::None,
            file: FileContext::from("sample.rs"),
            source: ByteSlice::from(source.as_bytes()),
        },
    )
    .map_err(|error| ReplayError::new(error.to_string()))?;
    let s3 = DirectMatchStreamServicePort::execute_and_extract_profiled_streaming(
        &mut stream,
        ProfiledStreamExecutionRequest {
            program,
            extract: DirectExtractPlan::None,
            file: FileContext::from("sample.rs"),
            source: ByteSlice::from(source.as_bytes()),
            profile,
        },
    )
    .map_err(|error| ReplayError::new(error.to_string()))?;
    let s4 = DirectMatchStreamServicePort::execute_and_extract_diagnosed_profiled_streaming(
        &mut stream,
        ProfiledStreamExecutionRequest {
            program,
            extract: DirectExtractPlan::None,
            file: FileContext::from("sample.rs"),
            source: ByteSlice::from(source.as_bytes()),
            profile,
        },
    )
    .map_err(|error| ReplayError::new(error.to_string()))?;
    if s1.hits.len() != 2 || s2.hits.len() != 2 || s3.hits.len() != 2 || s4.hits.len() != 2 {
        return Err(ReplayError::new(
            "unexpected streaming direct_match hit count",
        ));
    }
    Ok(())
}

/// Exercise all remaining `direct_match`, `screener`, and `evaluator` contract entry points.
pub(crate) fn verify_surface() -> Result<(), ReplayError> {
    let source = "target";
    let (grammar, plans) = composition::build_sample_pack(source);
    let comp = compiler::factory::new(Off);
    let caps = FixtureProvider::for_source(source.as_bytes()).capabilities();
    let program = CompilerServicePort::compile_with_capabilities(&comp, &grammar, caps, &plans)
        .map_err(|error| ReplayError::new(error.to_string()))?;
    let empty_direct = CompilerServicePort::compile_with_capabilities(&comp, &grammar, caps, &[])
        .map_err(|error| ReplayError::new(error.to_string()))?;
    let empty_extract = ExtractProgram::empty(empty_direct);
    let provider = FixtureProvider::for_source(source.as_bytes());
    let sample_span = ByteSpan {
        start: Offset(0),
        end: Offset(6),
    };
    let _calls_provider = composition::build_calls_provider(sample_span, &[sample_span]);
    let _tokens_provider = composition::build_ident_tokens_provider(sample_span, &[sample_span]);

    let eval_guard = evaluator::factory::new(flow_reachability::factory::new(Off), Off);
    if EvaluatorServicePort::file_guards_hold(&eval_guard, &[], &[], FileContext::from("sample.rs"))
        != Flag::Raised
    {
        return Err(ReplayError::new("expected empty file guards to hold"));
    }

    let scr = screener::factory::new(eval_guard, Off);
    let mut scr_scratch = ScreenerServicePort::new_scratch(&scr);
    if ScreenerServicePort::screen_file(
        &scr,
        &mut scr_scratch,
        &program,
        FileContext::from("sample.rs"),
        SourceBytes::from(source.as_bytes()),
    ) != Flag::Raised
    {
        return Err(ReplayError::new("expected screener admission"));
    }
    if ScreenerServicePort::file_flags(&scr, &scr_scratch).has_token_roots != Flag::Raised {
        return Err(ReplayError::new("expected token-root demand flag"));
    }
    if ScreenerServicePort::mark_hit_rules(&scr, &mut scr_scratch, &program, &[]) != Flag::Lowered
        || ScreenerServicePort::mark_hit_rules_with_spans(&scr, &mut scr_scratch, &program, &[])
            != Flag::Lowered
    {
        return Err(ReplayError::new("expected no exclude rules for empty hits"));
    }

    let sc_eval = evaluator::factory::new(flow_reachability::factory::new(Off), Off);
    let eval = evaluator::factory::new(flow_reachability::factory::new(Off), Off);
    let pass = walk_runner::concepts::walk_pass::factory::new(
        screener::factory::new(sc_eval, Off),
        token_roots::factory::new(Off),
        Off,
    );
    let runner = walk_runner::factory::new(
        pass,
        matcher::factory::new(Off),
        decision_dag::factory::new(Off),
        eval,
        ryo_operators::lexical_scope::factory::new(Off),

        ryo_operators::flat_tree_validator::factory::new(Off),
        Off,);
    let mut exec = ryo_operators::factory::new(&provider, runner, Off);
    if DirectMatchServicePort::enter_directory(&exec, &program, NameText::from("src"))
        .map_err(|error| ReplayError::new(error.to_string()))?
        != WalkAction::Descend
    {
        return Err(ReplayError::new("expected directory descent"));
    }
    let mut profile = ExecutionProfile::from(&program);
    let profiled = DirectMatchServicePort::execute_profiled(
        &mut exec,
        &program,
        FileContext::from("sample.rs"),
        ByteSlice::from(source.as_bytes()),
        &mut profile,
    )
    .map_err(|error| ReplayError::new(error.to_string()))?;
    let diagnosed = DirectMatchServicePort::execute_diagnosed(
        &mut exec,
        &program,
        FileContext::from("sample.rs"),
        ByteSlice::from(source.as_bytes()),
    )
    .map_err(|error| ReplayError::new(error.to_string()))?;
    let mut rows = ExtractedRowList(Vec::new());
    DirectMatchServicePort::extract_rows(
        &mut exec,
        &empty_extract,
        FileContext::from("sample.rs"),
        ByteSlice::from(source.as_bytes()),
        &mut rows,
    )
    .map_err(|error| ReplayError::new(error.to_string()))?;
    let e1 = DirectMatchServicePort::execute_and_extract(
        &mut exec,
        &program,
        DirectExtractPlan::None,
        FileContext::from("sample.rs"),
        ByteSlice::from(source.as_bytes()),
    )
    .map_err(|error| ReplayError::new(error.to_string()))?;
    let e2 = DirectMatchServicePort::execute_and_extract_diagnosed(
        &mut exec,
        &program,
        DirectExtractPlan::None,
        FileContext::from("sample.rs"),
        ByteSlice::from(source.as_bytes()),
    )
    .map_err(|error| ReplayError::new(error.to_string()))?;
    let e3 = DirectMatchServicePort::execute_and_extract_profiled(
        &mut exec,
        &program,
        DirectExtractPlan::None,
        FileContext::from("sample.rs"),
        ByteSlice::from(source.as_bytes()),
        &mut profile,
    )
    .map_err(|error| ReplayError::new(error.to_string()))?;
    let e4 = DirectMatchServicePort::execute_and_extract_diagnosed_profiled(
        &mut exec,
        &program,
        DirectExtractPlan::None,
        FileContext::from("sample.rs"),
        ByteSlice::from(source.as_bytes()),
        &mut profile,
    )
    .map_err(|error| ReplayError::new(error.to_string()))?;
    if profiled.hits.len() != 2
        || diagnosed.hits.len() != 2
        || e1.hits.len() != 2
        || e2.hits.len() != 2
        || e3.hits.len() != 2
        || e4.hits.len() != 2
    {
        return Err(ReplayError::new("unexpected direct_match surface result"));
    }
    verify_streaming_surface(&mut exec, &program, source, &mut profile)
}

/// Per-component instrumentation slots for `direct_match` replays.
struct DirectKits<D, S, T, K, M, E> {
    /// Instrumentation kit for `direct_match`.
    direct: D,
    /// Instrumentation kit for `screener`.
    screener: S,
    /// Instrumentation kit for `decision_dag`.
    trie: T,
    /// Instrumentation kit for `token_roots`.
    token: K,
    /// Instrumentation kit for `matcher`.
    matcher: M,
    /// Instrumentation kit for `evaluator`.
    eval: E,
}

/// Execute `program` on `FixtureProvider` with per-component instrumentation slots.
fn execute_with_kits<D, S, T, K, M, E>(
    source: &str,
    program: &DirectProgram,
    kits: DirectKits<D, S, T, K, M, E>,
) -> Result<usize, ReplayError>
where
    D: Instruments,
    S: Instruments,
    T: Instruments,
    K: Instruments,
    M: Instruments,
    E: Instruments,
{
    let provider = FixtureProvider::for_source(source.as_bytes());
    let sc_eval = evaluator::factory::new(flow_reachability::factory::new(Off), Off);
    let eval = evaluator::factory::new(flow_reachability::factory::new(Off), kits.eval);
    let pass = walk_runner::concepts::walk_pass::factory::new(
        screener::factory::new(sc_eval, kits.screener),
        token_roots::factory::new(kits.token),
        Off,
    );
    let runner = walk_runner::factory::new(
        pass,
        matcher::factory::new(kits.matcher),
        decision_dag::factory::new(kits.trie),
        eval,
        ryo_operators::lexical_scope::factory::new(Off),

        ryo_operators::flat_tree_validator::factory::new(Off),
        Off,);
    let mut exec = ryo_operators::factory::new(&provider, runner, kits.direct);
    let outcome = DirectMatchServicePort::execute(
        &mut exec,
        program,
        FileContext::from("sample.rs"),
        ByteSlice::from(source.as_bytes()),
    )
    .map_err(|error| ReplayError::new(error.to_string()))?;
    Ok(outcome.hits.len())
}

/// Replay for `src/direct_match/service.rs`.
pub(crate) struct DirectMatchReplay;

impl ReplayCase<RecordingKit> for DirectMatchReplay {
    const OPERATION: OperationId = OperationId::new("operators.direct_match");
    type Prepared = CompiledFixture;
    type Expected = usize;
    type Output<'a> = Result<usize, ReplayError>;

    fn prepare(
        capture: &Capture,
        kit: RecordingKit,
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        prepare_compiled(capture, kit)
    }

    fn run(state: &mut Self::Prepared) -> Self::Output<'_> {
        execute_with_kits(
            &state.source,
            &state.program,
            DirectKits {
                direct: state.kit.clone(),
                screener: Off,
                trie: Off,
                token: Off,
                matcher: Off,
                eval: Off,
            },
        )
    }

    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        verify_count(checks, "hit-count", *expected, actual);
    }
}

/// Replay for `src/direct_match/concepts/compiler/service.rs`.
pub(crate) struct CompilerReplay;

impl ReplayCase<RecordingKit> for CompilerReplay {
    const OPERATION: OperationId = OperationId::new("operators.direct_match.compiler");
    type Prepared = (String, RecordingKit);
    type Expected = usize;
    type Output<'a> = Result<usize, ReplayError>;

    fn prepare(
        capture: &Capture,
        kit: RecordingKit,
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        let (source, expected) = load_text_and_count(capture)?;
        Ok(Preparation {
            prepared: (source, kit),
            expected,
        })
    }

    fn run(state: &mut Self::Prepared) -> Self::Output<'_> {
        let (grammar, plans) = composition::build_sample_pack(&state.0);
        let comp = compiler::factory::new(state.1.clone());
        let caps = FixtureProvider::for_source(state.0.as_bytes()).capabilities();
        let program = CompilerServicePort::compile_with_capabilities(&comp, &grammar, caps, &plans)
            .map_err(|error| ReplayError::new(error.to_string()))?;
        Ok(program.profile.clauses.0)
    }

    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        verify_count(checks, "clause-count", *expected, actual);
    }
}

/// Replay for `src/direct_match/concepts/screener/service.rs`.
pub(crate) struct ScreenerReplay;

impl ReplayCase<RecordingKit> for ScreenerReplay {
    const OPERATION: OperationId = OperationId::new("operators.direct_match.screener");
    type Prepared = CompiledFixture;
    type Expected = usize;
    type Output<'a> = Result<usize, ReplayError>;

    fn prepare(
        capture: &Capture,
        kit: RecordingKit,
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        prepare_compiled(capture, kit)
    }

    fn run(state: &mut Self::Prepared) -> Self::Output<'_> {
        execute_with_kits(
            &state.source,
            &state.program,
            DirectKits {
                direct: Off,
                screener: state.kit.clone(),
                trie: Off,
                token: Off,
                matcher: Off,
                eval: Off,
            },
        )
    }

    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        verify_count(checks, "hit-count", *expected, actual);
    }
}

/// Replay for `src/direct_match/concepts/decision_dag/service.rs`.
pub(crate) struct DecisionDagReplay;

impl ReplayCase<RecordingKit> for DecisionDagReplay {
    const OPERATION: OperationId = OperationId::new("operators.direct_match.decision_dag");
    type Prepared = CompiledFixture;
    type Expected = usize;
    type Output<'a> = Result<usize, ReplayError>;

    fn prepare(
        capture: &Capture,
        kit: RecordingKit,
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        prepare_compiled(capture, kit)
    }

    fn run(state: &mut Self::Prepared) -> Self::Output<'_> {
        execute_with_kits(
            &state.source,
            &state.program,
            DirectKits {
                direct: Off,
                screener: Off,
                trie: state
                    .kit
                    .at_point("ryo_operators::direct_match::concepts::decision_dag::service"),
                token: Off,
                matcher: Off,
                eval: Off,
            },
        )
    }

    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        verify_count(checks, "hit-count", *expected, actual);
    }
}

/// Replay for `src/direct_match/concepts/token_roots/service.rs`.
pub(crate) struct TokenRootsReplay;

impl ReplayCase<RecordingKit> for TokenRootsReplay {
    const OPERATION: OperationId = OperationId::new("operators.direct_match.token_roots");
    type Prepared = CompiledFixture;
    type Expected = usize;
    type Output<'a> = Result<usize, ReplayError>;

    fn prepare(
        capture: &Capture,
        kit: RecordingKit,
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        prepare_compiled(capture, kit)
    }

    fn run(state: &mut Self::Prepared) -> Self::Output<'_> {
        execute_with_kits(
            &state.source,
            &state.program,
            DirectKits {
                direct: Off,
                screener: Off,
                trie: Off,
                token: state
                    .kit
                    .at_batch_point("ryo_operators::direct_match::concepts::token_roots::service"),
                matcher: Off,
                eval: Off,
            },
        )
    }

    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        verify_count(checks, "hit-count", *expected, actual);
    }
}

/// Replay for `src/direct_match/concepts/matcher/service.rs`.
pub(crate) struct MatcherReplay;

impl ReplayCase<RecordingKit> for MatcherReplay {
    const OPERATION: OperationId = OperationId::new("operators.direct_match.matcher");
    type Prepared = CompiledFixture;
    type Expected = usize;
    type Output<'a> = Result<usize, ReplayError>;

    fn prepare(
        capture: &Capture,
        kit: RecordingKit,
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        prepare_compiled(capture, kit)
    }

    fn run(state: &mut Self::Prepared) -> Self::Output<'_> {
        execute_with_kits(
            &state.source,
            &state.program,
            DirectKits {
                direct: Off,
                screener: Off,
                trie: Off,
                token: Off,
                matcher: state
                    .kit
                    .at_point("ryo_operators::direct_match::concepts::matcher::service"),
                eval: Off,
            },
        )
    }

    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        verify_count(checks, "hit-count", *expected, actual);
    }
}

/// Replay for `src/direct_match/concepts/evaluator/service.rs`.
pub(crate) struct EvaluatorReplay;

impl ReplayCase<RecordingKit> for EvaluatorReplay {
    const OPERATION: OperationId = OperationId::new("operators.direct_match.evaluator");
    type Prepared = CompiledFixture;
    type Expected = usize;
    type Output<'a> = Result<usize, ReplayError>;

    fn prepare(
        capture: &Capture,
        kit: RecordingKit,
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        prepare_compiled(capture, kit)
    }

    fn run(state: &mut Self::Prepared) -> Self::Output<'_> {
        execute_with_kits(
            &state.source,
            &state.program,
            DirectKits {
                direct: Off,
                screener: Off,
                trie: Off,
                token: Off,
                matcher: Off,
                eval: state.kit.clone(),
            },
        )
    }

    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        verify_count(checks, "hit-count", *expected, actual);
    }
}

/// Replay for `src/direct_match/concepts/flow_reachability/service.rs`.
pub(crate) struct FlowReachabilityReplay;

impl ReplayCase<RecordingKit> for FlowReachabilityReplay {
    const OPERATION: OperationId = OperationId::new("operators.direct_match.flow_reachability");
    type Prepared = RecordingKit;
    type Expected = usize;
    type Output<'a> = Result<usize, ReplayError>;

    fn prepare(
        capture: &Capture,
        kit: RecordingKit,
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        let (source, expected_total) = load_text_and_count(capture)?;
        if source.is_empty() || expected_total == 0 {
            return Err(ReplayError::new("empty fixture input"));
        }
        Ok(Preparation {
            prepared: kit,
            expected: 1,
        })
    }

    fn run(state: &mut Self::Prepared) -> Self::Output<'_> {
        let (flow, query, owner) = composition::build_sample_flow();
        let reach = flow_reachability::factory::new(
            state.at_point("ryo_operators::direct_match::concepts::flow_reachability::service"),
        );
        let spans = FlowReachabilityServicePort::paths(&reach, &flow, Count(0), &query, owner)
            .map_err(|error| ReplayError::new(error.to_string()))?;
        Ok(spans.0.len())
    }

    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        verify_count(checks, "witness-count", *expected, actual);
    }
}
