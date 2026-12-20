//! Bind content clauses before files run.

use crate::screen::concepts::clauses::constants::{FIELD_PREFIX, KIND_PREFIX};
use crate::screen::concepts::compile::types::{ScreenDomain, WitnessProgram};

use crate::screen::concepts::clauses::types::{
    BindingClausePlan, BoundShapeClause, BoundWordClause, ClauseId, ClauseTable, CutStatus,
    DerivedRequirements, EarlyRetireEligibility, PreparedClauses, RawClause, WordClauseKey,
    WordClauseOrigin,
};

use crate::screen::types::{ScreenPoint, ScreenTarget};
use instrumentation::Instruments;
use rustc_hash::FxHashMap;
use ryo_plan::lower::types::BindingNumber;
use ryo_plan::partition::types::RuleCut;
use ryo_programs::bind::types::BoundCutView;
use ryo_programs::bind::types::BoundPrograms;
use ryo_programs::bind::types::BoundReadsView;
use ryo_programs::bind::types::TreeNeed;
use ryo_relations::catalog::types::Relation;
use ryo_symbols::intern::interface::InternServicePort as Intern;
use ryo_symbols::intern::types::Dictionary;
use ryo_symbols::lookup::types::{TextBytes, TextId};
use ryo_table::table::types::NameText;
use ryo_tree::tree_read::types::{FieldCode, KindBits, KindsPresent, Presence};

use super::interface::ClauseBindingServicePort;
use crate::screen::concepts::clauses::types::BoundShapeClauses;
use crate::screen::concepts::clauses::types::BoundWordClauses;
use crate::screen::concepts::clauses::types::ShapeClauseDedup;
use crate::screen::concepts::clauses::types::WordClauseDedup;
/// Bound dictionary operations.
pub(super) struct ClauseBindingService<D, I> {
    /// Recorder for atom binding.
    instruments: I,
    /// Worker vocabulary shared with the compiler.
    dictionaries: D,
}
impl<D: Intern, I: Instruments> ClauseBindingService<D, I> {
    /// Bind the caller's dictionary.
    pub(super) fn new(dictionaries: D, instruments: I) -> Self {
        Self {
            instruments,
            dictionaries,
        }
    }
}
impl<D: Intern, I: Instruments> ClauseBindingServicePort for ClauseBindingService<D, I> {
    fn intern(&self, words: &mut Dictionary, text: TextBytes<'_>) -> TextId {
        self.dictionaries.intern(words, text)
    }
    /// Deduplicates and packs one unbound shape clause into a `KindsPresent` bitmap and field list.
    fn intern_shape_clause(
        &self,
        raw: &RawClause,
        kinds_vocab: &[NameText<'static>],
        fields_vocab: &[NameText<'static>],
        out: &mut BoundShapeClauses,
        dedup: &mut ShapeClauseDedup,
    ) -> ClauseId {
        if let Some(&existing) = dedup.0.get(raw) {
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
        let id = ClauseId(out.0.len());
        out.0.push(BoundShapeClause {
            id,
            kinds,
            has_kinds,
            fields: field_codes.into_boxed_slice(),
            has_unknown,
        });
        let _old = dedup.0.insert(raw.clone(), id);
        id
    }

    /// Deduplicates and interns one unbound word clause into owner-dictionary `TextId`s.
    fn intern_word_clause(
        &self,
        raw: &RawClause,
        origin: WordClauseOrigin,
        words: &mut Dictionary,
        out: &mut BoundWordClauses,
        dedup: &mut WordClauseDedup,
    ) -> ClauseId {
        let key = WordClauseKey {
            raw: raw.clone(),
            origin,
        };
        if let Some(&existing) = dedup.0.get(&key) {
            return existing;
        }
        let mut ids = Vec::with_capacity(raw.0.len());
        for spelling in raw.0.iter() {
            let id: TextId = self.intern(words, TextBytes::from(spelling.0.as_bytes()));
            ids.push(id);
        }
        let id = ClauseId(out.0.len());
        out.0.push(BoundWordClause {
            id,
            words: ids.into_boxed_slice(),
            has_unknown: Presence::Absent,
            origin,
        });
        let _old = dedup.0.insert(key, id);
        id
    }

    /// Interns derived shape and word clause atoms into a shared [`ClauseTable`] before dictionary freeze.
    fn bind_clause_atoms(
        &self,
        derived: &DerivedRequirements,
        bound: &BoundPrograms,
        target: ScreenTarget<'_>,
        words: &mut Dictionary,
        program: &WitnessProgram,
    ) -> PreparedClauses {
        let start = self.instruments.enter(ScreenPoint::PrepareBindAtoms.into());
        let mut table = ClauseTable::default();
        let (mut shape_dedup, mut word_dedup) =
            (ShapeClauseDedup::default(), WordClauseDedup::default());
        let mut extra_tree_needs: FxHashMap<BindingNumber, Vec<TreeNeed>> = FxHashMap::default();
        let (kinds_vocab, fields_vocab) = match target {
            ScreenTarget::Claimed(lang) => (lang.kinds, lang.fields),
            ScreenTarget::Unclaimed => (&[][..], &[][..]),
        };
        for entry in &derived.entries {
            let Ok(reads) = BoundReadsView::from((bound, entry.binding)).0 else {
                continue;
            };
            let mut shape_ids = Vec::with_capacity(entry.requirements.shape.items.len());
            let mut needs_fields = false;
            for raw_shape in &entry.requirements.shape.items {
                let cid = self.intern_shape_clause(
                    raw_shape,
                    kinds_vocab,
                    fields_vocab,
                    &mut table.shape_clauses,
                    &mut shape_dedup,
                );
                if table
                    .shape_clauses
                    .0
                    .get(cid.0)
                    .is_some_and(|clause| !clause.fields.is_empty())
                {
                    needs_fields = true;
                }
                shape_ids.push(cid);
            }
            let mut word_ids = Vec::with_capacity(entry.requirements.words.items.len());
            for raw_word in &entry.requirements.words.items {
                word_ids.push(self.intern_word_clause(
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
            let cut = match BoundCutView::from((bound, entry.binding)).0 {
                Ok(RuleCut::FileLocal) => CutStatus::FileLocal,
                Ok(RuleCut::ProjectOnly | RuleCut::Split(_)) | Err(_) => CutStatus::Cut,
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
            let filled_reads: Box<[Relation]> =
                reads.filled.iter().map(|item| item.relation).collect();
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
        for domain in &program.domains {
            if let ScreenDomain::Text(spelling) = domain {
                let _id = self.intern(words, TextBytes::from(spelling.0.as_bytes()));
            }
        }
        self.instruments.leave(start, &[]);
        PreparedClauses {
            table,
            extra_tree_needs,
            insertions: derived.insertions,
        }
    }
}
