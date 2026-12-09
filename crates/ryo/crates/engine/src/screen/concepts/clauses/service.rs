//! Per-file contents-pass evaluation service over deduplicated clauses.

use super::interface::Clauses;
use super::schema::{
    InsertionState, cached_rule_requirements, intern_shape_clause, intern_word_clause,
};
use super::types::{
    BindingClausePlan, BoundShapeClause, BoundWordClause, ClauseAnswer, ClauseBinding, ClauseTable,
    CutStatus, EarlyRetireEligibility, FieldProjectionState, FieldWordKey, UnsatisfiableFlag,
};
use crate::screen::concepts::evaluate::types::BitHit;
use crate::screen::constants::{
    OUTCOME_RUN, OUTCOME_SKIP, ROWS_IN, ROWS_OUT, SCREEN_CLAUSES, SCREEN_CONTENTS_POPULATE,
};
use crate::screen::interface::ScreenFile;
use crate::screen::types::{
    PositionWords, ProjectionCoverage, ScreenRequirements, ScreenScratch, ScreenTarget, Screens,
    Verdict,
};
use instrumentation::{CountAmount, Instruments, MeasurementCount};
use rustc_hash::FxHashMap;
use ryo_plan::{BindingNumber, RuleCut};
use ryo_programs::{BoundPrograms, Programs, TreeNeed};
use ryo_relations::Relation;
use ryo_symbols::Intern;
use ryo_table::Count;
use ryo_tree::{FieldCode, Presence, TreeRead as _};

/// Output of binding all admitted rules' prerequisite clauses for one target.
#[derive(Debug)]
pub(crate) struct PreparedClauses {
    /// Shared immutable clause table.
    pub table: ClauseTable,
    /// Additional `TreeNeed`s contributed by bound clauses per binding.
    pub extra_tree_needs: FxHashMap<BindingNumber, Vec<TreeNeed>>,
    /// Count of fresh rule-requirement cache insertions performed.
    pub insertions: Count,
}

/// Binds prerequisite clauses for all admitted bindings and interns clause words before freeze.
#[must_use = "Store the bound ClauseTable and merge extra_tree_needs into Screens."]
pub(crate) fn bind_all_clauses(
    programs: &Programs,
    requirements: &ScreenRequirements,
    bound: &BoundPrograms,
    admitted: &[ClauseBinding],
    target: ScreenTarget<'_>,
    words: &mut impl Intern,
) -> PreparedClauses {
    let mut table = ClauseTable::default();
    let (mut shape_dedup, mut word_dedup) = (FxHashMap::default(), FxHashMap::default());
    let mut extra_tree_needs: FxHashMap<BindingNumber, Vec<TreeNeed>> = FxHashMap::default();
    let mut insertions = 0_usize;
    let (kinds_vocab, fields_vocab) = match target {
        ScreenTarget::Claimed(lang) => (lang.kinds, lang.fields),
        ScreenTarget::Unclaimed => (&[][..], &[][..]),
    };
    for entry in admitted {
        let Ok(reads) = ryo_programs::reads(bound, entry.binding) else {
            continue;
        };
        let lookup = cached_rule_requirements(requirements, programs, entry.rule, target);
        if lookup.inserted == InsertionState::Inserted {
            insertions = insertions.saturating_add(1_usize);
        }
        let mut shape_ids = Vec::with_capacity(lookup.requirements.shape.items.len());
        let mut needs_fields = false;
        for raw_shape in &lookup.requirements.shape.items {
            let cid = intern_shape_clause(
                raw_shape,
                kinds_vocab,
                fields_vocab,
                &mut table.shape_clauses,
                &mut shape_dedup,
            );
            if table
                .shape_clauses
                .get(cid.0)
                .is_some_and(|clause| !clause.fields.is_empty())
            {
                needs_fields = true;
            }
            shape_ids.push(cid);
        }
        let mut word_ids = Vec::with_capacity(lookup.requirements.words.items.len());
        for raw_word in &lookup.requirements.words.items {
            word_ids.push(intern_word_clause(
                raw_word,
                words,
                &mut table.word_clauses,
                &mut word_dedup,
            ));
        }
        let mut extra = Vec::new();
        if needs_fields {
            extra.push(TreeNeed::Fields);
        }
        if !word_ids.is_empty() {
            extra.push(TreeNeed::Words);
        }
        if !extra.is_empty() {
            let _old = extra_tree_needs.insert(entry.binding, extra);
        }
        let cut = match ryo_programs::bound_cut(bound, entry.binding) {
            RuleCut::FileLocal => CutStatus::FileLocal,
            RuleCut::ProjectOnly | RuleCut::Split(_) => CutStatus::Cut,
        };
        let has_late_reads = if !reads.declared.is_empty() || !reads.hosted.is_empty() {
            Presence::Present
        } else {
            Presence::Absent
        };
        let early_retire = if cut == CutStatus::FileLocal
            && reads.filled.is_empty()
            && has_late_reads == Presence::Absent
        {
            EarlyRetireEligibility::Eligible
        } else {
            EarlyRetireEligibility::Deferred
        };
        let filled_reads: Box<[Relation]> = reads.filled.iter().map(|item| item.relation).collect();
        let _old = table.by_binding.insert(
            entry.binding,
            BindingClausePlan {
                unsatisfiable: lookup.requirements.unsatisfiable,
                shape_clauses: shape_ids.into_boxed_slice(),
                word_clauses: word_ids.into_boxed_slice(),
                early_retire,
                cut,
                filled_reads,
                has_late_reads,
            },
        );
    }
    PreparedClauses {
        table,
        extra_tree_needs,
        insertions: Count::from(insertions),
    }
}

