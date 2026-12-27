//! Profiled `WalkRunnerServicePort` implementation orchestrating pass execution, matching, and evaluation.

use super::concepts::walk_pass::interface::{WalkPassServicePort, WalkPassSessionServicePort as _};
use super::concepts::walk_pass::types::WalkPassInput;
use super::interface::WalkRunnerServicePort;
use super::types::{ExtractTarget, MatchTarget, WalkPhase, WalkProfile, WalkRunInput};
use crate::compare::schema::{ExtractProgram, ExtractedRow};
use crate::direct_match::concepts::evaluator::interface::{
    EvaluatorServicePort, EvaluatorSessionServicePort as _,
};
use crate::direct_match::concepts::matcher::interface::MatcherServicePort;
use crate::direct_match::concepts::screener::types::ExcludePlan;
use crate::direct_match::concepts::trie_dispatch::interface::TrieDispatchServicePort;
use crate::direct_match::schema::internal::CompiledPolicy;
use crate::direct_match::schema::{
    DirectHit, DirectProgram, FileContext, FileScreenFlags, NodeIdentity, SourceBytes,
    StructuralHit,
};
use instrumentation::{Instruments, PointName};
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::syntax_tree::interface::SyntaxTreeServicePort;
use ryo_language::walk::concepts::tree_consumer::interface::{
    TreeConsumerServicePort, TreeWalkServicePort,
};
use ryo_language::{ByteSpan, Count, Flag, KindBits, Offset};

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

impl<
    'a,
    P: WalkPassServicePort,
    M: MatcherServicePort,
    Td: TrieDispatchServicePort,
    E: EvaluatorServicePort,
    I: Instruments,
    T: SyntaxTreeServicePort,
