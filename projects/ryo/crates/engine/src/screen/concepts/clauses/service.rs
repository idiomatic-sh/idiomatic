//! Requirement extraction, clause atom binding, and per-file contents-pass evaluation service.

use crate::screen::concepts::distinct_words::interface::DistinctWords as _;
use crate::screen::concepts::file_cache::interface::FileCache as _;

use super::constants::{CLAUSE_CAP, FIELD_PREFIX, KIND_PREFIX};
use super::interface::Clauses;
use super::types::{
    BindingClausePlan, BoundShapeClause, BoundWordClause, ClauseAnswer, ClauseId, ClauseList,
    ClauseSpelling, ClauseTable, CutStatus, DerivedRequirements, EarlyRetireEligibility,
    FieldProjectionState, FieldWordKey, FileClauseState, FileStamp, PreparedClauses, RawClause,
    UnsatisfiableFlag, WordClauseKey, WordClauseOrigin,
};
use crate::screen::concepts::compile::types::{FactAvailability, TargetOffer};
use crate::screen::concepts::evaluate::types::BitHit;
use crate::screen::interface::ScreenFile;
use crate::screen::types::{
    Availability, ParseRecovery, PositionWords, ProjectionCoverage, ScreenCount, ScreenLanguage,
    ScreenOutcome, ScreenPoint, ScreenScratch, ScreenTarget, Screens, Verdict,
};
use instrumentation::{CountAmount, Instruments, MeasurementCount};
use rustc_hash::FxHashMap;
use ryo_plan::{BindingNumber, RuleCut};
use ryo_programs::{BoundPrograms, TreeNeed};
use ryo_relations::Relation;
use ryo_symbols::{Intern, TextBytes, TextId};
use ryo_table::{Count, NameText};
use ryo_tree::{FieldCode, KindBits, KindsPresent, Presence, TreeRead as _};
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

    /// Merges all clauses from `other`, keeping canonical order and capping at [`CLAUSE_CAP`].
    pub(crate) fn include(&mut self, other: &Self) {
        if other.items.is_empty() {
            return;
        }
        self.items.extend(other.items.iter().cloned());
        self.normalize();
    }

    /// Appends one clause and re-normalizes.
    pub(crate) fn push_clause(&mut self, clause: RawClause) {
        self.items.push(clause);
        self.normalize();
    }

    /// Combines two union branches into disjunctive requirements when both branches are constrained:
    /// preserves every clause shared by both branches plus the disjunction of the smallest differing pair.
    #[must_use = "Use the combined ClauseList for a union step's file prerequisites."]
    pub(crate) fn either(&self, other: &Self) -> Self {
        if self.items.is_empty() || other.items.is_empty() {
            return Self::default();
        }
        let mut combined = Self::default();
        let mut left_only: Option<&RawClause> = None;
        for clause in &self.items {
            if other.items.contains(clause) {
                combined.items.push(clause.clone());
            } else if left_only.is_none() {
                left_only = Some(clause);
            } else {
                // Only the smallest differing left clause is paired into the union disjunction.
            }
        }
        if let Some(left) = left_only
            && let Some(right) = other
                .items
                .iter()
                .find(|clause| !self.items.contains(clause))
        {
            let merged: BTreeSet<ClauseSpelling> = left.0.union(&right.0).cloned().collect();
            combined.items.push(RawClause(Arc::new(merged)));
        }
        combined.normalize();
        combined
    }

    /// Sorts clauses by ascending alternative count, deduplicates, and truncates to [`CLAUSE_CAP`].
    pub(crate) fn normalize(&mut self) {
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

impl FileClauseState {
    /// Clears all per-file clause state and advances the file stamp.
    pub(crate) fn reset_file(&mut self, shape_count: Count, word_count: Count) {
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

    /// Releases oversized per-file clause scratch buffers at file boundaries.
    pub(crate) fn end_file_and_shrink(&mut self) {
        use crate::screen::concepts::evaluate::constants::SOFT_CAP_CLAUSE_SCRATCH;
        self.present_fields.clear();
        if self.present_fields.capacity() > SOFT_CAP_CLAUSE_SCRATCH {
            self.present_fields.shrink_to(SOFT_CAP_CLAUSE_SCRATCH);
        }
        self.deferred_excluded.clear();
        if self.deferred_excluded.capacity() > SOFT_CAP_CLAUSE_SCRATCH {
            self.deferred_excluded.shrink_to(SOFT_CAP_CLAUSE_SCRATCH);
        }
    }
}

/// Builds an offer map from `language.relations` for provenance checks.
pub(crate) fn language_offers(language: &ScreenLanguage<'_>) -> FxHashMap<Relation, TargetOffer> {
    language
        .relations
        .iter()
        .map(|entry| {
            let available = match entry.offered.available {
                Availability::Available => FactAvailability::Available,
                Availability::Unavailable => FactAvailability::Unavailable,
            };
            (
                entry.relation,
                TargetOffer {
                    available,
                    expands: entry.offered.expands,
                    absent: entry.offered.absent,
                },
            )
        })
        .collect()
}

/// Reports `Presence::Present` when `text` contains no glob metacharacters.
pub(crate) fn is_wildcard_free(text: TextBytes<'_>) -> Presence {
    let bytes: &[u8] = text.into();
    if bytes
        .iter()
        .any(|&byte| matches!(byte, b'*' | b'?' | b'[' | b']' | b'{' | b'}' | b'\\'))
    {
        Presence::Absent
    } else {
        Presence::Present
    }
}

/// Deduplicates and packs one unbound shape clause into a `KindsPresent` bitmap and field list.
pub(crate) fn intern_shape_clause(
    raw: &RawClause,
    kinds_vocab: &[NameText<'static>],
    fields_vocab: &[NameText<'static>],
    out: &mut Vec<BoundShapeClause>,
    dedup: &mut FxHashMap<RawClause, ClauseId>,
) -> ClauseId {
    if let Some(&existing) = dedup.get(raw) {
        return existing;
    }
    let mut kind_codes = Vec::new();
    let mut field_codes = Vec::new();
    let mut has_unknown = Presence::Absent;
    for spelling in raw.0.iter() {
        let raw_text = spelling.0.as_ref();
        if let Some(kind_name) = raw_text.strip_prefix(KIND_PREFIX) {
            if let Some(code) = kinds_vocab
                .iter()
                .position(|&candidate| <&str>::from(candidate) == kind_name)
                .and_then(|pos| match u16::try_from(pos) {
                    Ok(val) => Some(KindBits::from(val)),
                    Err(_) => None,
                })
            {
                kind_codes.push(code);
            } else {
                has_unknown = Presence::Present;
            }
        } else if let Some(field_name) = raw_text.strip_prefix(FIELD_PREFIX) {
            if let Some(code) = fields_vocab
                .iter()
                .position(|&candidate| <&str>::from(candidate) == field_name)
                .and_then(|pos| match u16::try_from(pos) {
                    Ok(val) => Some(FieldCode::from(val)),
                    Err(_) => None,
                })
            {
                field_codes.push(code);
            } else {
                has_unknown = Presence::Present;
            }
        } else {
            has_unknown = Presence::Present;
        }
    }
    let has_kinds = if kind_codes.is_empty() {
        Presence::Absent
    } else {
        Presence::Present
    };
    let kinds: KindsPresent = kind_codes.into_iter().collect();
    let id = ClauseId(out.len());
    out.push(BoundShapeClause {
        id,
        kinds,
        has_kinds,
        fields: field_codes.into_boxed_slice(),
        has_unknown,
    });
    let _old = dedup.insert(raw.clone(), id);
    id
}

/// Deduplicates and interns one unbound word clause into owner-dictionary `TextId`s.
pub(crate) fn intern_word_clause(
    raw: &RawClause,
    origin: WordClauseOrigin,
    words: &mut impl Intern,
    out: &mut Vec<BoundWordClause>,
    dedup: &mut FxHashMap<WordClauseKey, ClauseId>,
) -> ClauseId {
    let key = WordClauseKey {
        raw: raw.clone(),
        origin,
    };
    if let Some(&existing) = dedup.get(&key) {
        return existing;
    }
    let mut ids = Vec::with_capacity(raw.0.len());
    for spelling in raw.0.iter() {
        let id: TextId = words.intern(TextBytes::from(spelling.0.as_bytes()));
        ids.push(id);
    }
    let id = ClauseId(out.len());
    out.push(BoundWordClause {
        id,
        words: ids.into_boxed_slice(),
        has_unknown: Presence::Absent,
        origin,
    });
    let _old = dedup.insert(key, id);
    id
}

/// Interns derived shape and word clause atoms into a shared [`ClauseTable`] before dictionary freeze.
#[must_use = "Store the bound ClauseTable and merge extra_tree_needs into Screens."]
pub(crate) fn bind_clause_atoms(
    derived: &DerivedRequirements,
    bound: &BoundPrograms,
    target: ScreenTarget<'_>,
    words: &mut impl Intern,
) -> PreparedClauses {
    let mut table = ClauseTable::default();
    let (mut shape_dedup, mut word_dedup) = (FxHashMap::default(), FxHashMap::default());
    let mut extra_tree_needs: FxHashMap<BindingNumber, Vec<TreeNeed>> = FxHashMap::default();
    let (kinds_vocab, fields_vocab) = match target {
        ScreenTarget::Claimed(lang) => (lang.kinds, lang.fields),
        ScreenTarget::Unclaimed => (&[][..], &[][..]),
    };
    for entry in &derived.entries {
        let Ok(reads) = ryo_programs::reads(bound, entry.binding) else {
            continue;
        };
        let mut shape_ids = Vec::with_capacity(entry.requirements.shape.items.len());
        let mut needs_fields = false;
        for raw_shape in &entry.requirements.shape.items {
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
        let mut word_ids = Vec::with_capacity(entry.requirements.words.items.len());
        for raw_word in &entry.requirements.words.items {
            word_ids.push(intern_word_clause(
                raw_word,
                entry.requirements.word_origin,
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
        let early_retire = if cut == CutStatus::FileLocal && reads.declared.is_empty() {
            EarlyRetireEligibility::Eligible
        } else {
            EarlyRetireEligibility::Deferred
        };
        let filled_reads: Box<[Relation]> = reads.filled.iter().map(|item| item.relation).collect();
        let _old = table.by_binding.insert(
            entry.binding,
            BindingClausePlan {
                unsatisfiable: entry.requirements.unsatisfiable,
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
        insertions: derived.insertions,
    }
}

/// Populates present field words from `file.field_words()` and `tree.ids_of_field`, including sparse codes.
pub(crate) fn project_present_fields<F>(file: &F, scratch: &mut ScreenScratch)
where
    F: ScreenFile,
{
    let clause_state = &mut scratch.clauses;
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

/// Reports whether evaluating `clause` requires projecting field words for this file first.
fn clause_needs_field_load<F>(
    clause: &BoundShapeClause,
    file: &F,
    scratch: &ScreenScratch,
) -> Presence
where
    F: ScreenFile,
{
    if let Some(&cached) = scratch.clauses.shape_answers.get(clause.id.0)
        && cached != ClauseAnswer::Unknown
    {
        return Presence::Absent;
    }
    if clause.has_unknown == Presence::Absent
        && !clause.fields.is_empty()
        && file.complete().fields == ProjectionCoverage::Complete
        && scratch.clauses.fields_loaded == FieldProjectionState::Unloaded
    {
        Presence::Present
    } else {
        Presence::Absent
    }
}

/// Evaluates one deduplicated shape clause once per file after any needed field projection.
fn eval_shape_clause_loaded<F>(
    clause: &BoundShapeClause,
    file: &F,
    scratch: &mut ScreenScratch,
) -> ClauseAnswer
where
    F: ScreenFile,
{
    if let Some(&cached) = scratch.clauses.shape_answers.get(clause.id.0)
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
            let field_words = file.field_words();
            clause.fields.iter().all(|&code| {
                let code_idx = usize::from(u16::from(code));
                match field_words.get(code_idx) {
                    Some(&word) => !scratch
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
    if let Some(slot) = scratch.clauses.shape_answers.get_mut(clause.id.0) {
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
    if let Some(&cached) = scratch.clauses.word_answers.get(clause.id.0)
        && cached != ClauseAnswer::Unknown
    {
        return cached;
    }
    let answer = if clause.has_unknown == Presence::Present
        || file.complete().words != ProjectionCoverage::Complete
        || (clause.origin == WordClauseOrigin::FactColumn
            && scratch.non_ascii_bare_word == crate::screen::types::NonAsciiBareWord::Present)
    {
        ClauseAnswer::Satisfied
    } else if let PositionWords::Projected(word_ids) = file.words() {
        let all_missing = clause.words.iter().all(|&word_id| {
            scratch.eval.distinct_words.contains_word(word_ids, word_id) == BitHit::Absent
        });
        if all_missing {
            ClauseAnswer::Missing
        } else {
            ClauseAnswer::Satisfied
        }
    } else {
        ClauseAnswer::Satisfied
    };
    if let Some(slot) = scratch.clauses.word_answers.get_mut(clause.id.0) {
        *slot = answer;
    }
    answer
}

/// Resets per-file clause scratch buffers ahead of a contents pass.
fn reset_contents_scratch(clause_table: &ClauseTable, scratch: &mut ScreenScratch) {
    scratch.clauses.reset_file(
        Count::from(clause_table.shape_clauses.len()),
        Count::from(clause_table.word_clauses.len()),
    );
    scratch.eval.distinct_words.clear();
    scratch.absent.clear();
    scratch.exact.clear();
}

/// Applies the contents exclusion decision for one binding and returns whether it survives.
fn record_binding_verdict(
    binding: BindingNumber,
    plan: &BindingClausePlan,
    excluded: Presence,
    parse: ParseRecovery,
    partials: &[Relation],
    scratch: &mut ScreenScratch,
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
            let _inserted = scratch.clauses.deferred_excluded.insert(binding);
            *verdict = Verdict::Run;
            Presence::Present
        }
    } else {
        *verdict = Verdict::Run;
        Presence::Present
    }
}

/// Executes the pure unmeasured pre-fill contents pass for direct `Screens::contents` delegation.
pub(crate) fn run_contents_pass_unmeasured<F>(
    screens: &Screens,
    bindings: &[BindingNumber],
    file: &F,
    scratch: &mut ScreenScratch,
    verdicts: &mut [Verdict],
) where
    F: ScreenFile,
{
    let clause_table = &screens.clauses;
    reset_contents_scratch(clause_table, scratch);
    let partials = file.read_in_part();

    for (&binding, verdict) in bindings.iter().zip(verdicts.iter_mut()) {
        let Some(plan) = clause_table.by_binding.get(&binding) else {
            *verdict = Verdict::Run;
            continue;
        };
        if plan.cut == CutStatus::Cut || plan.filled_reads.iter().any(|rel| partials.contains(rel))
        {
            *verdict = Verdict::Run;
            continue;
        }
        let shape_excluded = plan.unsatisfiable == UnsatisfiableFlag::Unsatisfiable
            || plan.shape_clauses.iter().any(|&cid| {
                clause_table.shape_clauses.get(cid.0).is_some_and(|clause| {
                    if clause_needs_field_load(clause, file, scratch) == Presence::Present {
                        project_present_fields(file, scratch);
                    }
                    eval_shape_clause_loaded(clause, file, scratch) == ClauseAnswer::Missing
                })
            });
        let excluded = if shape_excluded
            || plan.word_clauses.iter().any(|&cid| {
                clause_table.word_clauses.get(cid.0).is_some_and(|clause| {
                    word_clause_missing(clause, file, scratch) == ClauseAnswer::Missing
                })
            }) {
            Presence::Present
        } else {
            Presence::Absent
        };
        let _survived = record_binding_verdict(
            binding,
            plan,
            excluded,
            file.parse(),
            &partials,
            scratch,
            verdict,
        );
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

    /// Evaluates one shape clause, entering `screen.contents.populate` if field projection runs.
    fn shape_clause_missing<F>(
        &self,
        clause: &BoundShapeClause,
        file: &F,
        scratch: &mut ScreenScratch,
    ) -> ClauseAnswer
    where
        F: ScreenFile,
    {
        if clause_needs_field_load(clause, file, scratch) == Presence::Present {
            let pop_start = self.instruments.enter(ScreenPoint::ContentsPopulate.into());
            project_present_fields(file, scratch);
            self.instruments.leave(pop_start, &[]);
        }
        eval_shape_clause_loaded(clause, file, scratch)
    }

    /// Executes the instrumented contents pass over `bindings`, returning the count left `Run`.
    fn run_contents_pass<F>(
        &self,
        screens: &Screens,
        bindings: &[BindingNumber],
        file: &F,
        scratch: &mut ScreenScratch,
        verdicts: &mut [Verdict],
    ) -> Count
    where
        F: ScreenFile,
    {
        let clause_table = &screens.clauses;
        reset_contents_scratch(clause_table, scratch);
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
                        self.shape_clause_missing(clause, file, scratch) == ClauseAnswer::Missing
                    })
                });
            let excluded = if shape_excluded
                || plan.word_clauses.iter().any(|&cid| {
                    clause_table.word_clauses.get(cid.0).is_some_and(|clause| {
                        word_clause_missing(clause, file, scratch) == ClauseAnswer::Missing
                    })
                }) {
                Presence::Present
            } else {
                Presence::Absent
            };
            if record_binding_verdict(
                binding,
                plan,
                excluded,
                file.parse(),
                &partials,
                scratch,
                verdict,
            ) == Presence::Present
            {
                survivors = survivors.saturating_add(1_usize);
            }
        }
        Count::from(survivors)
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
        let start = self.instruments.enter(ScreenPoint::ScreenContents.into());
        let surviving = self.run_contents_pass(screens, bindings, file, scratch, verdicts);
        for verdict in verdicts.iter().take(bindings.len()) {
            let outcome = match verdict {
                Verdict::Skip => ScreenOutcome::Skip,
                Verdict::Run
                | Verdict::Absent
                | Verdict::ExactCandidate
                | Verdict::DeferredEmpty => ScreenOutcome::Run,
            };
            self.instruments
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
        self.instruments.leave(start, &counts);
    }
}
