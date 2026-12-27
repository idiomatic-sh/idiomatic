//! Profiled `WalkRunnerServicePort` implementation orchestrating pass execution, matching, and evaluation.

use super::concepts::walk_pass::interface::{WalkPassServicePort, WalkPassSessionServicePort as _};
use super::concepts::walk_pass::types::WalkPassInput;
use super::interface::WalkRunnerServicePort;
use super::types::{ExtractTarget, MatchTarget, WalkPhase, WalkProfile, WalkRunInput};
use crate::direct_match::concepts::evaluator::interface::{
    EvalStreamServicePort as _, EvaluatorServicePort, EvaluatorSessionServicePort as _,
    ExcludeStreamServicePort as _, ExtractStreamServicePort as _,
};
use crate::direct_match::concepts::matcher::interface::{
    MatcherServicePort, MatcherSessionServicePort,
};
use crate::direct_match::concepts::screener::types::ExcludePlan;
use crate::direct_match::concepts::trie_dispatch::interface::TrieDispatchServicePort;
use crate::direct_match::schema::hit_slab::{HitHeader, HitSlab};
use crate::direct_match::schema::internal::SlotAncCount;
use crate::direct_match::schema::{DirectProgram, FileContext, FileScreenFlags, SourceBytes};
use instrumentation::{Instruments, PointName};
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::syntax_tree::interface::SyntaxTreeServicePort;
use ryo_language::walk::concepts::tree_consumer::interface::{
    TreeConsumerServicePort, TreeWalkServicePort,
};
use ryo_language::{ByteSpan, Count, Flag};
use std::mem;

/// Maximum retained capacity for recycled `HitSlab::headers` across files on a worker.
const HIT_HEADERS_RETAIN_CAP: usize = 2_048;
/// Maximum retained capacity for recycled `HitSlab::bindings` across passes in one file.
const HIT_BINDINGS_RETAIN_CAP: usize = 4_096;
/// Maximum retained capacity for recycled `HitSlab::anc_counts` across files on a worker.
const HIT_ANC_RETAIN_CAP: usize = 2_048;

/// Distinct non-nested profiling points owned by `walk_runner`.
#[derive(Clone, Copy)]
enum WalkRunnerPoint {
    /// Whole-file pre-screening before syntax tree opening.
    ScreenFile,
    /// Recording a parser syntax diagnostic span.
    SyntaxDiagnostic,
    /// Running a live tree walk via `WalkRunnerWalkReader`.
    WalkReader,
    /// Running a live tree walk directly via `WalkRunnerTreeReader`.
    TreeReader,
}

impl WalkRunnerPoint {
    /// Stable static point label for this walk runner profiling point.
    const fn label(self) -> &'static str {
        match self {
            Self::ScreenFile => "walk_runner.screen_file",
            Self::SyntaxDiagnostic => "walk_runner.syntax_diagnostic",
            Self::WalkReader => "walk_runner.walk_reader",
            Self::TreeReader => "walk_runner.tree_reader",
        }
    }
}

impl From<WalkRunnerPoint> for PointName {
    fn from(point: WalkRunnerPoint) -> Self {
        PointName::from(point.label())
    }
}

/// Per-worker walk runner composing pass execution, matcher, trie dispatch, evaluator, and metrics.
pub(super) struct WalkRunnerService<P, M, Td, E, I> {
    /// Preorder walk pass executor and screener coordinator.
    pass: P,
    /// Structural VM matcher service.
    matcher: M,
    /// Contiguous-arena trie dispatcher.
    trie_dispatch: Td,
    /// Post-structural condition and policy evaluator.
    evaluator: E,
    /// Performance instrumentation recorder.
    instruments: I,
    /// Recycled `HitSlab::headers` buffer persisted across files on this worker.
    hit_headers: Vec<HitHeader>,
    /// Recycled `HitSlab::anc_counts` buffer persisted across files on this worker.
    hit_anc_counts: Vec<SlotAncCount>,
}

impl<P, M, Td, E, I> WalkRunnerService<P, M, Td, E, I>
where
    P: WalkPassServicePort,
    M: MatcherServicePort,
    Td: TrieDispatchServicePort,
    E: EvaluatorServicePort,
    I: Instruments,
{
    /// Construct a new walk runner from its statically composed concept ports.
    pub(super) const fn new(
        pass: P,
        matcher: M,
        trie_dispatch: Td,
        evaluator: E,
        instruments: I,
    ) -> Self {
        Self {
            pass,
            matcher,
            trie_dispatch,
            evaluator,
            instruments,
            hit_headers: Vec::new(),
            hit_anc_counts: Vec::new(),
        }
    }
}

