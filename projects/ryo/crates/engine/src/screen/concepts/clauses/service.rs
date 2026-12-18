//! Requirement extraction, clause atom binding, and per-file contents-pass evaluation service.
use super::constants::CLAUSE_CAP;
use super::types::{
    BindingClausePlan, BoundShapeClause, BoundWordClause, ClauseAnswer, ClauseList, ClauseSpelling,
    ClauseTable, CutStatus, EarlyRetireEligibility, FieldProjectionState, FieldWordKey,
    FileClauseState, FileStamp, RawClause, UnsatisfiableFlag, WordClauseOrigin,
};
use crate::screen::concepts::clause_evaluation::interface::ClauseEvaluationServicePort;
use crate::screen::concepts::clauses::interface::ClausesServicePort;
use crate::screen::concepts::clauses::interface::ClausesSessionServicePort;
use crate::screen::concepts::witness_run::constants::BITS_PER_WORD;
use crate::screen::concepts::witness_run::types::BitHit;
use crate::screen::interface::ScreenFileServicePort;
use crate::screen::types::{
    NonAsciiBareWord, ParseRecovery, PositionWords, ProjectionCoverage, ScreenCount, ScreenOutcome,
    ScreenPoint, ScreenScratch, Screens, Verdict,
};
use core::fmt::{Debug, Formatter, Result as FmtResult};
use core::ops::BitAndAssign;
use core::ops::BitOr;
use instrumentation::{CountAmount, Instruments, MeasurementCount};
use ryo_plan::lower::types::BindingNumber;
use ryo_relations::catalog::types::Relation;
use ryo_table::table::types::Count;
use ryo_tree::tree_read::types::{FieldCode, Presence};
use std::collections::BTreeSet;
use std::sync::Arc;

impl ClauseList {
    /// Constructs a list holding a single disjunctive clause.
    #[must_use = "Use the singleton ClauseList to build rule prerequisites."]
    pub(crate) fn singleton(clause: RawClause) -> Self {
        Self {
            items: vec![clause],
        }
    }

    /// Sorts clauses by ascending alternative count, deduplicates, and truncates to [`CLAUSE_CAP`].
    fn normalize(&mut self) {
        self.items.sort_unstable_by(|left, right| {
            left.0
                .len()
                .cmp(&right.0.len())
                .then_with(|| left.cmp(right))
        });
        self.items.dedup();
        self.items.truncate(CLAUSE_CAP);
    }
}

/// Bound per-file contents-pass state borrowing the file and exclusive worker buffers.
pub(super) struct ClausesSessionState<'a, F> {
    /// Bound file.
    pub(super) file: &'a F,
    /// Worker buffers.
    pub(super) buffers: &'a mut ScreenScratch,
}

/// Default [`ClausesServicePort`] service or bound per-file contents-pass session.
pub(super) struct ClausesService<P, State = ()> {
    /// Measuring adapter injected at composition time (borrowed `&I` on active sessions).
    policies: P,
    /// Idle `()` on root service, or active per-file borrows on a session.
    state: State,
}

impl<P, State> Debug for ClausesService<P, State> {
    fn fmt(&self, f: &mut Formatter<'_>) -> FmtResult {
        f.debug_struct(stringify!(ClausesService))
            .finish_non_exhaustive()
    }
}

impl<P: Clone> Clone for ClausesService<P> {
    fn clone(&self) -> Self {
        Self {
            policies: self.policies.clone(),
            state: (),
        }
    }
}

impl<P> AsRef<P> for ClausesService<P> {
    fn as_ref(&self) -> &P {
        &self.policies
    }
}

impl<I> ClausesService<I>
where
    I: Instruments,
{
    /// Builds the contents-pass service with its measuring kit.
    #[must_use = "Constructing ClausesService has no effect unless handed to ScreenService or ClausesServicePort::contents is called."]
    pub(super) const fn new(instruments: I) -> Self {
        Self {
            policies: instruments,
            state: (),
        }
    }
}

impl<I> ClausesServicePort for ClausesService<I>
where
    I: Instruments,
{
    type Recorder = I;
    fn instruments(&self) -> &I {
        &self.policies
    }
    type Session<'a, F>
        = ClausesService<&'a I, ClausesSessionState<'a, F>>
    where
        Self: 'a,
        F: ScreenFileServicePort + 'a;
}

