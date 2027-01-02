//! Stateless `WalkRunnerServicePort` orchestrating AST, binding-root, lexical, and evaluation passes.

use super::concepts::walk_pass::interface::{WalkPassServicePort, WalkPassSessionServicePort as _};
use super::concepts::walk_pass::types::{PassInput, PassSessionBind};
use super::constants::{
    HIT_ANC_RETAIN_CAP, HIT_BINDINGS_RETAIN_CAP, HIT_HEADERS_RETAIN_CAP, POINT_LEXICAL_READER,
    POINT_SCREEN_FILE, POINT_SYNTAX_DIAGNOSTIC, POINT_TREE_READER, POINT_WALK_READER,
};
use super::interface::WalkRunnerServicePort;
use super::types::{ExtractTarget, RunnerScratch, WalkMatchTarget, WalkPhase, WalkRunInput};
use crate::direct_match::concepts::decision_dag::interface::DecisionDagServicePort;
use crate::direct_match::concepts::evaluator::interface::{
    EvalStreamInput, EvaluatorServicePort, EvaluatorStreamServicePort as _, ExtractStreamInput,
    LexicalEvalStreamServicePort as _, StreamTarget,
};
use crate::direct_match::concepts::matched_hits::schema::MatchedHits;
use crate::direct_match::concepts::matcher::interface::{
    MatcherServicePort, MatcherSessionServicePort as _,
};
use crate::direct_match::concepts::screener::types::ExcludePlan;
use crate::direct_match::concepts::vm_ir::schema::{LexicalNoNode, SourceBytes};
use crate::direct_match::schema::{
    DirectHit, DirectHitList, DirectProgram, FileContext, FileScreenFlags, WalkObserver,
};
use instrumentation::{Instruments, PointName};
use ryo_language::author::types::ByteSlice;
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::lexical_file::interface::LexicalFileServicePort;
use ryo_language::walk::concepts::lexical_scope::interface::LexicalScopeServicePort;
use ryo_language::walk::concepts::syntax_tree::interface::SyntaxTreeServicePort;
use ryo_language::walk::concepts::tree_consumer::interface::{
    TreeConsumerServicePort, TreeWalkServicePort,
};
use ryo_language::{ByteSpan, Count, Flag};
use ryo_parser::flat_tree_validator::interface::FlatTreeValidatorServicePort;
use std::mem;

/// Closed instrumentation point vocabulary for `walk_runner`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum WalkRunnerPoint {
    /// File admission screening phase.
    ScreenFile,
    /// Syntax diagnostic recording leaf.
    SyntaxDiagnostic,
    /// Preorder AST walk reader execution through `WalkRunnerWalkReader`.
    WalkReader,
    /// Direct preorder AST tree reader execution through `WalkRunnerTreeReader`.
    TreeReader,
    /// Rejected-file lexical-only reader walk.
    LexicalReader,
}

impl From<WalkRunnerPoint> for PointName {
    #[inline]
    fn from(point: WalkRunnerPoint) -> Self {
        match point {
            WalkRunnerPoint::ScreenFile => instrumentation::point_literal(POINT_SCREEN_FILE),
            WalkRunnerPoint::SyntaxDiagnostic => {
                instrumentation::point_literal(POINT_SYNTAX_DIAGNOSTIC)
            }
            WalkRunnerPoint::WalkReader => instrumentation::point_literal(POINT_WALK_READER),
            WalkRunnerPoint::TreeReader => instrumentation::point_literal(POINT_TREE_READER),
            WalkRunnerPoint::LexicalReader => instrumentation::point_literal(POINT_LEXICAL_READER),
        }
    }
}

