//! Requirement extraction, clause atom binding, and per-file contents-pass evaluation service.
use super::constants::CLAUSE_CAP;
use super::types::{
    BindingClausePlan, BoundShapeClause, BoundWordClause, ClauseAnswer, ClauseId, ClauseList,
    ClauseSpelling, ClauseTable, CutStatus, EarlyRetireEligibility, ExclusionCheck,
    FieldProjectionState, FieldWordKey, FileClauseState, FileStamp, RawClause, UnsatisfiableFlag,
    WordClauseOrigin,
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

/// Default [`ClausesServicePort`] owner owning instrumentation.
#[derive(Clone)]
pub(super) struct ClausesService<I> {
    /// Measuring adapter injected at composition time.
    instruments: I,
}

/// Borrowed per-file contents-pass writer binding owner instrumentation, file, and scratch.
pub(super) struct ClausesSessionWriter<'a, P, F> {
    /// Borrowed owner service supplying instrumentation.
    owner: &'a P,
    /// Bound file.
    file: &'a F,
    /// Worker buffers.
    buffers: &'a mut ScreenScratch,
}

impl<'a, P, F> ClausesSessionWriter<'a, P, F> {
    /// Binds owning instrumentation, open file view, and worker scratch buffers.
    pub(super) fn with(owner: &'a P, file: &'a F, buffers: &'a mut ScreenScratch) -> Self {
        Self {
            owner,
            file,
            buffers,
        }
    }
}

impl<I> Debug for ClausesService<I> {
    fn fmt(&self, f: &mut Formatter<'_>) -> FmtResult {
        f.debug_struct(stringify!(ClausesService))
            .finish_non_exhaustive()
    }
}

impl<I> ClausesService<I>
where
    I: Instruments,
{
    /// Builds the contents-pass service with its measuring kit.
    #[must_use = "Constructing ClausesService has no effect unless handed to ScreenService or ClausesServicePort::contents is called."]
    pub(super) const fn new(instruments: I) -> Self {
        Self { instruments }
    }
}

impl<I> ClausesServicePort for ClausesService<I>
where
    I: Instruments,
{
    type Recorder = I;
    fn instruments(&self) -> &I {
        &self.instruments
    }
    type Session<'a, F>
        = ClausesSessionWriter<'a, Self, F>
    where
        Self: 'a,
        F: ScreenFileServicePort + 'a;
}

impl<'a, P, F> From<(&'a P, &'a F, &'a mut ScreenScratch)> for ClausesSessionWriter<'a, P, F> {
    fn from((owner, file, buffers): (&'a P, &'a F, &'a mut ScreenScratch)) -> Self {
        Self::with(owner, file, buffers)
    }
}
impl<I, F: ScreenFileServicePort> ClausesSessionServicePort
    for ClausesSessionWriter<'_, ClausesService<I>, F>