impl<'a, S, P, F> From<(&'a S, &'a F, &'a mut ScreenScratch)>
    for ClausesService<&'a P, ClausesSessionState<'a, F>>
where
    S: AsRef<P>,
{
    fn from((owner, file, buffers): (&'a S, &'a F, &'a mut ScreenScratch)) -> Self {
        Self {
            policies: owner.as_ref(),
            state: ClausesSessionState { file, buffers },
        }
    }
}
impl<I, F: ScreenFileServicePort> ClausesSessionServicePort
    for ClausesService<&'_ I, ClausesSessionState<'_, F>>
where
    I: Instruments,
{
    fn contents(
        &mut self,
        screens: &Screens,
        bindings: &[BindingNumber],
        verdicts: &mut [Verdict],
    ) {
        let start = self.policies.enter(ScreenPoint::ScreenContents.into());
        let surviving = self.run_contents_pass(screens, bindings, verdicts);
        for verdict in verdicts.iter().take(bindings.len()) {
            let outcome = match verdict {
                Verdict::Skip => ScreenOutcome::Skip,
                Verdict::Run
                | Verdict::Absent
                | Verdict::ExactCandidate
                | Verdict::DeferredEmpty => ScreenOutcome::Run,
            };
            self.policies
                .outcome(ScreenPoint::ScreenContents.into(), outcome.into());
        }
        let counts = [
            MeasurementCount {
                name: ScreenCount::RowsIn.into(),
                value: CountAmount::from(u64::try_from(bindings.len()).unwrap_or(u64::MAX)),
            },
            MeasurementCount {
                name: ScreenCount::RowsOut.into(),
                value: CountAmount::from(u64::try_from(usize::from(surviving)).unwrap_or(u64::MAX)),
            },
        ];
        self.policies.leave(start, &counts);
    }
}

impl BitAndAssign<&Self> for ClauseList {
    fn bitand_assign(&mut self, rhs: &Self) {
        if rhs.items.is_empty() {
            return;
        }
        self.items.extend(rhs.items.iter().cloned());
        self.normalize();
    }
}
impl BitAndAssign<RawClause> for ClauseList {
    fn bitand_assign(&mut self, rhs: RawClause) {
        self.items.push(rhs);
        self.normalize();
    }
}
impl BitOr for &ClauseList {
    type Output = ClauseList;
    fn bitor(self, rhs: Self) -> ClauseList {
        if self.items.is_empty() || rhs.items.is_empty() {
            return ClauseList::default();
        }
        let mut combined = ClauseList::default();
        let mut left_only: Option<&RawClause> = None;
        for clause in &self.items {
            if rhs.items.contains(clause) {
                combined.items.push(clause.clone());
            } else if left_only.is_none() {
                left_only = Some(clause);
            } else {
                // Only the smallest differing left clause is paired into the union disjunction.
            }
        }
        if let Some(left) = left_only
            && let Some(right) = rhs.items.iter().find(|clause| !self.items.contains(clause))
        {
            let merged: BTreeSet<ClauseSpelling> = left.0.union(&right.0).cloned().collect();
            combined.items.push(RawClause(Arc::new(merged)));
        }
        combined.normalize();
        combined
    }
}

impl FileClauseState {
    /// Advance the file stamp and clear all cached answers.
    fn reset_file(&mut self, shape_count: Count, word_count: Count) {
        self.stamp = FileStamp(self.stamp.0.wrapping_add(1_u64));
        self.shape_answers.clear();
        self.shape_answers
            .resize(usize::from(shape_count), ClauseAnswer::Unknown);
        self.word_answers.clear();
        self.word_answers
            .resize(usize::from(word_count), ClauseAnswer::Unknown);
        self.fields_loaded = FieldProjectionState::Unloaded;
        self.present_fields.clear();
        self.deferred_excluded.clear();
    }
    /// Set up a test file and verify each requested memo has exactly its declared size.
    #[cfg(test)]
    pub(crate) fn start_test_file(&mut self, shape_count: Count, word_count: Count) {
        self.reset_file(shape_count, word_count);
        assert_eq!(self.shape_answers.len(), usize::from(shape_count));
        assert_eq!(self.word_answers.len(), usize::from(word_count));
    }
}

impl<I: Instruments, F: ScreenFileServicePort> ClauseEvaluationServicePort
    for ClausesService<&'_ I, ClausesSessionState<'_, F>>
{
    /// Populates present field words from `file.field_words()` and `tree.ids_of_field`, including sparse codes.
    fn project_present_fields(&mut self) {
        let clause_state = &mut self.state.buffers.clauses;
        if clause_state.fields_loaded == FieldProjectionState::Loaded {
            return;
        }
        let tree = self.state.file.tree();
        for (idx, &word) in self.state.file.field_words().iter().enumerate() {
            let Ok(code) = u16::try_from(idx) else {
                break;
            };
            if !tree[FieldCode::from(code)].is_empty() {
                let _inserted = clause_state
                    .present_fields
                    .insert(FieldWordKey(u64::from(word)));
            }
        }
        clause_state.fields_loaded = FieldProjectionState::Loaded;
    }

    /// Reports whether evaluating `clause` requires projecting field words for this file first.
    fn clause_needs_field_load(&mut self, clause: &BoundShapeClause) -> Presence {
        if let Some(&cached) = self.state.buffers.clauses.shape_answers.get(clause.id.0)
            && cached != ClauseAnswer::Unknown
        {
            return Presence::Absent;
        }
        if clause.has_unknown == Presence::Absent
            && !clause.fields.is_empty()
            && self.state.file.complete().fields == ProjectionCoverage::Complete
            && self.state.buffers.clauses.fields_loaded == FieldProjectionState::Unloaded
        {
            Presence::Present
        } else {
            Presence::Absent
        }
    }

    /// Evaluates one deduplicated shape clause once per file after any needed field projection.
    fn eval_shape_clause_loaded(&mut self, clause: &BoundShapeClause) -> ClauseAnswer {
        if let Some(&cached) = self.state.buffers.clauses.shape_answers.get(clause.id.0)
            && cached != ClauseAnswer::Unknown
        {
            return cached;
        }
        let answer = if clause.has_unknown == Presence::Present {
            ClauseAnswer::Satisfied
        } else {
            let complete = self.state.file.complete();
            let kinds_missing = if clause.has_kinds == Presence::Present {
                if complete.kinds == ProjectionCoverage::Complete {
                    self.state.file.intersects(&clause.kinds) == Presence::Absent
                } else {
                    false
                }
            } else {
                true
            };
            let fields_missing = if clause.fields.is_empty() {
                true
            } else if complete.fields != ProjectionCoverage::Complete {
                false
            } else {
                let field_words = self.state.file.field_words();
                clause.fields.iter().all(|&code| {
                    let code_idx = usize::from(u16::from(code));
                    match field_words.get(code_idx) {
                        Some(&word) => !self
                            .state
                            .buffers
                            .clauses
                            .present_fields
                            .contains(&FieldWordKey(u64::from(word))),
                        None => false,
                    }
                })
            };
            if kinds_missing && fields_missing {
                ClauseAnswer::Missing
            } else {
                ClauseAnswer::Satisfied
            }
        };
        if let Some(slot) = self
            .state
            .buffers
            .clauses
            .shape_answers
            .get_mut(clause.id.0)
        {
            *slot = answer;
        }
        answer
    }

    /// Evaluates one deduplicated word clause once per file stamp using the shared distinct-word scan.
    fn word_clause_missing(&mut self, clause: &BoundWordClause) -> ClauseAnswer {
        if let Some(&cached) = self.state.buffers.clauses.word_answers.get(clause.id.0)
            && cached != ClauseAnswer::Unknown
        {
            return cached;
        }
        let answer = if clause.has_unknown == Presence::Present
            || self.state.file.complete().words != ProjectionCoverage::Complete
            || (clause.origin == WordClauseOrigin::FactColumn
                && self.state.buffers.non_ascii_bare_word == NonAsciiBareWord::Present)
        {
            ClauseAnswer::Satisfied
        } else if let PositionWords::Projected(word_ids) = self.state.file.words() {
            let all_missing = clause.words.iter().all(|&word_id| {
                BitHit::from((
                    &mut self.state.buffers.eval.distinct_words,
                    word_ids,
                    word_id,
                )) == BitHit::Absent
            });
            if all_missing {
                ClauseAnswer::Missing
            } else {
                ClauseAnswer::Satisfied
            }
        } else {
            ClauseAnswer::Satisfied
        };
        if let Some(slot) = self.state.buffers.clauses.word_answers.get_mut(clause.id.0) {
            *slot = answer;
        }
        answer
    }

    /// Resets per-file clause scratch buffers ahead of a contents pass.
    fn reset_contents_scratch(&mut self, clause_table: &ClauseTable) {
        self.state.buffers.clauses.reset_file(
            Count::from(clause_table.shape_clauses.len()),
            Count::from(clause_table.word_clauses.len()),
        );
        {
            for word in self.state.buffers.eval.distinct_words.unique.drain(..) {
                let raw = usize::try_from(u32::from(word)).unwrap_or(0_usize);
                if let Some(slot) = self
                    .state
                    .buffers
                    .eval
                    .distinct_words
                    .seen
                    .get_mut(raw / BITS_PER_WORD)
                {
                    slot.0 = 0_u64;
                }
            }
            self.state.buffers.eval.distinct_words.cursor = Count::from(0_usize);
        }
        self.state.buffers.absent.clear();
        self.state.buffers.exact.clear();
    }

    /// Applies the contents exclusion decision for one binding and returns whether it survives.
    fn record_binding_verdict(
        &mut self,
        binding: BindingNumber,
        plan: &BindingClausePlan,
        excluded: Presence,
        parse: ParseRecovery,
        partials: &[Relation],
        verdict: &mut Verdict,
    ) -> Presence {
        if excluded == Presence::Present {
            if plan.early_retire == EarlyRetireEligibility::Eligible
                && partials.is_empty()
                && parse == ParseRecovery::Whole
            {
                *verdict = Verdict::Skip;
                Presence::Absent
            } else {
                let _inserted = self.state.buffers.clauses.deferred_excluded.insert(binding);
                *verdict = Verdict::Run;
                Presence::Present
            }
        } else {
            *verdict = Verdict::Run;
            Presence::Present
        }
    }

    /// Evaluates one shape clause, entering `screen.contents.populate` if field projection runs.
    fn shape_clause_missing(&mut self, clause: &BoundShapeClause) -> ClauseAnswer {
        if self.clause_needs_field_load(clause) == Presence::Present {
            let pop_start = self.policies.enter(ScreenPoint::ContentsPopulate.into());
            self.project_present_fields();
            self.policies.leave(pop_start, &[]);
        }
        self.eval_shape_clause_loaded(clause)
    }

    /// Executes the instrumented contents pass over `bindings`, returning the count left `Run`.
    fn run_contents_pass(
        &mut self,
        screens: &Screens,
        bindings: &[BindingNumber],
        verdicts: &mut [Verdict],
    ) -> Count {
        let clause_table = &screens.clauses;
        self.reset_contents_scratch(clause_table);
        let file = self.state.file;
        let partials = file.read_in_part();
        let mut survivors = 0_usize;

        for (&binding, verdict) in bindings.iter().zip(verdicts.iter_mut()) {
            let Some(plan) = clause_table.by_binding.get(&binding) else {
                *verdict = Verdict::Run;
                survivors = survivors.saturating_add(1_usize);
                continue;
            };
            if plan.cut == CutStatus::Cut
                || plan.filled_reads.iter().any(|rel| partials.contains(rel))
            {
                *verdict = Verdict::Run;
                survivors = survivors.saturating_add(1_usize);
                continue;
            }
            let shape_excluded = plan.unsatisfiable == UnsatisfiableFlag::Unsatisfiable
                || plan.shape_clauses.iter().any(|&cid| {
                    clause_table.shape_clauses.get(cid.0).is_some_and(|clause| {
                        self.shape_clause_missing(clause) == ClauseAnswer::Missing
                    })
                });
            let excluded = if shape_excluded
                || plan.word_clauses.iter().any(|&cid| {
                    clause_table.word_clauses.get(cid.0).is_some_and(|clause| {
                        self.word_clause_missing(clause) == ClauseAnswer::Missing
                    })
                }) {
                Presence::Present
            } else {
                Presence::Absent
            };
            if self.record_binding_verdict(
                binding,
                plan,
                excluded,
                self.state.file.parse(),
                &partials,
                verdict,
            ) == Presence::Present
            {
                survivors = survivors.saturating_add(1_usize);
            }
        }
        Count::from(survivors)
    }
}