/// Clear a local `MatchedHits` buffer while bounding retained vector capacities.
macro_rules! clear_hits_bounded {
    ($hits:expr) => {{
        let hits = &mut $hits;
        hits.headers.clear();
        if hits.headers.capacity() > HIT_HEADERS_RETAIN_CAP {
            hits.headers.shrink_to(HIT_HEADERS_RETAIN_CAP);
        }
        hits.bindings.clear();
        if hits.bindings.capacity() > HIT_BINDINGS_RETAIN_CAP {
            hits.bindings.shrink_to(HIT_BINDINGS_RETAIN_CAP);
        }
        hits.anc_counts.clear();
        if hits.anc_counts.capacity() > HIT_ANC_RETAIN_CAP {
            hits.anc_counts.shrink_to(HIT_ANC_RETAIN_CAP);
        }
    }};
}

/// Reset trie scratch and execute one emit or exclude walk pass with a reborrowed observer.
macro_rules! run_walk_pass {
    ($phase:ident, $self:expr, $prog:expr, $source:expr, $matcher:expr, $hit_slab:expr, |$c:ident| $body:expr) => {{
        DecisionDagServicePort::reset_file(
            &$self.owner.decision_dag,
            &mut $self.scratch.trie,
            Count($prog.body.clauses.len()),
        );
        let mut obs = match &mut *$self.input.observer {
            WalkObserver::Quiet => WalkObserver::Quiet,
            WalkObserver::Profiled(profile) => WalkObserver::Profiled(&mut **profile),
        };
        let mut dag = Td::Session::from((
            &$self.owner.decision_dag,
            &mut $self.scratch.trie,
            $self.tree,
        ));
        let mut pass = P::Session::from(PassSessionBind {
            owner: &$self.owner.pass,
            scratch: &mut $self.scratch.pass,
            tree: $self.tree,
            matcher: &mut $matcher,
            decision_dag: &mut dag,
            input: PassInput { program: $prog, source: $source, observer: &mut obs },
            on_chunk: |$c: &mut MatchedHits<T::Node>| $body,
        });
        run_walk_pass!(@exec $phase, pass, $prog, $hit_slab);
    }};
    (@exec emit, $pass:ident, $prog:expr, $hit_slab:expr) => {{
        let token_plan = $pass.prepare_emit($prog);
        $pass.execute_pass(WalkPhase::Emit, token_plan, &mut $hit_slab)?;
    }};
    (@exec exclude, $pass:ident, $prog:expr, $hit_slab:expr) => {{
        if let ExcludePlan::Active(ex_plan) = $pass.prepare_exclude($prog) {
            $pass.execute_pass(WalkPhase::Exclude, *ex_plan, &mut $hit_slab)?;
        }
    }};
}

/// Forward per-rule streamed hit counts to `observer` when profiling is active.
macro_rules! record_streamed_counts {
    ($observer:expr, $counts:expr) => {{
        if let WalkObserver::Profiled(profile) = $observer {
            for (rule_idx, &count) in $counts.iter().enumerate() {
                if count.0 > 0 {
                    profile.emitted_hits.0 += count.0;
                    if profile.per_rule_emitted.len() <= rule_idx {
                        profile.per_rule_emitted.resize(rule_idx + 1, Count(0));
                    }
                    if let Some(slot) = profile.per_rule_emitted.get_mut(rule_idx) {
                        slot.0 += count.0;
                    }
                }
            }
        }
    }};
}

impl<'p, F> WalkRunInput<'_, 'p, F> {
    /// Reborrow all input slices and callbacks for forwarding into a child tree or lexical walk.
    #[inline]
    fn reborrow(&mut self) -> WalkRunInput<'_, 'p, F> {
        WalkRunInput {
            match_target: match &mut self.match_target {
                WalkMatchTarget::None => WalkMatchTarget::None,
                WalkMatchTarget::Collect { program, results } => {
                    WalkMatchTarget::Collect { program, results }
                }
            },
            extract: match &mut self.extract {
                ExtractTarget::None => ExtractTarget::None,
                ExtractTarget::Collect { program, rows } => {
                    ExtractTarget::Collect { program, rows }
                }
            },
            file: self.file,
            source: self.source,
            observer: &mut *self.observer,
            on_hits: &mut *self.on_hits,
            diagnostics: self.diagnostics,
            ast_walk_ran: &mut *self.ast_walk_ran,
        }
    }
}