impl<P, M, Td, E, I> WalkRunnerServicePort for WalkRunnerService<P, M, Td, E, I>
where
    P: WalkPassServicePort,
    M: MatcherServicePort,
    Td: TrieDispatchServicePort,
    E: EvaluatorServicePort,
    I: Instruments,
{
    type Consumer<'a>
        = WalkRunnerReader<'a, Self>
    where
        Self: 'a;

    type Walk<'a, T: SyntaxTreeServicePort + 'a>
        = WalkRunnerTreeReader<'a, Self, T>
    where
        Self: 'a;

    fn screen_file(
        &mut self,
        program: &DirectProgram,
        file: FileContext<'_>,
        src: SourceBytes<'_>,
    ) -> Flag {
        self.instruments
            .measure(PointName::from(WalkRunnerPoint::ScreenFile), || {
                self.pass.screen_file(program, file, src)
            })
    }

    fn file_flags(&self) -> FileScreenFlags {
        self.pass.file_flags()
    }
}

/// Per-file `TreeConsumerServicePort` reader borrowing a generic `WalkRunnerServicePort` and `WalkRunInput`.
pub(super) struct WalkRunnerReader<'a, Owner> {
    /// Mutable borrow of the owning walk runner.
    owner: &'a mut Owner,
    /// Borrowed per-file execution inputs and output sinks.
    input: WalkRunInput<'a>,
}

impl<'a, Owner> WalkRunnerReader<'a, Owner> {
    /// Bind a walk runner and per-file input for tree consumption.
    pub(super) fn with(owner: &'a mut Owner, input: WalkRunInput<'a>) -> Self {
        Self { owner, input }
    }
}

impl<'a, Owner> From<(&'a mut Owner, WalkRunInput<'a>)> for WalkRunnerReader<'a, Owner> {
    fn from((owner, input): (&'a mut Owner, WalkRunInput<'a>)) -> Self {
        Self::with(owner, input)
    }
}

impl<
    P: WalkPassServicePort,
    M: MatcherServicePort,
    Td: TrieDispatchServicePort,
    E: EvaluatorServicePort,
    I: Instruments,
> TreeConsumerServicePort for WalkRunnerReader<'_, WalkRunnerService<P, M, Td, E, I>>
{
    fn finish_unreported(&mut self) {}

    fn syntax_diagnostic(&mut self, span: ByteSpan) {
        self.owner.instruments.measure_leaf(
            PointName::from(WalkRunnerPoint::SyntaxDiagnostic),
            || {
                self.input.diagnostics.push(span);
            },
        );
    }

    type Walk<'s, T: SyntaxTreeServicePort + 's>
        = WalkRunnerWalkReader<'s, Self, T>
    where
        Self: 's;
}

/// Lightweight per-tree reader forwarding `TreeWalkServicePort::run` to `Owner::Walk`.
pub(super) struct WalkRunnerWalkReader<'s, Consumer, T> {
    /// Mutable borrow of the tree consumer holding `WalkRunInput`.
    consumer: &'s mut Consumer,
    /// Borrow of the live native syntax tree.
    tree: &'s T,
}

impl<'s, Consumer, T> WalkRunnerWalkReader<'s, Consumer, T> {
    /// Bind a tree consumer and syntax tree for one walk invocation.
    pub(super) fn with(consumer: &'s mut Consumer, tree: &'s T) -> Self {
        Self { consumer, tree }
    }
}

impl<'s, Consumer, T> From<(&'s mut Consumer, &'s T)> for WalkRunnerWalkReader<'s, Consumer, T> {
    fn from((consumer, tree): (&'s mut Consumer, &'s T)) -> Self {
        Self::with(consumer, tree)
    }
}

impl<
    P: WalkPassServicePort,
    M: MatcherServicePort,
    Td: TrieDispatchServicePort,
    E: EvaluatorServicePort,
    I: Instruments,
    T: SyntaxTreeServicePort,
