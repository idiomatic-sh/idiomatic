//! Per-file contents-pass evaluation service over deduplicated clauses.

use super::interface::Clauses;
use super::types::{
    BoundShapeClause, BoundWordClause, ClauseAnswer, CutStatus, EarlyRetireEligibility,
    FieldProjectionState, FieldWordKey, UnsatisfiableFlag,
};
use crate::screen::concepts::evaluate::types::BitHit;
use crate::screen::constants::{
    OUTCOME_RUN, OUTCOME_SKIP, ROWS_IN, ROWS_OUT, SCREEN_CLAUSES, SCREEN_CONTENTS_POPULATE,
};
use crate::screen::interface::ScreenFile;
use crate::screen::types::{PositionWords, ProjectionCoverage, ScreenScratch, Screens, Verdict};
use instrumentation::{CountAmount, Instruments, MeasurementCount};
use ryo_plan::BindingNumber;
use ryo_table::Count;
use ryo_tree::{FieldCode, Presence, TreeRead as _};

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