/// Stateless walk runner composing pass execution, matcher, trie dispatch, evaluator, scopes, validator, and metrics.
pub(super) struct WalkRunnerService<P, M, Td, E, Sc, V, I> {
    /// Stateless preorder/lexical walk pass executor and screener coordinator.
    pass: P,
    /// Stateless structural VM matcher service.
    matcher: M,
    /// Stateless contiguous-arena trie dispatcher.
    decision_dag: Td,
    /// Stateless post-structural condition and policy evaluator.
    evaluator: E,
    /// Shared lexical scope resolver handed to providers via `TreeConsumerServicePort`.
    scopes: Sc,
    /// Shared flat-tree invariant validator handed to providers via `TreeConsumerServicePort`.
    validator: V,
    /// Performance instrumentation recorder.
    instruments: I,
}

impl<P, M, Td, E, Sc, V, I> WalkRunnerService<P, M, Td, E, Sc, V, I>
where
    P: WalkPassServicePort,
    M: MatcherServicePort,
    Td: DecisionDagServicePort,
    E: EvaluatorServicePort,
    Sc: LexicalScopeServicePort,
    V: FlatTreeValidatorServicePort,
    I: Instruments,
{
    /// Construct a new stateless walk runner from its statically composed concept ports.
    pub(super) const fn new(
        pass: P,
        matcher: M,
        decision_dag: Td,
        evaluator: E,
        scopes: Sc,
        validator: V,
        instruments: I,
    ) -> Self {
        Self {
            pass,
            matcher,
            decision_dag,
            evaluator,
            scopes,
            validator,
            instruments,
        }
    }
}

impl<P, M, Td, E, Sc, V, I> WalkRunnerServicePort for WalkRunnerService<P, M, Td, E, Sc, V, I>
where
    P: WalkPassServicePort,
    M: MatcherServicePort,
    Td: DecisionDagServicePort,
    E: EvaluatorServicePort,
    Sc: LexicalScopeServicePort,
    V: FlatTreeValidatorServicePort,
    I: Instruments,
{
    type Kit = I;
    type Scopes = Sc;
    type FlatTreeValidator = V;

    type Consumer<'a, 'p: 'a, F: FnMut(&[DirectHit]) -> Result<(), WalkError> + 'a>
        = WalkRunnerReader<'a, 'p, Self, F>
    where
        Self: 'a;

    type Walk<
        'a,
        'p: 'a,
        T: SyntaxTreeServicePort + 'a,
        F: FnMut(&[DirectHit]) -> Result<(), WalkError> + 'a,
    >
        = WalkRunnerTreeReader<'a, 'p, Self, T, F>
    where
        Self: 'a;

    type LexicalWalk<
        'a,
        'p: 'a,
        L: LexicalFileServicePort + 'a,
        F: FnMut(&[DirectHit]) -> Result<(), WalkError> + 'a,
    >
        = WalkRunnerLexicalTreeReader<'a, 'p, Self, L, F>
    where
        Self: 'a;

    #[inline]
    fn runner_kit(&self) -> &I {
        &self.instruments
    }

    #[inline]
    fn runner_scopes(&self) -> Sc {
        self.scopes.clone()
    }

    #[inline]
    fn runner_flat_tree_validator(&self) -> V {
        self.validator.clone()
    }

    fn new_scratch(&self) -> RunnerScratch {
        RunnerScratch {
            pass: self.pass.new_scratch(),
            matcher: self.matcher.new_scratch(),
            trie: self.decision_dag.new_scratch(),
            hit_headers: Vec::new(),
            hit_anc_counts: Vec::new(),
        }
    }

    fn screen_file(
        &self,
        scratch: &mut RunnerScratch,
        program: &DirectProgram,
        file: FileContext<'_>,
        src: ByteSlice<'_>,
    ) -> Flag {
        self.instruments
            .measure(WalkRunnerPoint::ScreenFile.into(), || {
                self.pass
                    .screen_file(&mut scratch.pass, program, file, SourceBytes(src.into()))
            })
    }

    fn file_flags(&self, scratch: &RunnerScratch) -> FileScreenFlags {
        self.pass.file_flags(&scratch.pass)
    }
}