> TreeWalkServicePort
    for WalkRunnerWalkReader<'_, WalkRunnerReader<'_, WalkRunnerService<P, M, Td, E, I>>, T>
{
    fn run(&mut self) -> Result<(), WalkError> {
        let start = self
            .consumer
            .owner
            .instruments
            .enter(PointName::from(WalkRunnerPoint::WalkReader));
        let input = WalkRunInput {
            match_target: match &mut self.consumer.input.match_target {
                MatchTarget::None => MatchTarget::None,
                MatchTarget::Collect { program, results } => {
                    MatchTarget::Collect { program, results }
                }
            },
            extract: match &mut self.consumer.input.extract {
                ExtractTarget::None => ExtractTarget::None,
                ExtractTarget::Collect { program, rows } => {
                    ExtractTarget::Collect { program, rows }
                }
            },
            file: self.consumer.input.file,
            source: self.consumer.input.source,
            profile: match &mut self.consumer.input.profile {
                WalkProfile::Quiet => WalkProfile::Quiet,
                WalkProfile::Profiled(prof) => WalkProfile::Profiled(prof),
            },
            diagnostics: self.consumer.input.diagnostics,
        };
        let mut walk = WalkRunnerTreeReader::from((&mut *self.consumer.owner, self.tree, input));
        let outcome = walk.run_all_targets();
        self.consumer.owner.instruments.leave(start, &[]);
        outcome
    }
}

/// Per-file tree walk reader orchestrating emit/exclude passes and post-structural evaluation.
pub(super) struct WalkRunnerTreeReader<'a, Owner, T> {
    /// Mutable borrow of the owning walk runner.
    owner: &'a mut Owner,
    /// Borrow of the live native syntax tree.
    tree: &'a T,
    /// Borrowed per-file execution inputs and output sinks.
    input: WalkRunInput<'a>,
}

impl<'a, Owner, T> WalkRunnerTreeReader<'a, Owner, T> {
    /// Bind a walk runner, syntax tree, and per-file input for pass execution.
    pub(super) fn with(owner: &'a mut Owner, tree: &'a T, input: WalkRunInput<'a>) -> Self {
        Self { owner, tree, input }
    }
}

impl<'a, Owner, T> From<(&'a mut Owner, &'a T, WalkRunInput<'a>)>
    for WalkRunnerTreeReader<'a, Owner, T>
{
    fn from((owner, tree, input): (&'a mut Owner, &'a T, WalkRunInput<'a>)) -> Self {
        Self::with(owner, tree, input)
    }
}

/// Borrowed per-file walk pass dependencies reusing one live `MatcherSessionServicePort` across passes.
struct PassDeps<'a, P, Td, MS, T> {
    /// Borrowed syntax tree for the current file.
    tree: &'a T,
    /// Preorder walk pass executor and screener coordinator.
    pass: &'a mut P,
    /// Contiguous-arena trie dispatcher.
    trie_dispatch: &'a mut Td,
    /// Live per-tree structural matcher session reused across emit, exclude, and extract passes.
    matcher: &'a mut MS,
}

impl<P, Td, MS, T> PassDeps<'_, P, Td, MS, T>
where
    P: WalkPassServicePort,
    Td: TrieDispatchServicePort,
    MS: MatcherSessionServicePort<T::Node>,
    T: SyntaxTreeServicePort,
{
    /// Execute a targeted Phase-2 exclude walk for `input.program`, streaming bounded chunks into `on_chunk`.
    fn run_exclude_pass<F>(
        &mut self,
        input: WalkPassInput<'_, '_>,
        hits: &mut HitSlab<T::Node>,
        on_chunk: F,
    ) -> Result<(), WalkError>
    where
        F: FnMut(&mut HitSlab<T::Node>) -> Result<(), WalkError>,
    {
        let program = input.program;
        self.trie_dispatch
            .reset_file(Count(program.body.clauses.len()));
        let mut ex_trie = Td::Session::from((&mut *self.trie_dispatch, self.tree));
        let mut ex_pass = P::Session::from((
            &mut *self.pass,
            self.tree,
            &mut *self.matcher,
            &mut ex_trie,
            input,
        ));
        match ex_pass.prepare_exclude(program) {
            ExcludePlan::Inactive => Ok(()),
            ExcludePlan::Active(ex_plan) => {
                ex_pass.execute_pass(WalkPhase::Exclude, *ex_plan, hits, on_chunk)
            }
        }
    }

    /// Execute one Phase-1 walk pass for `input.program` under `phase`, streaming bounded chunks into `on_chunk`.
    fn run_emit_pass<F>(
        &mut self,
        input: WalkPassInput<'_, '_>,
        phase: WalkPhase,
        hits: &mut HitSlab<T::Node>,
        on_chunk: F,
    ) -> Result<(), WalkError>
    where
        F: FnMut(&mut HitSlab<T::Node>) -> Result<(), WalkError>,
    {
        let program = input.program;
        self.trie_dispatch
            .reset_file(Count(program.body.clauses.len()));
        let mut trie_dispatch = Td::Session::from((&mut *self.trie_dispatch, self.tree));
        let mut pass = P::Session::from((
            &mut *self.pass,
            self.tree,
            &mut *self.matcher,
            &mut trie_dispatch,
            input,
        ));
        let token_plan = pass.prepare_emit(program);
        pass.execute_pass(phase, token_plan, hits, on_chunk)
    }
}

