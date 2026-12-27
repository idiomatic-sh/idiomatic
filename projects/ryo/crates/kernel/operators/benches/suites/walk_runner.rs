//! Independent component replays for `walk_runner` and its `walk_pass` subconcept.

use super::direct_match::{self, CompiledFixture};
use crate::composition::{self, FixtureProvider};
use instrumentation::{Instruments, Off};
use ryo_language::author::types::ByteSlice;
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::syntax_tree::interface::{
    LexicalFileServicePort, PreorderVisitorServicePort, SyntaxTreeServicePort,
};
use ryo_language::walk::concepts::syntax_tree::schema::NodeInterest;
use ryo_language::walk::concepts::syntax_tree_provider::interface::{
    SyntaxTreeProviderServicePort, SyntaxTreeSessionServicePort as _,
};
use ryo_language::walk::concepts::tree_consumer::interface::{
    TreeConsumerServicePort, TreeWalkServicePort,
};
use ryo_language::{ByteSpan, Flag, NameText};
use ryo_operators::direct_match::concepts::compiler::interface::CompilerServicePort;
use ryo_operators::direct_match::concepts::matcher::interface::MatcherServicePort;
use ryo_operators::direct_match::concepts::trie_dispatch::interface::TrieDispatchServicePort;
use ryo_operators::direct_match::concepts::{
    compiler, evaluator, flow_reachability, matcher, screener, token_roots, trie_dispatch,
};
use ryo_operators::direct_match::interface::DirectMatchServicePort;
use ryo_operators::direct_match::schema::{
    DirectProgram, FileContext, QuietMatcherObserver, QuietObserver, ScreenMode, SourceBytes,
};
use ryo_operators::walk_runner;
use ryo_operators::walk_runner::concepts::walk_pass::interface::{
    WalkPassServicePort, WalkPassSessionServicePort as _,
};
use ryo_operators::walk_runner::concepts::walk_pass::types::{WalkPassInput, WalkPassScratch};
use ryo_operators::walk_runner::interface::WalkRunnerServicePort;
use ryo_replay::{
    Capture, OperationId, OracleChecks, Preparation, RecordingKit, ReplayCase, ReplayError,
};

/// Tree consumer probing `PreorderVisitorServicePort::interest` and `visit_leaf` on `walk_pass`.
struct PassProbe<'a, P: WalkPassServicePort, M: MatcherServicePort, Td: TrieDispatchServicePort> {
    /// Walk pass service under test.
    pass: &'a P,
    /// Walk pass scratch paired with `pass`.
    pass_scratch: &'a mut WalkPassScratch,
    /// Matcher service paired with `pass`.
    matcher: &'a M,
    /// Trie dispatch service paired with `pass`.
    trie_dispatch: &'a Td,
    /// Compiled program under test.
    program: &'a DirectProgram,
    /// Borrowed source bytes for the walk.
    source: SourceBytes<'a>,
    /// Recorded root node interest verdict.
    observed_interest: NodeInterest,
}

/// Bound tree walk for `PassProbe`.
struct PassProbeWalk<
    'a,
    'p,
    P: WalkPassServicePort,
    M: MatcherServicePort,
    Td: TrieDispatchServicePort,
    T,
> {
    /// Outer probe state.
    probe: &'a mut PassProbe<'p, P, M, Td>,
    /// Borrowed live syntax tree.
    tree: &'a T,
}