/// Default [`Clauses`] service implementing the pre-fill contents pass.
#[derive(Clone, Debug)]
pub struct ClausesService<I> {
    /// Measuring adapter injected at composition time.
    instruments: I,
}

impl<I> ClausesService<I>
where
    I: Instruments,
{
    /// Builds the contents-pass service with its measuring kit.
    #[must_use = "Constructing ClausesService has no effect unless handed to ScreenService or Clauses::contents is called."]
    pub fn new(instruments: I) -> Self {
        Self { instruments }
    }
}

impl<I> Clauses for ClausesService<I>
where
    I: Instruments,
{
    fn contents<F>(
        &self,
        screens: &Screens,
        bindings: &[BindingNumber],
        file: &F,
        scratch: &mut ScreenScratch,
        verdicts: &mut [Verdict],
    ) where
        F: ScreenFile,
    {
        let start = self.instruments.enter(SCREEN_CLAUSES);
        let surviving = run_contents_pass(
            screens,
            bindings,
            file,
            scratch,
            verdicts,
            &self.instruments,
        );
        for verdict in verdicts.iter().take(bindings.len()) {
            let outcome = match verdict {
                Verdict::Skip => OUTCOME_SKIP,
                Verdict::Run
                | Verdict::Absent
                | Verdict::ExactCandidate
                | Verdict::DeferredEmpty => OUTCOME_RUN,
            };
            self.instruments.outcome(SCREEN_CLAUSES, outcome);
        }
        let counts = [
            MeasurementCount {
                name: ROWS_IN,
                value: CountAmount::from(u64::try_from(bindings.len()).unwrap_or(u64::MAX)),
            },
            MeasurementCount {
                name: ROWS_OUT,
                value: CountAmount::from(u64::try_from(usize::from(surviving)).unwrap_or(u64::MAX)),
            },
        ];
        self.instruments.leave(start, &counts);
    }
}

/// Populates present field words from `file.field_words()` and `tree.ids_of_field`, including sparse codes.
pub(crate) fn project_present_fields<F>(file: &F, scratch: &mut ScreenScratch)
where
    F: ScreenFile,
{
    let clause_state = &mut scratch.as_mut().clauses;
    if clause_state.fields_loaded == FieldProjectionState::Loaded {
        return;
    }
    let tree = file.tree();
    for (idx, &word) in file.field_words().iter().enumerate() {
        let Ok(code) = u16::try_from(idx) else {
            break;
        };
        if !tree.ids_of_field(FieldCode::from(code)).is_empty() {
            let _inserted = clause_state
                .present_fields
                .insert(FieldWordKey(u64::from(word)));
        }
    }
    clause_state.fields_loaded = FieldProjectionState::Loaded;
}