/// Per-file `TreeConsumerServicePort` reader borrowing stateless `Owner`, worker `scratch`, and `WalkRunInput`.
pub(super) struct WalkRunnerReader<'a, 'p, Owner: WalkRunnerServicePort, F> {
    /// Projected instrumentation kit borrowed from `owner`.
    instruments: &'a Owner::Kit,
    /// Immutable borrow of the stateless walk runner.
    owner: &'a Owner,
    /// Mutable borrow of per-worker reusable scratch.
    scratch: &'a mut RunnerScratch,
    /// Borrowed per-file execution inputs and output sinks.
    input: WalkRunInput<'a, 'p, F>,
}

impl<'a, 'p, Owner: WalkRunnerServicePort, F> WalkRunnerReader<'a, 'p, Owner, F> {
    /// Bind an instrumentation kit, owner, worker scratch, and run input for one provider session.
    pub(super) fn new<Kit: Instruments>(
        instruments: &'a Kit,
        owner: &'a Owner,
        scratch: &'a mut RunnerScratch,
        input: WalkRunInput<'a, 'p, F>,
    ) -> Self
    where
        Owner: WalkRunnerServicePort<Kit = Kit>,
    {
        Self {
            instruments,
            owner,
            scratch,
            input,
        }
    }
}

impl<'a, 'p, Owner: WalkRunnerServicePort, F>
    From<(&'a Owner, &'a mut RunnerScratch, WalkRunInput<'a, 'p, F>)>
    for WalkRunnerReader<'a, 'p, Owner, F>
{
    fn from(
        (owner, scratch, input): (&'a Owner, &'a mut RunnerScratch, WalkRunInput<'a, 'p, F>),
    ) -> Self {
        Self::new(owner.runner_kit(), owner, scratch, input)
    }
}

impl<Owner, F> TreeConsumerServicePort for WalkRunnerReader<'_, '_, Owner, F>
where
    Owner: WalkRunnerServicePort,
    F: FnMut(&[DirectHit]) -> Result<(), WalkError>,
{
    type Scopes = Owner::Scopes;

    #[inline]
    fn lexical_scopes(&self) -> Self::Scopes {
        self.owner.runner_scopes()
    }

    type FlatTreeValidator = Owner::FlatTreeValidator;

    #[inline]
    fn flat_tree_validator(&self) -> Self::FlatTreeValidator {
        self.owner.runner_flat_tree_validator()
    }

    fn finish_unreported(&mut self) {}

    fn syntax_diagnostic(&mut self, span: ByteSpan) {
        self.instruments
            .measure_leaf(WalkRunnerPoint::SyntaxDiagnostic.into(), || {
                self.input.diagnostics.0.push(span);
            });
    }

    type Walk<'s, T: SyntaxTreeServicePort + 's>
        = WalkRunnerWalkReader<'s, Self, T>
    where
        Self: 's;

    type LexicalWalk<'s, L: LexicalFileServicePort + 's>
        = WalkRunnerLexicalReader<'s, Self, L>
    where
        Self: 's;
}

/// Lightweight per-tree reader forwarding `TreeWalkServicePort::run` through `Owner::Walk`.
pub(super) struct WalkRunnerWalkReader<'s, Consumer, T> {
    /// Mutable borrow of the tree consumer holding `WalkRunInput`.
    consumer: &'s mut Consumer,
    /// Borrow of the live native syntax tree.
    tree: &'s T,
}

