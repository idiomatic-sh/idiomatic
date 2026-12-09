//! Requirement extraction, per-program requirement caching, and clause binding.

use super::constants::{FIELD_PREFIX, KIND_PREFIX};
use super::types::{
    BindingClausePlan, BoundShapeClause, BoundWordClause, ClauseBinding, ClauseId, ClauseList,
    ClauseSpelling, ClauseTable, CutStatus, EarlyRetireEligibility, RawClause, RuleRequirements,
    UnsatisfiableFlag,
};
use crate::screen::types::{
    ProgramRequirementSlot, ScreenRequirements, ScreenTarget, TargetCacheKey,
};
use rustc_hash::{FxHashMap, FxHashSet};
use ryo_language::{SourceWords, WordForm};
use ryo_operators::{Gate, PlanNodeId, PreparedProgram, RuleOrdinal};
use ryo_plan::{BindingNumber, RuleCut};
use ryo_programs::{BoundPrograms, Programs, TreeNeed};
use ryo_relations::Relation;
use ryo_symbols::{Intern, Lookup, TextBytes, TextId};
use ryo_table::{Count, NameText};
use ryo_tree::{FieldCode, KindBits, KindsPresent, Presence};
use std::collections::BTreeSet;
use std::sync::Arc;

/// Result of retrieving or computing cached requirements for one `(rule, target)`.
#[derive(Clone, Debug)]
struct CachedRequirementLookup {
    /// Cached unbound prerequisites.
    requirements: Arc<RuleRequirements>,
    /// Whether this call inserted a newly computed entry (counted in `requirement_programs`).
    inserted: InsertionState,
}

/// Whether a cache lookup performed a fresh insertion.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum InsertionState {
    /// Newly computed and inserted.
    Inserted,
    /// Reused an already cached entry.
    Reused,
}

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

/// Looks up or computes file requirements for `rule` under `target` using a per-program lock.
fn cached_rule_requirements(
    cache: &ScreenRequirements,
    programs: &Programs,
    rule: RuleOrdinal,
    target: ScreenTarget<'_>,
) -> CachedRequirementLookup {
    let slot = match cache.as_ref().programs.lock() {
        Ok(mut guard) => Arc::clone(
            guard
                .entry(rule)
                .or_insert_with(|| Arc::new(ProgramRequirementSlot::default())),
        ),
        Err(poisoned) => {
            let mut guard = poisoned.into_inner();
            Arc::clone(
                guard
                    .entry(rule)
                    .or_insert_with(|| Arc::new(ProgramRequirementSlot::default())),
            )
        }
    };
    let target_key = match target {
        ScreenTarget::Claimed(lang) => TargetCacheKey::Claimed(lang.language),
        ScreenTarget::Unclaimed => TargetCacheKey::Unclaimed,
    };
    let mut target_guard = match slot.by_target.lock() {
        Ok(guard) => guard,
        Err(poisoned) => poisoned.into_inner(),
    };
    if let Some(existing) = target_guard.get(&target_key) {
        return CachedRequirementLookup {
            requirements: Arc::clone(existing),
            inserted: InsertionState::Reused,
        };
    }
    let computed = Arc::new(derive_rule_requirements(programs, rule, target));
    let _old = target_guard.insert(target_key, Arc::clone(&computed));
    CachedRequirementLookup {
        requirements: computed,
        inserted: InsertionState::Inserted,
    }
}

