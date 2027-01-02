//! Independent component replays for `walk_runner` and its `walk_pass` subconcept.

use super::direct_match::{self, CompiledFixture};
use crate::composition::{self, FixtureProvider};
use instrumentation::{Instruments, Off};
use ryo_language::author::types::ByteSlice;
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::lexical_file::interface::LexicalFileServicePort;
use ryo_language::walk::concepts::syntax_tree::interface::{
    PreorderVisitorServicePort, SyntaxTreeServicePort,
};
use ryo_language::walk::concepts::syntax_tree::schema::{
    DiagnosticSpanList, KindMask, NodeInterest, TokenSelection,
};
use ryo_language::walk::concepts::syntax_tree_provider::interface::{
    SyntaxTreeProviderServicePort, SyntaxTreeSessionServicePort as _,
};
use ryo_language::walk::concepts::syntax_tree_provider::types::TreeSessionContext;
use ryo_language::walk::concepts::tree_consumer::interface::{
    TreeConsumerServicePort, TreeWalkServicePort,
};
use ryo_language::{ByteSpan, Count, Flag, NameText, Offset};
use ryo_operators::direct_match::concepts::compiler::interface::CompilerServicePort;
use ryo_operators::direct_match::concepts::decision_dag::interface::DecisionDagServicePort;
use ryo_operators::direct_match::concepts::evaluator::interface::{
    EvalStreamInput, EvaluatorServicePort, EvaluatorStreamServicePort, ExtractStreamInput,
    StreamTarget,
};
use ryo_operators::direct_match::concepts::matched_hits::schema::MatchedHits;
use ryo_operators::direct_match::concepts::matcher::interface::{
    MatcherLexicalSessionServicePort, MatcherServicePort, MatcherSessionServicePort,
};
use ryo_operators::direct_match::concepts::screener::interface::{
    ScreenerServicePort, ScreenerTableSessionServicePort,
};
use ryo_operators::direct_match::concepts::token_roots::interface::{
    ClauseIdList, FlatTokenInput, LineBucketQuery, LineBucketSlot, LineQueryNumber,
    RootScanHitList, TokenRootsServicePort, TokenRootsSessionServicePort,
};
use ryo_operators::direct_match::concepts::vm_ir::schema::{
    KIND_FLAG_EMPTY, LexicalNoNode, SourceBytes,
};
use ryo_operators::direct_match::concepts::{
    compiler, decision_dag, evaluator, flow_reachability, matcher, screener, token_roots,
};
use ryo_operators::direct_match::interface::DirectMatchServicePort;
use ryo_operators::direct_match::schema::{
    DirectHit, DirectHitList, DirectProgram, FileContext, WalkObserver,
};
use ryo_operators::walk_runner;
use ryo_operators::walk_runner::concepts::walk_pass::interface::{
    WalkPassServicePort, WalkPassSessionServicePort,
};
use ryo_operators::walk_runner::concepts::walk_pass::types::{
    LexicalWalkBind, PassInput, PassScratch, PassSessionBind,
};
use ryo_operators::walk_runner::interface::WalkRunnerServicePort;
use ryo_operators::walk_runner::types::{
    ActiveDispatch, ExtractTarget, RunnerScratch, WalkMatchTarget, WalkPhase, WalkRunInput,
};
use ryo_replay::{
    Capture, OperationId, OracleChecks, Preparation, RecordingKit, ReplayCase, ReplayError,
};

/// Tree consumer probing `walk_pass`, `decision_dag`, `matcher`, `screener`, `token_roots`, and `evaluator` surfaces.
struct PassProbe<
    'a,
    P: WalkPassServicePort,
    M: MatcherServicePort,
    Td: DecisionDagServicePort,
    E: EvaluatorServicePort,
    Sc: ScreenerServicePort,
    Tr: TokenRootsServicePort,