impl<'s, Consumer, T> WalkRunnerWalkReader<'s, Consumer, T> {
    /// Bind a tree consumer and live syntax tree for one walk.
    pub(super) fn with(consumer: &'s mut Consumer, tree: &'s T) -> Self {
        Self { consumer, tree }
    }
}

impl<'s, Consumer, T> From<(&'s mut Consumer, &'s T)> for WalkRunnerWalkReader<'s, Consumer, T> {
    fn from((consumer, tree): (&'s mut Consumer, &'s T)) -> Self {
        Self::with(consumer, tree)
    }
}

impl<Owner, F, T> TreeWalkServicePort
    for WalkRunnerWalkReader<'_, WalkRunnerReader<'_, '_, Owner, F>, T>
where
    Owner: WalkRunnerServicePort,
    F: FnMut(&[DirectHit]) -> Result<(), WalkError>,
    T: SyntaxTreeServicePort,
{
    fn run(&mut self) -> Result<(), WalkError> {
        *self.consumer.input.ast_walk_ran = Flag::Raised;
        let instruments = self.consumer.instruments;
        let start = instruments.enter(WalkRunnerPoint::WalkReader.into());
        let input = self.consumer.input.reborrow();
        let mut walk = Owner::Walk::from((
            self.consumer.owner,
            &mut *self.consumer.scratch,
            self.tree,
            input,
        ));
        let outcome = walk.run();
        instruments.leave(start, &[]);
        outcome
    }
}

/// Lightweight rejected-file lexical reader forwarding `TreeWalkServicePort::run` through `Owner::LexicalWalk`.
pub(super) struct WalkRunnerLexicalReader<'s, Consumer, L> {
    /// Mutable borrow of the tree consumer holding `WalkRunInput`.
    consumer: &'s mut Consumer,
    /// Borrow of the rejected file's `LexicalFileServicePort`.
    lexical: &'s L,
}

impl<'s, Consumer, L> WalkRunnerLexicalReader<'s, Consumer, L> {
    /// Bind a tree consumer and lexical file view for one lexical walk.
    pub(super) fn with(consumer: &'s mut Consumer, lexical: &'s L) -> Self {
        Self { consumer, lexical }
    }
}

impl<'s, Consumer, L> From<(&'s mut Consumer, &'s L)> for WalkRunnerLexicalReader<'s, Consumer, L> {
    fn from((consumer, lexical): (&'s mut Consumer, &'s L)) -> Self {
        Self::with(consumer, lexical)
    }
}

impl<Owner, F, L> TreeWalkServicePort
    for WalkRunnerLexicalReader<'_, WalkRunnerReader<'_, '_, Owner, F>, L>
where
    Owner: WalkRunnerServicePort,
    F: FnMut(&[DirectHit]) -> Result<(), WalkError>,
    L: LexicalFileServicePort,
{
    fn run(&mut self) -> Result<(), WalkError> {
        let instruments = self.consumer.instruments;
        let start = instruments.enter(WalkRunnerPoint::LexicalReader.into());
        let input = self.consumer.input.reborrow();
        let mut walk = Owner::LexicalWalk::from((
            self.consumer.owner,
            &mut *self.consumer.scratch,
            self.lexical,
            input,
        ));
        let outcome = walk.run();
        instruments.leave(start, &[]);
        outcome
    }
}

/// Rejected-file lexical-only tree reader executing syntax-independent clauses with zero AST walk.
pub(super) struct WalkRunnerLexicalTreeReader<'a, 'p, Owner, L, F> {
    /// Immutable borrow of the stateless walk runner.
    owner: &'a Owner,
    /// Mutable borrow of per-worker reusable scratch.
    scratch: &'a mut RunnerScratch,
    /// Borrow of the rejected file's `LexicalFileServicePort`.
    lexical: &'a L,
    /// Borrowed per-file execution inputs and output sinks.
    input: WalkRunInput<'a, 'p, F>,
}