/// Derives conservative unbound content clauses for one loaded rule against `target`.
fn derive_rule_requirements(
    programs: &Programs,
    rule: RuleOrdinal,
    target: ScreenTarget<'_>,
) -> RuleRequirements {
    let ScreenTarget::Claimed(language) = target else {
        return RuleRequirements::default();
    };
    let plan = ryo_programs::load::service::plan(programs, rule);
    let symbols = ryo_programs::load::service::symbols(programs);
    let emit = ryo_programs::load::service::emit(programs, rule);
    let root_node = PlanNodeId::from(u32::try_from(usize::from(emit.step)).unwrap_or(0_u32));
    let raw_list = collect_word_clauses(plan, root_node, symbols, &mut FxHashSet::default());
    if raw_list.items.is_empty() {
        return RuleRequirements::default();
    }
    let mut kept_words = ClauseList::default();
    if let SourceWords::Declared { identifier, .. } = language.words {
        let all_spellings: Vec<ClauseSpelling> = raw_list
            .items
            .iter()
            .flat_map(|clause| clause.0.iter().cloned())
            .collect();
        let candidates: Vec<NameText<'_>> = all_spellings
            .iter()
            .map(|word| NameText::from(word.0.as_ref()))
            .collect();
        let mut forms = vec![WordForm::NotIdentifier; candidates.len()];
        identifier.classify(&candidates, &mut forms);
        let allowed: FxHashSet<ClauseSpelling> = all_spellings
            .into_iter()
            .zip(forms)
            .filter_map(|(word, form)| (form == WordForm::Identifier).then_some(word))
            .collect();
        for clause in raw_list.items {
            if clause.0.iter().all(|word| allowed.contains(word)) {
                kept_words.push_clause(clause);
            }
        }
    }
    RuleRequirements {
        unsatisfiable: UnsatisfiableFlag::Satisfiable,
        shape: ClauseList::default(),
        words: kept_words,
    }
}

/// Walks a rule's own prepared graph to derive conjunctive/disjunctive literal word clauses.
fn collect_word_clauses(
    plan: &PreparedProgram,
    node: PlanNodeId,
    symbols: &impl Lookup,
    visited: &mut FxHashSet<PlanNodeId>,
) -> ClauseList {
    if !visited.insert(node) {
        return ClauseList::default();
    }
    let inputs = ryo_operators::prepare::service::inputs(plan, node);
    let summary = ryo_operators::prepare::service::summary(plan, node);
    let mut out = match &summary.gate {
        Gate::Always => ClauseList::default(),
        Gate::AllOf(_) => {
            let mut acc = ClauseList::default();
            for &upstream in inputs {
                let sub = collect_word_clauses(plan, upstream, symbols, visited);
                acc.include(&sub);
            }
            acc
        }
        Gate::AnyOf(_) => {
            let mut iter = inputs.iter();
            let Some(&first) = iter.next() else {
                return ClauseList::default();
            };
            let mut acc = collect_word_clauses(plan, first, symbols, visited);
            for &branch in iter {
                let sub = collect_word_clauses(plan, branch, symbols, visited);
                acc = acc.either(&sub);
            }
            acc
        }
    };
    for test in &summary.tests {
        if test.literals.len() == 1_usize
            && let Some(&word_id) = test.literals.first()
        {
            let bytes: &[u8] = symbols.text(word_id).into();
            if let Ok(spelling) = core::str::from_utf8(bytes)
                && !spelling.is_empty()
            {
                let clause = RawClause(Arc::new(BTreeSet::from([ClauseSpelling(Box::from(
                    spelling,
                ))])));
                out.include(&ClauseList::singleton(clause));
            }
        }
    }
    out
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
    words: &mut impl Intern,
    out: &mut Vec<BoundWordClause>,
    dedup: &mut FxHashMap<RawClause, ClauseId>,
) -> ClauseId {
    if let Some(&existing) = dedup.get(raw) {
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
    });
    let _old = dedup.insert(raw.clone(), id);
    id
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
    let mut shape_dedup = FxHashMap::default();
    let mut word_dedup = FxHashMap::default();
    let mut extra_tree_needs: FxHashMap<BindingNumber, Vec<TreeNeed>> = FxHashMap::default();
    let mut insertions = 0_usize;
    let (kinds_vocab, fields_vocab) = match target {
        ScreenTarget::Claimed(lang) => (lang.kinds, lang.fields),
        ScreenTarget::Unclaimed => (&[][..], &[][..]),
    };

    for entry in admitted {
        let Ok(reads) = ryo_programs::bind::service::reads(bound, entry.binding) else {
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
            let cid = intern_word_clause(raw_word, words, &mut table.word_clauses, &mut word_dedup);
            word_ids.push(cid);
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
        let cut = match ryo_programs::bind::service::cut(bound, entry.binding) {
            RuleCut::FileLocal => CutStatus::FileLocal,
            RuleCut::ProjectOnly | RuleCut::Split(_) => CutStatus::Cut,
        };
        let early_retire = if cut == CutStatus::FileLocal
            && reads.filled.is_empty()
            && reads.declared.is_empty()
            && reads.hosted.is_empty()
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
            },
        );
    }

    PreparedClauses {
        table,
        extra_tree_needs,
        insertions: Count::from(insertions),
    }
}
