//! Requirement extraction, per-program requirement caching, and clause binding.

use super::constants::{FIELD_PREFIX, KIND_PREFIX};
use super::types::{
    BoundShapeClause, BoundWordClause, ClauseId, ClauseList, ClauseSpelling, RawClause,
    RuleRequirements, UnsatisfiableFlag,
};
use crate::screen::concepts::compile::types::{FactAvailability, TargetOffer};
use crate::screen::concepts::exact::service::{ColumnProvenance, trace_column_provenance};
use crate::screen::types::{
    Availability, ProgramRequirementSlot, ScreenLanguage, ScreenRequirements, ScreenTarget,
    TargetCacheKey,
};
use rustc_hash::{FxHashMap, FxHashSet};
use ryo_language::{SourceWords, WordForm};
use ryo_operators::{BoundSource, Function, Gate, PlanNodeId, PreparedProgram, RuleOrdinal};
use ryo_programs::Programs;
use ryo_relations::{CatalogService, Relation};
use ryo_symbols::{Intern, Lookup, TextBytes, TextId};
use ryo_table::NameText;
use ryo_tree::{FieldCode, KindBits, KindsPresent, Presence};
use std::collections::BTreeSet;
use std::sync::{Arc, PoisonError};

/// Result of retrieving or computing cached requirements for one `(rule, target)`.
#[derive(Clone, Debug)]
pub(crate) struct CachedRequirementLookup {
    /// Cached unbound prerequisites.
    pub requirements: Arc<RuleRequirements>,
    /// Whether this call inserted a newly computed entry (counted in `requirement_programs`).
    pub inserted: InsertionState,
}

/// Whether a cache lookup performed a fresh insertion.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum InsertionState {
    /// Newly computed and inserted.
    Inserted,
    /// Reused an already cached entry.
    Reused,
}

/// Looks up or computes file requirements for `rule` under `target` using a per-program lock.
pub(crate) fn cached_rule_requirements(
    cache: &ScreenRequirements,
    programs: &Programs,
    rule: RuleOrdinal,
    target: ScreenTarget<'_>,
) -> CachedRequirementLookup {
    let slot = {
        let mut guard = cache
            .as_ref()
            .programs
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        Arc::clone(
            guard
                .entry(rule)
                .or_insert_with(|| Arc::new(ProgramRequirementSlot::default())),
        )
    };
    let target_key = match target {
        ScreenTarget::Claimed(lang) => TargetCacheKey::Claimed(lang.language),
        ScreenTarget::Unclaimed => TargetCacheKey::Unclaimed,
    };
    let mut target_guard = slot
        .by_target
        .lock()
        .unwrap_or_else(PoisonError::into_inner);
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
    let plan = ryo_programs::program_plan(programs, rule);
    let symbols = ryo_programs::symbols(programs);
    let emit = ryo_programs::program_emit(programs, rule);
    let root_node = PlanNodeId::from(u32::try_from(usize::from(emit.step)).unwrap_or(0_u32));
    let offers = language_offers(language);
    let raw_list = collect_word_clauses(
        plan,
        root_node,
        symbols,
        &offers,
        &mut FxHashMap::default(),
        &mut FxHashSet::default(),
    );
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

/// Builds an offer map from `language.relations` for provenance checks.
fn language_offers(language: &ScreenLanguage<'_>) -> FxHashMap<Relation, TargetOffer> {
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

/// Returns true when `bytes` contains no glob metacharacters.
fn is_wildcard_free(bytes: &[u8]) -> bool {
    !bytes
        .iter()
        .any(|&byte| matches!(byte, b'*' | b'?' | b'[' | b']' | b'{' | b'}' | b'\\'))
}

/// Walks a rule's own prepared graph to derive conjunctive/disjunctive literal word clauses.
pub(crate) fn collect_word_clauses(
    plan: &PreparedProgram,
    node: PlanNodeId,
    symbols: &impl Lookup,
    offers: &FxHashMap<Relation, TargetOffer>,
    memo: &mut FxHashMap<PlanNodeId, ClauseList>,
    active: &mut FxHashSet<PlanNodeId>,
) -> ClauseList {
    if let Some(cached) = memo.get(&node) {
        return cached.clone();
    }
    if !active.insert(node) {
        return ClauseList::default();
    }
    let sources = ryo_operators::prepare::service::sources(plan, node);
    let summary = ryo_operators::prepare::service::summary(plan, node);
    let mut out = match &summary.gate {
        Gate::Always => ClauseList::default(),
        Gate::AllOf(required) => {
            let mut acc = ClauseList::default();
            for &input_num in &required.0 {
                if let Some(BoundSource::Node(upstream)) = sources.get(usize::from(input_num)) {
                    let sub = collect_word_clauses(plan, *upstream, symbols, offers, memo, active);
                    acc.include(&sub);
                }
            }
            acc
        }
        Gate::AnyOf(branches) => {
            let mut iter = branches.0.iter();
            let Some(&first_num) = iter.next() else {
                let _removed = active.remove(&node);
                let _old = memo.insert(node, ClauseList::default());
                return ClauseList::default();
            };
            let mut acc = match sources.get(usize::from(first_num)) {
                Some(BoundSource::Node(upstream)) => {
                    collect_word_clauses(plan, *upstream, symbols, offers, memo, active)
                }
                Some(
                    BoundSource::Tree { .. } | BoundSource::Catalog { .. } | BoundSource::Other,
                )
                | None => ClauseList::default(),
            };
            for &branch_num in iter {
                let sub = match sources.get(usize::from(branch_num)) {
                    Some(BoundSource::Node(upstream)) => {
                        collect_word_clauses(plan, *upstream, symbols, offers, memo, active)
                    }
                    Some(
                        BoundSource::Tree { .. } | BoundSource::Catalog { .. } | BoundSource::Other,
                    )
                    | None => ClauseList::default(),
                };
                acc = acc.either(&sub);
            }
            acc
        }
    };
    for test in &summary.tests {
        if test.function != Function::GlobAny
            || test.literals.is_empty()
            || trace_column_provenance(plan, node, test.input, test.column, offers, &CatalogService)
                != ColumnProvenance::SourceText
        {
            continue;
        }
        let mut alts = BTreeSet::new();
        let mut all_plain = true;
        for &word_id in &test.literals {
            let bytes: &[u8] = symbols.text(word_id).into();
            if let Ok(spelling) = core::str::from_utf8(bytes)
                && !spelling.is_empty()
                && is_wildcard_free(bytes)
            {
                let _inserted = alts.insert(ClauseSpelling(Box::from(spelling)));
            } else {
                all_plain = false;
                break;
            }
        }
        if all_plain && !alts.is_empty() {
            out.include(&ClauseList::singleton(RawClause(Arc::new(alts))));
        }
    }
    let _removed = active.remove(&node);
    let _old = memo.insert(node, out.clone());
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