> {
    /// Walk pass service under test.
    pass: &'a P,
    /// Walk pass scratch paired with `pass`.
    pass_scratch: &'a mut PassScratch,
    /// Matcher service paired with `pass`.
    matcher: &'a M,
    /// Trie dispatch service paired with `pass`.
    decision_dag: &'a Td,
    /// Evaluator service paired with `pass`.
    evaluator: &'a E,
    /// Screener service paired with `pass`.
    screener: &'a Sc,
    /// Token-roots service paired with `pass`.
    token_roots: &'a Tr,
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
    Td: DecisionDagServicePort,
    E: EvaluatorServicePort,
    Sc: ScreenerServicePort,
    Tr: TokenRootsServicePort,
    T,
> {
    /// Outer probe state.
    probe: &'a mut PassProbe<'p, P, M, Td, E, Sc, Tr>,
    /// Borrowed live syntax tree.
    tree: &'a T,
}

impl<
    'a,
    'p,
    P: WalkPassServicePort,
    M: MatcherServicePort,
    Td: DecisionDagServicePort,
    E: EvaluatorServicePort,
    Sc: ScreenerServicePort,
    Tr: TokenRootsServicePort,
    T,
> From<(&'a mut PassProbe<'p, P, M, Td, E, Sc, Tr>, &'a T)>
    for PassProbeWalk<'a, 'p, P, M, Td, E, Sc, Tr, T>
{
    fn from((probe, tree): (&'a mut PassProbe<'p, P, M, Td, E, Sc, Tr>, &'a T)) -> Self {
        Self { probe, tree }
    }
}

/// Bound lexical walk for `PassProbe` exercising `MatcherLexicalSessionServicePort`.
struct PassProbeLexicalWalk<
    'a,
    'p,
    P: WalkPassServicePort,
    M: MatcherServicePort,
    Td: DecisionDagServicePort,
    E: EvaluatorServicePort,
    Sc: ScreenerServicePort,
    Tr: TokenRootsServicePort,
    L,
> {
    /// Outer probe state.
    probe: &'a mut PassProbe<'p, P, M, Td, E, Sc, Tr>,
    /// Borrowed lexical file view.
    lexical: &'a L,
}

impl<
    'a,
    'p,
    P: WalkPassServicePort,
    M: MatcherServicePort,
    Td: DecisionDagServicePort,
    E: EvaluatorServicePort,
    Sc: ScreenerServicePort,
    Tr: TokenRootsServicePort,
    L,
> From<(&'a mut PassProbe<'p, P, M, Td, E, Sc, Tr>, &'a L)>
    for PassProbeLexicalWalk<'a, 'p, P, M, Td, E, Sc, Tr, L>
{
    fn from((probe, lexical): (&'a mut PassProbe<'p, P, M, Td, E, Sc, Tr>, &'a L)) -> Self {
        Self { probe, lexical }
    }
}

impl<P, M, Td, E, Sc, Tr, L> TreeWalkServicePort
    for PassProbeLexicalWalk<'_, '_, P, M, Td, E, Sc, Tr, L>
where
    P: WalkPassServicePort,
    M: MatcherServicePort,
    Td: DecisionDagServicePort,
    E: EvaluatorServicePort,
    Sc: ScreenerServicePort,
    Tr: TokenRootsServicePort,
    L: LexicalFileServicePort,
{
    fn run(&mut self) -> Result<(), WalkError> {
        let mut m_scratch = self.probe.matcher.new_scratch();
        let mut m_lex = M::LexicalSession::from((self.probe.matcher, &mut m_scratch, self.lexical));
        MatcherLexicalSessionServicePort::reset_lexical_program(&mut m_lex);
        let mut observer = WalkObserver::Quiet;
        let mut lex_walk = P::LexicalWalk::from(LexicalWalkBind {
            owner: self.probe.pass,
            scratch: self.probe.pass_scratch,
            lexical: self.lexical,
            matcher: &mut m_lex,
            input: PassInput {
                program: self.probe.program,
                source: self.probe.source,
                observer: &mut observer,
            },
            on_chunk: |_: &mut MatchedHits<LexicalNoNode>| Ok(()),
        });
        lex_walk.run()
    }
}

impl<
    'p,
    P: WalkPassServicePort,
    M: MatcherServicePort,
    Td: DecisionDagServicePort,
    E: EvaluatorServicePort,
    Sc: ScreenerServicePort,
    Tr: TokenRootsServicePort,
> TreeConsumerServicePort for PassProbe<'p, P, M, Td, E, Sc, Tr>
{
    fn finish_unreported(&mut self) {}
    fn syntax_diagnostic(&mut self, span: ByteSpan) {
        let ByteSpan { .. } = span;
    }
    type Walk<'a, T: SyntaxTreeServicePort + 'a>
        = PassProbeWalk<'a, 'p, P, M, Td, E, Sc, Tr, T>
    where
        Self: 'a;
    type LexicalWalk<'a, L: LexicalFileServicePort + 'a>
        = PassProbeLexicalWalk<'a, 'p, P, M, Td, E, Sc, Tr, L>
    where
        Self: 'a;
}

impl<P, M, Td, E, Sc, Tr, T> TreeWalkServicePort for PassProbeWalk<'_, '_, P, M, Td, E, Sc, Tr, T>
where
    P: WalkPassServicePort,
    M: MatcherServicePort,
    Td: DecisionDagServicePort,
    E: EvaluatorServicePort,
    Sc: ScreenerServicePort,
    Tr: TokenRootsServicePort,
    T: SyntaxTreeServicePort,
{
    fn run(&mut self) -> Result<(), WalkError> {
        let mut m_scratch = self.probe.matcher.new_scratch();
        let mut m_sess = M::Session::from((self.probe.matcher, &mut m_scratch, self.tree));
        MatcherSessionServicePort::reset_for_program(&mut m_sess);
        let mut td_scratch = self.probe.decision_dag.new_scratch();
        DecisionDagServicePort::reset_file(
            self.probe.decision_dag,
            &mut td_scratch,
            Count(self.probe.program.profile.clauses.0),
        );
        let mut td_sess = Td::Session::from((self.probe.decision_dag, &mut td_scratch, self.tree));
        let mut sc_scratch = ScreenerServicePort::new_scratch(self.probe.screener);
        let _admitted = ScreenerServicePort::screen_file(
            self.probe.screener,
            &mut sc_scratch,
            self.probe.program,
            FileContext::from("sample.rs"),
            self.probe.source,
        );
        {
            let mut tbl = Sc::TableSession::from((self.probe.screener, &mut sc_scratch, self.tree));
            let _ex = ScreenerTableSessionServicePort::prepare_exclude_tables(
                &mut tbl,
                self.probe.program,
            );
        }
        let mut tr_scratch = TokenRootsServicePort::new_scratch(self.probe.token_roots);
        let mut line_cids = ClauseIdList(Vec::new());
        TokenRootsServicePort::collect_line_bucket(
            self.probe.token_roots,
            LineBucketQuery {
                program: self.probe.program,
                slot: LineBucketSlot::Current,
                live_chunks: &[],
                bytes: self.probe.source,
                line_number: LineQueryNumber::None,
            },
            &mut line_cids,
        )?;
        {
            let mut tr_sess =
                Tr::Session::from((self.probe.token_roots, &mut tr_scratch, self.tree));
            let mut line_starts = Vec::new();
            let mut tok_hits = RootScanHitList(Vec::new());
            TokenRootsSessionServicePort::eval_flat(
                &mut tr_sess,
                ScreenerServicePort::active_view(self.probe.screener, &sc_scratch),
                FlatTokenInput {
                    program: self.probe.program,
                    source: self.probe.source,
                    line_starts: &mut line_starts,
                    selection: TokenSelection::Only(KindMask::EMPTY),
                },
                &mut tok_hits,
            )?;
        }
        let mut observer = WalkObserver::Quiet;
        let mut hits = MatchedHits::from(Count(0));
        {
            let mut session = P::Session::from(PassSessionBind {
                owner: self.probe.pass,
                scratch: &mut *self.probe.pass_scratch,
                tree: self.tree,
                matcher: &mut m_sess,
                decision_dag: &mut td_sess,
                input: PassInput {
                    program: self.probe.program,
                    source: self.probe.source,
                    observer: &mut observer,
                },
                on_chunk: |_: &mut MatchedHits<T::Node>| Ok(()),
            });
            let emit_plan =
                WalkPassSessionServicePort::prepare_emit(&mut session, self.probe.program);
            let _ex_plan =
                WalkPassSessionServicePort::prepare_exclude(&mut session, self.probe.program);
            let root = self.tree.root();
            let facts = self.tree.node(root);
            self.probe.observed_interest =
                PreorderVisitorServicePort::interest(&session, facts.kind);
            let _dec = PreorderVisitorServicePort::enter_ancestor(&mut session, root, facts.kind)?;
            PreorderVisitorServicePort::leave(&mut session, root);
            PreorderVisitorServicePort::visit_leaf(&mut session, root, facts)?;
            WalkPassSessionServicePort::visit_active(
                &mut session,
                root,
                facts,
                Count(usize::from(u16::from(facts.kind))),
                KIND_FLAG_EMPTY,
                ActiveDispatch::ProfileOnly,
            )?;
            WalkPassSessionServicePort::execute_pass(
                &mut session,
                WalkPhase::Emit,
                emit_plan,
                &mut hits,
            )?;
        }
        let eval_input = EvalStreamInput {
            program: self.probe.program,
            file: FileContext::from("sample.rs"),
            source: self.probe.source,
        };
        let mut on_hits = |_: &[DirectHit]| Ok(());
        let mut eval_stream = E::Stream::from((
            self.probe.evaluator,
            self.tree,
            StreamTarget::Evaluate(eval_input),
            &mut on_hits,
        ));
        EvaluatorStreamServicePort::push_eval_chunk(&mut eval_stream, &mut hits)?;
        let _audit = EvaluatorStreamServicePort::has_audit_hits(&eval_stream, &hits);
        let _probe_rules = EvaluatorStreamServicePort::audit_probe_rules(&eval_stream);
        EvaluatorStreamServicePort::push_exclude_chunk(&mut eval_stream, &hits)?;
        let _empty = EvaluatorStreamServicePort::is_eval_empty_with(&eval_stream, &hits);
        let finished = EvaluatorStreamServicePort::finish_eval(eval_stream, &mut hits)?;
        let mut published = DirectHitList(finished.hits);
        let ex_stream = E::Stream::from((
            self.probe.evaluator,
            self.tree,
            StreamTarget::Exclude(eval_input),
            &mut on_hits,
        ));
        EvaluatorStreamServicePort::finish_exclude(ex_stream, &hits, &mut published)?;
        let mut ext_stream = E::Stream::from((
            self.probe.evaluator,
            self.tree,
            StreamTarget::Extract(ExtractStreamInput {
                program: self.probe.program,
                specs: &[],
                file: FileContext::from("sample.rs"),
                source: self.probe.source,
            }),
            &mut on_hits,
        ));
        EvaluatorStreamServicePort::push_extract_chunk(&mut ext_stream, &mut hits)?;
        let _ext_empty = EvaluatorStreamServicePort::is_extract_empty_with(&ext_stream, &hits);
        let _rows = EvaluatorStreamServicePort::finish_extract(ext_stream, &mut hits)?;
        Ok(())
    }
}

/// Exercise `TreeConsumerServicePort::{finish_unreported, syntax_diagnostic}` on `runner`.
fn verify_consumer_surface<R: WalkRunnerServicePort>(
    runner: &R,
    scratch: &mut RunnerScratch,
    source: &str,
) {
    let mut observer = WalkObserver::Quiet;
    let mut on_hits = |_: &[DirectHit]| Ok(());
    let mut diagnostics = DiagnosticSpanList(Vec::new());
    let mut ast_walk_ran = Flag::Lowered;
    let mut consumer = R::Consumer::from((
        runner,
        scratch,
        WalkRunInput {
            match_target: WalkMatchTarget::None,
            extract: ExtractTarget::None,
            file: FileContext::from("sample.rs"),
            source: ByteSlice::from(source.as_bytes()),
            observer: &mut observer,
            on_hits: &mut on_hits,
            diagnostics: &mut diagnostics,
            ast_walk_ran: &mut ast_walk_ran,
        },
    ));
    TreeConsumerServicePort::syntax_diagnostic(
        &mut consumer,
        ByteSpan {
            start: Offset(0),
            end: Offset(1),
        },
    );
    TreeConsumerServicePort::finish_unreported(&mut consumer);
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
    if !std::ptr::eq(
        WalkPassServicePort::screener(&pass),
        WalkPassServicePort::screener(&pass),
    ) || !std::ptr::eq(
        WalkPassServicePort::token_roots(&pass),
        WalkPassServicePort::token_roots(&pass),
    ) || !std::ptr::eq(
        WalkPassServicePort::pass_kit(&pass),
        WalkPassServicePort::pass_kit(&pass),
    ) {
        return Err(ReplayError::new("expected stable walk_pass accessors"));
    }
    if WalkPassServicePort::screen_file(
        &pass,
        &mut pass_scratch,
        &program,
        FileContext::from("sample.rs"),
        SourceBytes::from(source.as_bytes()),
    ) != Flag::Raised
    {
        return Err(ReplayError::new("expected walk_pass admission"));
    }
    if WalkPassServicePort::file_flags(&pass, &pass_scratch).has_token_roots != Flag::Raised {
        return Err(ReplayError::new("expected walk_pass token-root flag"));
    }
    if WalkPassServicePort::mark_hit_rules(&pass, &mut pass_scratch, &program, &[]) != Flag::Lowered
        || WalkPassServicePort::mark_hit_rules_with_spans(&pass, &mut pass_scratch, &program, &[])
            != Flag::Lowered
    {
        return Err(ReplayError::new("expected no exclude rules on walk_pass"));
    }

    let probe_provider = FixtureProvider::for_source(source.as_bytes());
    let probe_matcher = matcher::factory::new(Off);
    let probe_td = decision_dag::factory::new(Off);
    let probe_eval = evaluator::factory::new(flow_reachability::factory::new(Off), Off);
    if !std::ptr::eq(
        EvaluatorServicePort::kit(&probe_eval),
        EvaluatorServicePort::kit(&probe_eval),
    ) || !std::ptr::eq(
        EvaluatorServicePort::reachability(&probe_eval),
        EvaluatorServicePort::reachability(&probe_eval),
    ) {
        return Err(ReplayError::new(
            "expected stable evaluator kit and reachability",
        ));
    }
    let probe_sc_eval = evaluator::factory::new(flow_reachability::factory::new(Off), Off);
    let probe_sc = screener::factory::new(probe_sc_eval, Off);
    let probe_tr = token_roots::factory::new(Off);
    let mut probe = PassProbe {
        pass: &pass,
        pass_scratch: &mut pass_scratch,
        matcher: &probe_matcher,
        decision_dag: &probe_td,
        evaluator: &probe_eval,
        screener: &probe_sc,
        token_roots: &probe_tr,
        program: &program,
        source: SourceBytes::from(source.as_bytes()),
        observed_interest: NodeInterest::SkipSubtree,
    };
    let mut probe_storage = probe_provider.storage();
    let mut probe_session = <FixtureProvider as SyntaxTreeProviderServicePort>::Session::from((
        &probe_provider,
        TreeSessionContext {
            consumer: &mut probe,
            storage: &mut probe_storage,
        },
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
        decision_dag::factory::new(Off),
        eval,
        Off,
    );
    let mut runner_scratch = WalkRunnerServicePort::new_scratch(&runner);
    verify_consumer_surface(&runner, &mut runner_scratch, source);
    if WalkRunnerServicePort::screen_file(
        &runner,
        &mut runner_scratch,
        &program,
        FileContext::from("sample.rs"),
        ByteSlice::from(source.as_bytes()),
    ) != Flag::Raised
    {
        return Err(ReplayError::new("expected walk_runner admission"));
    }
    if WalkRunnerServicePort::file_flags(&runner, &runner_scratch).has_token_roots != Flag::Raised {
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
        decision_dag::factory::new(Off),
        eval,
        runner_kit,
    );
    let mut exec = ryo_operators::factory::new(&provider, runner, Off);
    let outcome = DirectMatchServicePort::execute(
        &mut exec,
        program,
        FileContext::from("sample.rs"),
        ByteSlice::from(source.as_bytes()),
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