impl<
    P: WalkPassServicePort,
    M: MatcherServicePort,
    Td: TrieDispatchServicePort,
    E: EvaluatorServicePort,
    I: Instruments,
    T: SyntaxTreeServicePort,
> TreeWalkServicePort for WalkRunnerTreeReader<'_, WalkRunnerService<P, M, Td, E, I>, T>
{
    fn run(&mut self) -> Result<(), WalkError> {
        let start = self
            .owner
            .instruments
            .enter(PointName::from(WalkRunnerPoint::TreeReader));
        let outcome = self.run_all_targets();
        self.owner.instruments.leave(start, &[]);
        outcome
    }
}

impl<
    P: WalkPassServicePort,
    M: MatcherServicePort,
    Td: TrieDispatchServicePort,
    E: EvaluatorServicePort,
    I: Instruments,
    T: SyntaxTreeServicePort,
> WalkRunnerTreeReader<'_, WalkRunnerService<P, M, Td, E, I>, T>
{
    /// Execute the match target (emit, optional exclude, and streaming evaluation) reusing `deps.matcher`.
    fn run_match_target(
        evaluator: &E,
        deps: &mut PassDeps<'_, P, Td, M::Session<'_, T>, T>,
        input: &mut WalkRunInput<'_>,
        both: Flag,
        hit_slab: &mut HitSlab<T::Node>,
    ) -> Result<Flag, WalkError> {
        let MatchTarget::Collect { program, results } = &mut input.match_target else {
            return Ok(Flag::Lowered);
        };
        let prog = *program;
        let should_run = both == Flag::Lowered
            || deps.pass.screen_file(prog, input.file, input.source) == Flag::Raised;
        if !should_run {
            return Ok(Flag::Lowered);
        }
        let source = input.source;
        let eval_session = E::Session::from((evaluator, deps.tree));
        let mut eval_stream = eval_session.begin_evaluate(prog, input.file, source);
        deps.run_emit_pass(
            WalkPassInput {
                program: prog,
                source,
                profile: &mut input.profile,
            },
            WalkPhase::Emit,
            hit_slab,
            |chunk| eval_stream.push_chunk(chunk),
        )?;
        if eval_stream.is_empty_with(hit_slab) == Flag::Raised {
            return Ok(Flag::Raised);
        }
        let has_audit = eval_stream.has_audit_hits(hit_slab);
        if has_audit == Flag::Raised {
            eval_stream.push_chunk(hit_slab)?;
            hit_slab.clear_bounded(
                HIT_HEADERS_RETAIN_CAP,
                HIT_BINDINGS_RETAIN_CAP,
                HIT_ANC_RETAIN_CAP,
            );
            let probe = eval_stream.audit_probe_rules();
            if deps.pass.mark_hit_rules(prog, &probe) == Flag::Raised {
                deps.run_exclude_pass(
                    WalkPassInput {
                        program: prog,
                        source,
                        profile: &mut input.profile,
                    },
                    hit_slab,
                    |chunk| eval_stream.push_exclude_chunk(chunk),
                )?;
                if hit_slab.is_empty() == Flag::Lowered {
                    eval_stream.push_exclude_chunk(hit_slab)?;
                    hit_slab.clear_bounded(
                        HIT_HEADERS_RETAIN_CAP,
                        HIT_BINDINGS_RETAIN_CAP,
                        HIT_ANC_RETAIN_CAP,
                    );
                }
            }
        }
        let mut published = eval_stream.finish(hit_slab)?;
        if has_audit == Flag::Lowered
            && !published.is_empty()
            && !prog.body.base_admit.exclude_deltas.is_empty()
            && deps.pass.mark_hit_rules_with_spans(prog, &published) == Flag::Raised
        {
            hit_slab.clear_bounded(
                HIT_HEADERS_RETAIN_CAP,
                HIT_BINDINGS_RETAIN_CAP,
                HIT_ANC_RETAIN_CAP,
            );
            let mut ex_stream = eval_session.begin_exclusions(prog, input.file, source);
            let mut saw_exclude_chunk = Flag::Lowered;
            deps.run_exclude_pass(
                WalkPassInput {
                    program: prog,
                    source,
                    profile: &mut input.profile,
                },
                hit_slab,
                |chunk| {
                    saw_exclude_chunk = Flag::Raised;
                    ex_stream.push_chunk(chunk)
                },
            )?;
            if saw_exclude_chunk == Flag::Raised || hit_slab.is_empty() == Flag::Lowered {
                ex_stream.finish(hit_slab, &mut published)?;
            }
        }
        **results = published;
        Ok(Flag::Raised)
    }

    /// Execute the optional extraction target, resetting per-program matcher caches when needed.
    fn run_extract_target(
        evaluator: &E,
        deps: &mut PassDeps<'_, P, Td, M::Session<'_, T>, T>,
        input: &mut WalkRunInput<'_>,
        both: Flag,
        did_match: Flag,
        hit_slab: &mut HitSlab<T::Node>,
    ) -> Result<(), WalkError> {
        let ExtractTarget::Collect { program, rows } = &mut input.extract else {
            return Ok(());
        };
        let ext = *program;
        let should_run = both == Flag::Lowered
            || deps.pass.screen_file(&ext.direct, input.file, input.source) == Flag::Raised;
        if !should_run {
            return Ok(());
        }
        if did_match == Flag::Raised {
            deps.matcher.reset_for_program();
        }
        hit_slab.clear_bounded(
            HIT_HEADERS_RETAIN_CAP,
            HIT_BINDINGS_RETAIN_CAP,
            HIT_ANC_RETAIN_CAP,
        );
        let eval_session = E::Session::from((evaluator, deps.tree));
        let mut extract_stream =
            eval_session.begin_extract(&ext.direct, &ext.specs, input.file, input.source);
        deps.run_emit_pass(
            WalkPassInput {
                program: &ext.direct,
                source: input.source,
                profile: &mut input.profile,
            },
            WalkPhase::Emit,
            hit_slab,
            |chunk| extract_stream.push_chunk(chunk),
        )?;
        if extract_stream.is_empty_with(hit_slab) == Flag::Lowered {
            let rows_tmp = extract_stream.finish(hit_slab)?;
            rows.extend(rows_tmp);
        }
        Ok(())
    }

    /// Execute active match and extraction passes against `self.tree`, recycling `HitSlab` and matcher state.
    fn run_all_targets(&mut self) -> Result<(), WalkError> {
        let mut hit_slab = HitSlab::from_recycled(
            mem::take(&mut self.owner.hit_headers),
            mem::take(&mut self.owner.hit_anc_counts),
        );
        let outcome = (|| -> Result<(), WalkError> {
            let mut matcher = M::Session::from((&mut self.owner.matcher, self.tree));
            let mut deps = PassDeps {
                tree: self.tree,
                pass: &mut self.owner.pass,
                trie_dispatch: &mut self.owner.trie_dispatch,
                matcher: &mut matcher,
            };
            let both = if matches!(self.input.match_target, MatchTarget::Collect { .. })
                && matches!(self.input.extract, ExtractTarget::Collect { .. })
            {
                Flag::Raised
            } else {
                Flag::Lowered
            };
            let did_match = Self::run_match_target(
                &self.owner.evaluator,
                &mut deps,
                &mut self.input,
                both,
                &mut hit_slab,
            )?;
            self.tree.semantic_diagnostics(self.input.diagnostics);
            Self::run_extract_target(
                &self.owner.evaluator,
                &mut deps,
                &mut self.input,
                both,
                did_match,
                &mut hit_slab,
            )
        })();
        let (reclaimed_headers, reclaimed_anc) =
            hit_slab.into_recycled_parts(HIT_HEADERS_RETAIN_CAP, HIT_ANC_RETAIN_CAP);
        self.owner.hit_headers = reclaimed_headers;
        self.owner.hit_anc_counts = reclaimed_anc;
        outcome
    }
}