impl<'a, 'p, Owner, L, F> WalkRunnerLexicalTreeReader<'a, 'p, Owner, L, F> {
    /// Bind an owner, worker scratch, lexical file view, and run input for one lexical walk.
    pub(super) fn with(
        owner: &'a Owner,
        scratch: &'a mut RunnerScratch,
        lexical: &'a L,
        input: WalkRunInput<'a, 'p, F>,
    ) -> Self {
        Self {
            owner,
            scratch,
            lexical,
            input,
        }
    }
}

impl<'a, 'p, Owner, L, F>
    From<(
        &'a Owner,
        &'a mut RunnerScratch,
        &'a L,
        WalkRunInput<'a, 'p, F>,
    )> for WalkRunnerLexicalTreeReader<'a, 'p, Owner, L, F>
{
    fn from(
        args: (
            &'a Owner,
            &'a mut RunnerScratch,
            &'a L,
            WalkRunInput<'a, 'p, F>,
        ),
    ) -> Self {
        Self::with(args.0, args.1, args.2, args.3)
    }
}

impl<P, M, Td, E, Sc, V, I, F, L> TreeWalkServicePort
    for WalkRunnerLexicalTreeReader<'_, '_, WalkRunnerService<P, M, Td, E, Sc, V, I>, L, F>
where
    P: WalkPassServicePort,
    M: MatcherServicePort,
    Td: DecisionDagServicePort,
    E: EvaluatorServicePort,
    Sc: LexicalScopeServicePort,
    V: FlatTreeValidatorServicePort,
    I: Instruments,
    F: FnMut(&[DirectHit]) -> Result<(), WalkError>,
    L: LexicalFileServicePort,
{
    fn run(&mut self) -> Result<(), WalkError> {
        let inst = &self.owner.instruments;
        let start = inst.enter(WalkRunnerPoint::LexicalReader.into());
        let outcome = (|| -> Result<(), WalkError> {
            let has_extract = matches!(self.input.extract, ExtractTarget::Collect { .. });
            let WalkMatchTarget::Collect { program, results } = &mut self.input.match_target else {
                return Ok(());
            };
            let (prog, source) = (*program, SourceBytes(self.input.source.into()));
            if has_extract
                && self.owner.pass.screen_file(
                    &mut self.scratch.pass,
                    prog,
                    self.input.file,
                    source,
                ) == Flag::Lowered
            {
                return Ok(());
            }
            let eval_input = EvalStreamInput {
                program: prog,
                file: self.input.file,
                source,
            };
            let mut eval_stream = E::LexicalStream::from((
                &self.owner.evaluator,
                self.lexical,
                eval_input,
                &mut *self.input.on_hits,
            ));
            {
                let mut obs = match &mut *self.input.observer {
                    WalkObserver::Quiet => WalkObserver::Quiet,
                    WalkObserver::Profiled(profile) => WalkObserver::Profiled(&mut **profile),
                };
                let mut lex_walk = P::LexicalWalk::from((
                    &self.owner.pass,
                    &mut self.scratch.pass,
                    self.lexical,
                    PassInput {
                        program: prog,
                        source,
                        observer: &mut obs,
                    },
                    |chunk: &mut MatchedHits<LexicalNoNode>| eval_stream.push_lexical_chunk(chunk),
                ));
                lex_walk.run()?;
            }
            let mut empty_slab = MatchedHits::<LexicalNoNode>::from(Count(0));
            if eval_stream.is_lexical_empty_with(&empty_slab) == Flag::Lowered {
                let finished = eval_stream.finish_lexical(&mut empty_slab)?;
                record_streamed_counts!(&mut *self.input.observer, &finished.streamed_counts);
                **results = finished.hits;
            }
            Ok(())
        })();
        self.owner.instruments.leave(start, &[]);
        outcome
    }
}