where
    I: Instruments,
{
    fn contents(
        &mut self,
        screens: &Screens,
        bindings: &[BindingNumber],
        verdicts: &mut [Verdict],
    ) {
        let start = self
            .owner
            .instruments
            .enter(ScreenPoint::ScreenContents.into());
        let surviving = self.run_contents_pass(screens, bindings, verdicts);
        for verdict in verdicts.iter().take(bindings.len()) {
            let outcome = match verdict {
                Verdict::Skip => ScreenOutcome::Skip,
                Verdict::Run
                | Verdict::Absent
                | Verdict::ExactCandidate
                | Verdict::DeferredEmpty => ScreenOutcome::Run,
            };
            self.owner
                .instruments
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
        self.owner.instruments.leave(start, &counts);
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
    for ClausesSessionWriter<'_, ClausesService<I>, F>
{
    /// Populates present field words from `file.field_words()` and `tree.ids_of_field`, including sparse codes.
    fn project_present_fields(&mut self) {
        let clause_state = &mut self.buffers.clauses;
        if clause_state.fields_loaded == FieldProjectionState::Loaded {
            return;
        }
        let tree = self.file.tree();
        for (idx, &word) in self.file.field_words().iter().enumerate() {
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
        if let Some(&cached) = self.buffers.clauses.shape_answers.get(clause.id.0)
            && cached != ClauseAnswer::Unknown
        {
            return Presence::Absent;
        }
        if clause.has_unknown == Presence::Absent
            && !clause.fields.is_empty()
            && self.file.complete().fields == ProjectionCoverage::Complete
            && self.buffers.clauses.fields_loaded == FieldProjectionState::Unloaded
        {
            Presence::Present
        } else {
            Presence::Absent
        }
    }

    /// Evaluates one deduplicated shape clause once per file after any needed field projection.
    fn eval_shape_clause_loaded(&mut self, clause: &BoundShapeClause) -> ClauseAnswer {
        if let Some(&cached) = self.buffers.clauses.shape_answers.get(clause.id.0)
            && cached != ClauseAnswer::Unknown
        {
            return cached;
        }
        let answer = if clause.has_unknown == Presence::Present {
            ClauseAnswer::Satisfied
        } else {
            let complete = self.file.complete();
            let kinds_missing = if clause.has_kinds == Presence::Present {
                if complete.kinds == ProjectionCoverage::Complete {
                    self.file.intersects(&clause.kinds) == Presence::Absent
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
                let field_words = self.file.field_words();
                clause.fields.iter().all(|&code| {
                    let code_idx = usize::from(u16::from(code));
                    match field_words.get(code_idx) {
                        Some(&word) => !self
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
        if let Some(slot) = self.buffers.clauses.shape_answers.get_mut(clause.id.0) {
            *slot = answer;
        }
        answer
    }

    /// Evaluates one deduplicated word clause once per file stamp using the shared distinct-word scan.
    fn word_clause_missing(&mut self, clause: &BoundWordClause) -> ClauseAnswer {
        if let Some(&cached) = self.buffers.clauses.word_answers.get(clause.id.0)
            && cached != ClauseAnswer::Unknown
        {
            return cached;
        }
        let answer = if clause.has_unknown == Presence::Present
            || self.file.complete().words != ProjectionCoverage::Complete
            || (clause.origin == WordClauseOrigin::FactColumn
                && self.buffers.non_ascii_bare_word == NonAsciiBareWord::Present)
        {
            ClauseAnswer::Satisfied
        } else if let PositionWords::Projected(word_ids) = self.file.words() {
            let all_missing = clause.words.iter().all(|&word_id| {
                BitHit::from((&mut self.buffers.eval.distinct_words, word_ids, word_id))
                    == BitHit::Absent
            });
            if all_missing {
                ClauseAnswer::Missing
            } else {
                ClauseAnswer::Satisfied
            }
        } else {
            ClauseAnswer::Satisfied
        };
        if let Some(slot) = self.buffers.clauses.word_answers.get_mut(clause.id.0) {
            *slot = answer;
        }
        answer
    }

    /// Resets per-file clause scratch buffers ahead of a contents pass.
    fn reset_contents_scratch(&mut self, clause_table: &ClauseTable) {
        self.buffers.clauses.reset_file(
            Count::from(clause_table.shape_clauses.len()),
            Count::from(clause_table.word_clauses.len()),
        );
        {
            for word in self.buffers.eval.distinct_words.unique.drain(..) {
                let raw = usize::try_from(u32::from(word)).unwrap_or(0_usize);
                if let Some(slot) = self
                    .buffers
                    .eval
                    .distinct_words
                    .seen
                    .get_mut(raw / BITS_PER_WORD)
                {
                    slot.0 = 0_u64;
                }
            }
            self.buffers.eval.distinct_words.cursor = Count::from(0_usize);
        }
        self.buffers.absent.clear();
        self.buffers.exact.clear();
        self.buffers.exact_masks_len = Count::from(0_usize);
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
                let _inserted = self.buffers.clauses.deferred_excluded.insert(binding);
                *verdict = Verdict::Run;
                Presence::Present
            }
        } else {
            *verdict = Verdict::Run;
            Presence::Present
        }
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
        let file = self.file;
        let partials = file.read_in_part();
        let parse = file.parse();
        let mut survivors = 0_usize;

        for (&binding, verdict) in bindings.iter().zip(verdicts.iter_mut()) {
            let Some(plan) = clause_table.by_binding.get(&binding) else {
                *verdict = Verdict::Run;
                survivors = survivors.saturating_add(1_usize);
                continue;
            };
            if plan.cut == CutStatus::ProjectOnly
                || plan.filled_reads.iter().any(|rel| partials.contains(rel))
            {
                *verdict = Verdict::Run;
                survivors = survivors.saturating_add(1_usize);
                continue;
            }
            let outcome = match self.check_binding_plan(clause_table, plan) {
                ExclusionCheck::NeedsFields => {
                    let pop_start = self
                        .owner
                        .instruments
                        .enter(ScreenPoint::ContentsPopulate.into());
                    self.project_present_fields();
                    self.owner.instruments.leave(pop_start, &[]);
                    self.check_binding_plan(clause_table, plan)
                }
                other @ (ExclusionCheck::Excluded | ExclusionCheck::Survived) => other,
            };
            let excluded = if outcome == ExclusionCheck::Excluded {
                Presence::Present
            } else {
                Presence::Absent
            };
            if self.record_binding_verdict(binding, plan, excluded, parse, &partials, verdict)
                == Presence::Present
            {
                survivors = survivors.saturating_add(1_usize);
            }
        }
        Count::from(survivors)
    }
}

impl<I: Instruments, F: ScreenFileServicePort> ClausesSessionWriter<'_, ClausesService<I>, F> {
    /// Evaluates one clause set against `self.file`, requesting field projection lazily only when needed.
    fn check_clause_set(
        &mut self,
        table: &ClauseTable,
        unsat: UnsatisfiableFlag,
        shapes: &[ClauseId],
        words: &[ClauseId],
    ) -> ExclusionCheck {
        if unsat == UnsatisfiableFlag::Unsatisfiable {
            return ExclusionCheck::Excluded;
        }
        for &cid in shapes {
            if let Some(clause) = table.shape_clauses.get(cid.0) {
                if self.clause_needs_field_load(clause) == Presence::Present {
                    return ExclusionCheck::NeedsFields;
                }
                if self.eval_shape_clause_loaded(clause) == ClauseAnswer::Missing {
                    return ExclusionCheck::Excluded;
                }
            }
        }
        if words.iter().any(|&cid| {
            table
                .word_clauses
                .get(cid.0)
                .is_some_and(|clause| self.word_clause_missing(clause) == ClauseAnswer::Missing)
        }) {
            ExclusionCheck::Excluded
        } else {
            ExclusionCheck::Survived
        }
    }

    /// Evaluates whether `plan` is proved excluded on `self.file`, or requests lazy field projection.
    fn check_binding_plan(
        &mut self,
        table: &ClauseTable,
        plan: &BindingClausePlan,
    ) -> ExclusionCheck {
        match plan.cut {
            CutStatus::ProjectOnly => ExclusionCheck::Survived,
            CutStatus::FileLocal => self.check_clause_set(
                table,
                plan.unsatisfiable,
                &plan.shape_clauses,
                &plan.word_clauses,
            ),
            CutStatus::Split if plan.crossings.is_empty() => ExclusionCheck::Survived,
            CutStatus::Split => {
                for crossing in &plan.crossings {
                    match self.check_clause_set(
                        table,
                        crossing.unsatisfiable,
                        &crossing.shape_clauses,
                        &crossing.word_clauses,
                    ) {
                        ExclusionCheck::Excluded => {}
                        other @ (ExclusionCheck::Survived | ExclusionCheck::NeedsFields) => {
                            return other;
                        }
                    }
                }
                ExclusionCheck::Excluded
            }
        }
    }
}