> WalkRunnerTreeReader<'a, WalkRunnerService<P, M, Td, E, I>, T>
{
    /// Execute a targeted Phase-2 exclude walk for `program` and return any collected exclude hits.
    fn run_exclude_pass(
        &mut self,
        program: &'a DirectProgram,
    ) -> Result<Vec<StructuralHit<T::Node>>, WalkError> {
        let source = self.input.source;
        self.owner
            .trie_dispatch
            .reset_file(Count(program.body.clauses.len()));
        let mut ex_matcher = M::Session::from((&self.owner.matcher, self.tree));
        let mut ex_trie = Td::Session::from((&mut self.owner.trie_dispatch, self.tree));
        let mut ex_pass = P::Session::from((
            &mut self.owner.pass,
            self.tree,
            &mut ex_matcher,
            &mut ex_trie,
            WalkPassInput {
                program,
                source,
                profile: &mut self.input.profile,
            },
        ));
        match ex_pass.prepare_exclude(program) {
            ExcludePlan::Inactive => Ok(Vec::new()),
            ExcludePlan::Active(ex_plan) => ex_pass.execute_pass(WalkPhase::Exclude, *ex_plan),
        }
    }

    /// Execute one Phase-1 walk pass for `program` under `phase`.
    fn run_emit_pass(
        &mut self,
        program: &'a DirectProgram,
        phase: WalkPhase,
    ) -> Result<Vec<StructuralHit<T::Node>>, WalkError> {
        let source = self.input.source;
        self.owner
            .trie_dispatch
            .reset_file(Count(program.body.clauses.len()));
        let mut matcher = M::Session::from((&self.owner.matcher, self.tree));
        let mut trie_dispatch = Td::Session::from((&mut self.owner.trie_dispatch, self.tree));
        let mut pass = P::Session::from((
            &mut self.owner.pass,
            self.tree,
            &mut matcher,
            &mut trie_dispatch,
            WalkPassInput {
                program,
                source,
                profile: &mut self.input.profile,
            },
        ));
        let token_plan = pass.prepare_emit(program);
        pass.execute_pass(phase, token_plan)
    }

    /// Evaluates emit hits with optional pre-/post-evaluation exclude passes and writes into `results`.
    fn evaluate_and_publish(
        &mut self,
        program: &'a DirectProgram,
        mut emit_hits: Vec<StructuralHit<T::Node>>,
    ) -> Result<Vec<DirectHit>, WalkError> {
        let source = self.input.source;
        let has_audit_comments = !program.body.base_admit.exclude_deltas.is_empty()
            && emit_hits.iter().any(|hit| {
                program
                    .body
                    .clauses
                    .get(hit.clause.0)
                    .is_some_and(|clause| matches!(clause.policy, CompiledPolicy::AuditComments(_)))
            });
        let audit_pre_exclude = if has_audit_comments {
            let probe: Vec<DirectHit> = emit_hits
                .iter()
                .filter_map(|hit| {
                    program
                        .body
                        .clauses
                        .get(hit.clause.0)
                        .map(|clause| DirectHit {
                            rule: clause.rule,
                            id: NodeIdentity {
                                start: Offset(0),
                                end: Offset(0),
                                kind: KindBits(0),
                            },
                            start: Offset(0),
                            end: Offset(0),
                        })
                })
                .collect();
            if self.owner.pass.mark_hit_rules(program, &probe) == Flag::Raised {
                emit_hits.extend(self.run_exclude_pass(program)?);
            }
            Flag::Raised
        } else {
            Flag::Lowered
        };
        let mut published = {
            let eval_session = E::Session::from((&self.owner.evaluator, self.tree));
            eval_session.evaluate(program, self.input.file, source, emit_hits)?
        };
        if audit_pre_exclude == Flag::Lowered
            && !published.is_empty()
            && !program.body.base_admit.exclude_deltas.is_empty()
            && self
                .owner
                .pass
                .mark_hit_rules_with_spans(program, &published)
                == Flag::Raised
        {
            let ex_hits = self.run_exclude_pass(program)?;
            if !ex_hits.is_empty() {
                let ex_eval = E::Session::from((&self.owner.evaluator, self.tree));
                ex_eval.apply_exclusions(
                    program,
                    self.input.file,
                    source,
                    ex_hits,
                    &mut published,
                )?;
            }
        }
        Ok(published)
    }

    /// Execute Stage-1 extraction over `self.tree` using the shared profile.
    fn run_extract_on_tree(
        &mut self,
        extract_program: &'a ExtractProgram,
        rows: &mut Vec<ExtractedRow>,
    ) -> Result<(), WalkError> {
        let emit_hits = self.run_emit_pass(&extract_program.direct, WalkPhase::Emit)?;
        if emit_hits.is_empty() {
            return Ok(());
        }
        let eval_session = E::Session::from((&self.owner.evaluator, self.tree));
        eval_session.extract(
            &extract_program.direct,
            &extract_program.specs,
            self.input.file,
            self.input.source,
            emit_hits,
            rows,
        )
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
    /// Execute active match and extraction passes against `self.tree`.
    fn run_all_targets(&mut self) -> Result<(), WalkError> {
        let both_active = matches!(self.input.match_target, MatchTarget::Collect { .. })
            && matches!(self.input.extract, ExtractTarget::Collect { .. });
        if let MatchTarget::Collect { program, .. } = &self.input.match_target {
            let prog = *program;
            let should_run = if both_active {
                self.owner
                    .pass
                    .screen_file(prog, self.input.file, self.input.source)
            } else {
                Flag::Raised
            };
            if should_run == Flag::Raised {
                let emit_hits = self.run_emit_pass(prog, WalkPhase::Emit)?;
                if !emit_hits.is_empty() {
                    let published = self.evaluate_and_publish(prog, emit_hits)?;
                    if let MatchTarget::Collect { results, .. } = &mut self.input.match_target {
                        **results = published;
                    }
                }
            }
        }
        self.tree.semantic_diagnostics(self.input.diagnostics);
        if let ExtractTarget::Collect { program, .. } = &self.input.extract {
            let ext = *program;
            let should_run = if both_active {
                self.owner
                    .pass
                    .screen_file(&ext.direct, self.input.file, self.input.source)
            } else {
                Flag::Raised
            };
            if should_run == Flag::Raised {
                let mut rows_tmp = Vec::new();
                self.run_extract_on_tree(ext, &mut rows_tmp)?;
                if let ExtractTarget::Collect { rows, .. } = &mut self.input.extract {
                    rows.extend(rows_tmp);
                }
            }
        }
        Ok(())
    }
}