impl<'a, 'p, P: WalkPassServicePort, M: MatcherServicePort, Td: TrieDispatchServicePort, T>
    From<(&'a mut PassProbe<'p, P, M, Td>, &'a T)> for PassProbeWalk<'a, 'p, P, M, Td, T>
{
    fn from((probe, tree): (&'a mut PassProbe<'p, P, M, Td>, &'a T)) -> Self {
        Self { probe, tree }
    }
}

/// No-op lexical walk for `PassProbe`.
struct PassProbeLexicalWalk;

impl<'a, 'p, P: WalkPassServicePort, M: MatcherServicePort, Td: TrieDispatchServicePort, L>
    From<(&'a mut PassProbe<'p, P, M, Td>, &'a L)> for PassProbeLexicalWalk
{
    fn from(_: (&'a mut PassProbe<'p, P, M, Td>, &'a L)) -> Self {
        Self
    }
}

impl TreeWalkServicePort for PassProbeLexicalWalk {
    fn run(&mut self) -> Result<(), WalkError> {
        Ok(())
    }
}

impl<'p, P: WalkPassServicePort, M: MatcherServicePort, Td: TrieDispatchServicePort>
    TreeConsumerServicePort for PassProbe<'p, P, M, Td>
{
    fn finish_unreported(&mut self) {}
    fn syntax_diagnostic(&mut self, span: ByteSpan) {
        let ByteSpan { .. } = span;
    }
    type Walk<'a, T: SyntaxTreeServicePort + 'a>
        = PassProbeWalk<'a, 'p, P, M, Td, T>
    where
        Self: 'a;
    type LexicalWalk<'a, L: LexicalFileServicePort + 'a>
        = PassProbeLexicalWalk
    where
        Self: 'a;
}

impl<P, M, Td, T> TreeWalkServicePort for PassProbeWalk<'_, '_, P, M, Td, T>
where
    P: WalkPassServicePort,
    M: MatcherServicePort,
    Td: TrieDispatchServicePort,
    T: SyntaxTreeServicePort,
{
    fn run(&mut self) -> Result<(), WalkError> {
        let mut m_scratch = self.probe.matcher.new_scratch();
        let mut m_sess = M::Session::from((
            self.probe.matcher,
            &mut m_scratch,
            self.tree,
            QuietMatcherObserver,
        ));
        let mut td_scratch = self.probe.trie_dispatch.new_scratch();
        let mut td_sess = Td::Session::from((self.probe.trie_dispatch, &mut td_scratch, self.tree));
        let mut observer = QuietObserver;
        let input = WalkPassInput {
            program: self.probe.program,
            source: self.probe.source,
            observer: &mut observer,
        };
        let mut session = P::Session::from((
            self.probe.pass,
            &mut *self.probe.pass_scratch,
            self.tree,
            &mut m_sess,
            &mut td_sess,
            input,
        ));
        let _emit_plan = session.prepare_emit(self.probe.program);
        let root = self.tree.root();
        let facts = self.tree.node(root);
        self.probe.observed_interest = PreorderVisitorServicePort::interest(&session, facts.kind);
        PreorderVisitorServicePort::visit_leaf(&mut session, root, facts)?;
        Ok(())
    }
}

/// Exercise all remaining `walk_runner` and `walk_pass` contract entry points.
pub(crate) fn verify_surface() -> Result<(), ReplayError> {
    let source = "target";
    let (grammar, plans) = composition::build_sample_pack(source);
    let comp = compiler::factory::new(Off);
    let caps = FixtureProvider::for_source(source.as_bytes()).capabilities();
    let program = CompilerServicePort::compile_with_capabilities(&comp, &grammar, caps, &plans)
        .map_err(|error| ReplayError::new(error.to_string()))?;
    let sc_eval = evaluator::factory::new(flow_reachability::factory::new(Off), Off);
    let eval = evaluator::factory::new(flow_reachability::factory::new(Off), Off);
    let pass = walk_runner::concepts::walk_pass::factory::new(
        screener::factory::new(sc_eval, Off),
        token_roots::factory::new(Off),
        Off,
    );
    let mut pass_scratch = WalkPassServicePort::new_scratch(&pass);
    let pass_admitted = WalkPassServicePort::screen_file(
        &pass,
        &mut pass_scratch,
        &program,
        FileContext::from("sample.rs"),
        SourceBytes::from(source.as_bytes()),
    );
    if pass_admitted != Flag::Raised {
        return Err(ReplayError::new("expected walk_pass admission"));
    }
    let pass_flags = WalkPassServicePort::file_flags(&pass, &pass_scratch);
    if pass_flags.has_token_roots != Flag::Raised {
        return Err(ReplayError::new("expected walk_pass token-root flag"));
    }
    let pass_ex = WalkPassServicePort::mark_hit_rules(&pass, &mut pass_scratch, &program, &[]);
    if pass_ex != Flag::Lowered {
        return Err(ReplayError::new("expected no exclude rules on walk_pass"));
    }

    let probe_provider = FixtureProvider::for_source(source.as_bytes());
    let probe_matcher = matcher::factory::new(Off);
    let probe_td = trie_dispatch::factory::new(Off);
    let mut probe = PassProbe {
        pass: &pass,
        pass_scratch: &mut pass_scratch,
        matcher: &probe_matcher,
        trie_dispatch: &probe_td,
        program: &program,
        source: SourceBytes::from(source.as_bytes()),
        observed_interest: NodeInterest::SkipSubtree,
    };
    let mut probe_storage = ();
    let mut probe_session = <FixtureProvider as SyntaxTreeProviderServicePort>::Session::from((
        &probe_provider,
        &mut probe,
        &mut probe_storage,
    ));
    let _acceptance = probe_session
        .open_tree(
            NameText::from("sample.rs"),
            ByteSlice::from(source.as_bytes()),
        )
        .map_err(|error| ReplayError::new(error.to_string()))?;
    if probe.observed_interest == NodeInterest::SkipSubtree {
        return Err(ReplayError::new(
            "expected non-skipped root interest on walk_pass",
        ));
    }

    let runner = walk_runner::factory::new(
        pass,
        matcher::factory::new(Off),
        trie_dispatch::factory::new(Off),
        eval,
        Off,
    );
    let mut runner_scratch = WalkRunnerServicePort::new_scratch(&runner);
    let runner_admitted = WalkRunnerServicePort::screen_file(
        &runner,
        &mut runner_scratch,
        &program,
        FileContext::from("sample.rs"),
        SourceBytes::from(source.as_bytes()),
    );
    if runner_admitted != Flag::Raised {
        return Err(ReplayError::new("expected walk_runner admission"));
    }
    let runner_flags = WalkRunnerServicePort::file_flags(&runner, &runner_scratch);
    if runner_flags.has_token_roots != Flag::Raised {
        return Err(ReplayError::new("expected walk_runner token-root flag"));
    }
    Ok(())
}

/// Execute `walk_runner` on `FixtureProvider` with per-component instrumentation kits.
fn run_walk_runner_with_kits(
    source: &str,
    program: &DirectProgram,
    runner_kit: impl Instruments,
    pass_kit: impl Instruments,
) -> Result<usize, ReplayError> {
    let provider = FixtureProvider::for_source(source.as_bytes());
    let sc_eval = evaluator::factory::new(flow_reachability::factory::new(Off), Off);
    let eval = evaluator::factory::new(flow_reachability::factory::new(Off), Off);
    let pass = walk_runner::concepts::walk_pass::factory::new(
        screener::factory::new(sc_eval, Off),
        token_roots::factory::new(Off),
        pass_kit,
    );
    let runner = walk_runner::factory::new(
        pass,
        matcher::factory::new(Off),
        trie_dispatch::factory::new(Off),
        eval,
        runner_kit,
    );
    let exec = ryo_operators::factory::new(&provider, runner, Off);
    let mut scratch = DirectMatchServicePort::new_scratch(&exec);
    let outcome = DirectMatchServicePort::execute(
        &exec,
        &mut scratch,
        program,
        FileContext::from("sample.rs"),
        ByteSlice::from(source.as_bytes()),
        ScreenMode::Screened,
    )
    .map_err(|error| ReplayError::new(error.to_string()))?;
    Ok(outcome.hits.len())
}

/// Replay for `src/walk_runner/service.rs`.
pub(crate) struct WalkRunnerReplay;

impl ReplayCase<RecordingKit> for WalkRunnerReplay {
    const OPERATION: OperationId = OperationId::new("operators.walk_runner");
    type Prepared = CompiledFixture;
    type Expected = usize;
    type Output<'a> = Result<usize, ReplayError>;

    fn prepare(
        capture: &Capture,
        kit: RecordingKit,
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        direct_match::prepare_compiled(capture, kit)
    }

    fn run(state: &mut Self::Prepared) -> Self::Output<'_> {
        run_walk_runner_with_kits(&state.source, &state.program, state.kit.clone(), Off)
    }

    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        direct_match::verify_count(checks, "hit-count", *expected, actual);
    }
}

/// Replay for `src/walk_runner/concepts/walk_pass/service.rs`.
pub(crate) struct WalkPassReplay;

impl ReplayCase<RecordingKit> for WalkPassReplay {
    const OPERATION: OperationId = OperationId::new("operators.walk_runner.walk_pass");
    type Prepared = CompiledFixture;
    type Expected = usize;
    type Output<'a> = Result<usize, ReplayError>;

    fn prepare(
        capture: &Capture,
        kit: RecordingKit,
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        direct_match::prepare_compiled(capture, kit)
    }

    fn run(state: &mut Self::Prepared) -> Self::Output<'_> {
        run_walk_runner_with_kits(&state.source, &state.program, Off, state.kit.clone())
    }

    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        direct_match::verify_count(checks, "hit-count", *expected, actual);
    }
}