/// Per-file tree walk reader orchestrating emit/exclude passes and post-structural evaluation.
pub(super) struct WalkRunnerTreeReader<'a, 'p, Owner, T, F> {
    /// Immutable borrow of the stateless walk runner.
    owner: &'a Owner,
    /// Mutable borrow of per-worker reusable scratch.
    scratch: &'a mut RunnerScratch,
    /// Borrow of the live native syntax tree.
    tree: &'a T,
    /// Borrowed per-file execution inputs and output sinks.
    input: WalkRunInput<'a, 'p, F>,
}

impl<'a, 'p, Owner, T, F> WalkRunnerTreeReader<'a, 'p, Owner, T, F> {
    /// Bind an owner, worker scratch, live syntax tree, and run input for one file walk.
    pub(super) fn with(
        owner: &'a Owner,
        scratch: &'a mut RunnerScratch,
        tree: &'a T,
        input: WalkRunInput<'a, 'p, F>,
    ) -> Self {
        Self {
            owner,
            scratch,
            tree,
            input,
        }
    }
}

impl<'a, 'p, Owner, T, F>
    From<(
        &'a Owner,
        &'a mut RunnerScratch,
        &'a T,
        WalkRunInput<'a, 'p, F>,
    )> for WalkRunnerTreeReader<'a, 'p, Owner, T, F>
{
    fn from(
        args: (
            &'a Owner,
            &'a mut RunnerScratch,
            &'a T,
            WalkRunInput<'a, 'p, F>,
        ),
    ) -> Self {
        Self::with(args.0, args.1, args.2, args.3)
    }
}

impl<P, M, Td, E, Sc, V, I, F, T> TreeWalkServicePort
    for WalkRunnerTreeReader<'_, '_, WalkRunnerService<P, M, Td, E, Sc, V, I>, T, F>