/// Evaluates one deduplicated shape clause once per file, respecting projection completeness.
fn shape_clause_missing<F, I>(
    clause: &BoundShapeClause,
    file: &F,
    scratch: &mut ScreenScratch,
    instruments: &I,
) -> ClauseAnswer
where
    F: ScreenFile,
    I: Instruments,
{
    if let Some(&cached) = scratch.as_ref().clauses.shape_answers.get(clause.id.0)
        && cached != ClauseAnswer::Unknown
    {
        return cached;
    }
    let answer = if clause.has_unknown == Presence::Present {
        ClauseAnswer::Satisfied
    } else {
        let complete = file.complete();
        let kinds_missing = if clause.has_kinds == Presence::Present {
            if complete.kinds == ProjectionCoverage::Complete {
                ryo_tree::tree_read::service::intersects(file.tree().kinds_present(), &clause.kinds)
                    == Presence::Absent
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
            let pop_start = instruments.enter(SCREEN_CONTENTS_POPULATE);
            project_present_fields(file, scratch);
            instruments.leave(pop_start, &[]);
            let field_words = file.field_words();
            clause.fields.iter().all(|&code| {
                let code_idx = usize::from(u16::from(code));
                match field_words.get(code_idx) {
                    Some(&word) => !scratch
                        .as_ref()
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
    if let Some(slot) = scratch.as_mut().clauses.shape_answers.get_mut(clause.id.0) {
        *slot = answer;
    }
    answer
}

/// Evaluates one deduplicated word clause once per file stamp using the shared distinct-word scan.
fn word_clause_missing<F>(
    clause: &BoundWordClause,
    file: &F,
    scratch: &mut ScreenScratch,
) -> ClauseAnswer
where
    F: ScreenFile,
{
    if let Some(&cached) = scratch.as_ref().clauses.word_answers.get(clause.id.0)
        && cached != ClauseAnswer::Unknown
    {
        return cached;
    }
    let answer = if clause.has_unknown == Presence::Present
        || file.complete().words != ProjectionCoverage::Complete
    {
        ClauseAnswer::Satisfied
    } else if let PositionWords::Projected(word_ids) = file.words() {
        let all_missing = clause.words.iter().all(|&word_id| {
            scratch
                .as_mut()
                .eval
                .distinct_words
                .contains_word(word_ids, word_id)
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
    if let Some(slot) = scratch.as_mut().clauses.word_answers.get_mut(clause.id.0) {
        *slot = answer;
    }
    answer
}

/// Executes the pre-fill contents pass over `bindings` and returns the count left `Run`.
pub(crate) fn run_contents_pass<F, I>(
    screens: &Screens,
    bindings: &[BindingNumber],
    file: &F,
    scratch: &mut ScreenScratch,
    verdicts: &mut [Verdict],
    instruments: &I,
) -> Count
where
    F: ScreenFile,
    I: Instruments,
{
    let clause_table = &screens.as_ref().clauses;
    scratch.as_mut().clauses.reset_file(
        Count::from(clause_table.shape_clauses.len()),
        Count::from(clause_table.word_clauses.len()),
    );
    scratch.as_mut().eval.distinct_words.clear();
    let partials = file.read_in_part();
    let mut survivors = 0_usize;

    for (&binding, verdict) in bindings.iter().zip(verdicts.iter_mut()) {
        let Some(plan) = clause_table.by_binding.get(&binding) else {
            *verdict = Verdict::Run;
            survivors = survivors.saturating_add(1_usize);
            continue;
        };
        if plan.cut == CutStatus::Cut || plan.filled_reads.iter().any(|rel| partials.contains(rel))
        {
            *verdict = Verdict::Run;
            survivors = survivors.saturating_add(1_usize);
            continue;
        }
        let shape_excluded = plan.unsatisfiable == UnsatisfiableFlag::Unsatisfiable
            || plan.shape_clauses.iter().any(|&cid| {
                clause_table.shape_clauses.get(cid.0).is_some_and(|cl| {
                    shape_clause_missing(cl, file, scratch, instruments) == ClauseAnswer::Missing
                })
            });
        let excluded = if shape_excluded {
            true
        } else {
            plan.word_clauses.iter().any(|&cid| {
                clause_table.word_clauses.get(cid.0).is_some_and(|cl| {
                    word_clause_missing(cl, file, scratch) == ClauseAnswer::Missing
                })
            })
        };
        if excluded {
            if plan.early_retire == EarlyRetireEligibility::Eligible && partials.is_empty() {
                *verdict = Verdict::Skip;
            } else {
                let _inserted = scratch.as_mut().clauses.deferred_excluded.insert(binding);
                *verdict = Verdict::Run;
                survivors = survivors.saturating_add(1_usize);
            }
        } else {
            *verdict = Verdict::Run;
            survivors = survivors.saturating_add(1_usize);
        }
    }
    Count::from(survivors)
}