where
    P: WalkPassServicePort,
    M: MatcherServicePort,
    Td: DecisionDagServicePort,
    E: EvaluatorServicePort,
    Sc: LexicalScopeServicePort,
    V: FlatTreeValidatorServicePort,
    I: Instruments,
    F: FnMut(&[DirectHit]) -> Result<(), WalkError>,
    T: SyntaxTreeServicePort,
{
    fn run(&mut self) -> Result<(), WalkError> {
        let inst = &self.owner.instruments;
        let start = inst.enter(WalkRunnerPoint::TreeReader.into());
        let mut hit_slab = MatchedHits {
            headers: mem::take(&mut self.scratch.hit_headers),
            bindings: Vec::new(),
            anc_counts: mem::take(&mut self.scratch.hit_anc_counts),
        };
        let outcome = (|| -> Result<(), WalkError> {
            let mut matcher =
                M::Session::from((&self.owner.matcher, &mut self.scratch.matcher, self.tree));
            let has_match = matches!(self.input.match_target, WalkMatchTarget::Collect { .. });
            let has_extract = matches!(self.input.extract, ExtractTarget::Collect { .. });
            let (source, mut did_match) = (SourceBytes(self.input.source.into()), Flag::Lowered);
            if let WalkMatchTarget::Collect { program, results } = &mut self.input.match_target
                && (!has_extract
                    || self.owner.pass.screen_file(
                        &mut self.scratch.pass,
                        program,
                        self.input.file,
                        source,
                    ) == Flag::Raised)
            {
                let prog = *program;
                let eval_input = EvalStreamInput {
                    program: prog,
                    file: self.input.file,
                    source,
                };
                let mut eval_stream = E::Stream::from((
                    &self.owner.evaluator,
                    self.tree,
                    StreamTarget::Evaluate(eval_input),
                    &mut *self.input.on_hits,
                ));
                run_walk_pass!(emit, self, prog, source, matcher, hit_slab, |c| {
                    eval_stream.push_eval_chunk(c)
                });
                did_match = Flag::Raised;
                if eval_stream.is_eval_empty_with(&hit_slab) == Flag::Lowered {
                    let has_audit = eval_stream.has_audit_hits(&hit_slab);
                    if has_audit == Flag::Raised {
                        eval_stream.push_eval_chunk(&mut hit_slab)?;
                        clear_hits_bounded!(hit_slab);
                        let probe = eval_stream.audit_probe_rules();
                        if self
                            .owner
                            .pass
                            .mark_hit_rules(&mut self.scratch.pass, prog, &probe.0)
                            == Flag::Raised
                        {
                            run_walk_pass!(exclude, self, prog, source, matcher, hit_slab, |c| {
                                eval_stream.push_exclude_chunk(c)
                            });
                            if !hit_slab.headers.is_empty() {
                                eval_stream.push_exclude_chunk(&hit_slab)?;
                                clear_hits_bounded!(hit_slab);
                            }
                        }
                    }
                    let finished = eval_stream.finish_eval(&mut hit_slab)?;
                    record_streamed_counts!(&mut *self.input.observer, &finished.streamed_counts);
                    let mut published = DirectHitList(finished.hits);
                    if has_audit == Flag::Lowered
                        && !published.0.is_empty()
                        && !prog.body.base_admit.exclude_deltas.is_empty()
                        && self.owner.pass.mark_hit_rules_with_spans(
                            &mut self.scratch.pass,
                            prog,
                            &published.0,
                        ) == Flag::Raised
                    {
                        clear_hits_bounded!(hit_slab);
                        let mut noop = |_: &[DirectHit]| Ok(());
                        let mut ex_stream = E::Stream::from((
                            &self.owner.evaluator,
                            self.tree,
                            StreamTarget::Exclude(eval_input),
                            &mut noop,
                        ));
                        let mut saw_exclude_chunk = Flag::Lowered;
                        run_walk_pass!(exclude, self, prog, source, matcher, hit_slab, |c| {
                            saw_exclude_chunk = Flag::Raised;
                            ex_stream.push_exclude_chunk(c)
                        });
                        if saw_exclude_chunk == Flag::Raised || !hit_slab.headers.is_empty() {
                            ex_stream.finish_exclude(&hit_slab, &mut published)?;
                        }
                    }
                    **results = published.0;
                }
            }
            self.tree.semantic_diagnostics(self.input.diagnostics);
            if let ExtractTarget::Collect { program, rows } = &mut self.input.extract
                && (!has_match
                    || self.owner.pass.screen_file(
                        &mut self.scratch.pass,
                        &program.direct,
                        self.input.file,
                        source,
                    ) == Flag::Raised)
            {
                let ext = *program;
                if did_match == Flag::Raised {
                    matcher.reset_for_program();
                }
                clear_hits_bounded!(hit_slab);
                let mut noop = |_: &[DirectHit]| Ok(());
                let mut extract_stream = E::Stream::from((
                    &self.owner.evaluator,
                    self.tree,
                    StreamTarget::Extract(ExtractStreamInput {
                        program: &ext.direct,
                        specs: &ext.specs,
                        file: self.input.file,
                        source,
                    }),
                    &mut noop,
                ));
                run_walk_pass!(emit, self, &ext.direct, source, matcher, hit_slab, |c| {
                    extract_stream.push_extract_chunk(c)
                });
                if extract_stream.is_extract_empty_with(&hit_slab) == Flag::Lowered {
                    rows.extend(extract_stream.finish_extract(&mut hit_slab)?.0);
                }
            }
            Ok(())
        })();
        clear_hits_bounded!(hit_slab);
        self.scratch.hit_headers = hit_slab.headers;
        self.scratch.hit_anc_counts = hit_slab.anc_counts;
        self.owner.instruments.leave(start, &[]);
        outcome
    }
}
