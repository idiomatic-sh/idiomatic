//! Bind content clauses before files run.

use crate::screen::concepts::clauses::constants::{FIELD_PREFIX, KIND_PREFIX};
use crate::screen::concepts::compile::types::{ScreenDomain, WitnessProgram};

use crate::screen::concepts::clauses::types::{
    BindingClausePlan, BoundShapeClause, BoundWordClause, ClauseId, ClauseInternCtx, ClauseTable,
    CrossingClausePlan, CutStatus, DerivedBindingRequirements, DerivedRequirements,
    EarlyRetireEligibility, InternedBindingPlan, InternedClauseLists, PreparedClauses, RawClause,
    RuleRequirements, UnsatisfiableFlag, WordClauseKey, WordClauseOrigin,
};

use crate::screen::types::{ScreenPoint, ScreenTarget};
use instrumentation::Instruments;
use rustc_hash::FxHashMap;
use ryo_plan::lower::types::BindingNumber;
use ryo_plan::partition::types::RuleCut;
use ryo_programs::bind::types::BoundCutView;
use ryo_programs::bind::types::BoundPrograms;
use ryo_programs::bind::types::BoundReadsView;
use ryo_programs::bind::types::RuleReads;
use ryo_programs::bind::types::TreeNeed;
use ryo_symbols::intern::interface::InternServicePort as Intern;
use ryo_symbols::intern::types::Dictionary;
use ryo_symbols::lookup::types::{TextBytes, TextId};
use ryo_table::table::types::NameText;
use ryo_tree::tree_read::types::{FieldCode, KindBits, KindsPresent, Presence};

use super::interface::ClauseBindingServicePort;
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

    /// Interns one [`RuleRequirements`] record's shape and word clauses into `ctx.table`.
    fn intern_requirement_clauses(
        &self,
        req: &RuleRequirements,
        ctx: &mut ClauseInternCtx<'_>,
    ) -> InternedClauseLists {
        let mut shape_ids = Vec::with_capacity(req.shape.items.len());
        let mut needs_fields = Presence::Absent;
        for raw_shape in &req.shape.items {
            let cid = self.intern_shape_clause(
                raw_shape,
                ctx.kinds_vocab,
                ctx.fields_vocab,
                &mut ctx.table.shape_clauses,
                ctx.shape_dedup,
            );
            if ctx
                .table
                .shape_clauses
                .get(cid.0)
                .is_some_and(|clause| !clause.fields.is_empty())
            {
                needs_fields = Presence::Present;
            }
            shape_ids.push(cid);
        }
        let mut word_ids = Vec::with_capacity(req.words.items.len());
        for raw_word in &req.words.items {
            word_ids.push(self.intern_word_clause(
                raw_word,
                req.word_origin,
                ctx.words,
                &mut ctx.table.word_clauses,
                ctx.word_dedup,
            ));
        }
        InternedClauseLists {
            shape_ids: shape_ids.into_boxed_slice(),
            word_ids: word_ids.into_boxed_slice(),
            needs_fields,
        }
    }

    /// Builds a [`BindingClausePlan`] and optional extra `TreeNeed`s for one admitted binding.
    fn intern_binding_plan(
        &self,
        entry: &DerivedBindingRequirements,
        cut: CutStatus,
        reads: &RuleReads,
        ctx: &mut ClauseInternCtx<'_>,
    ) -> InternedBindingPlan {
        let mut unsatisfiable = UnsatisfiableFlag::Satisfiable;
        let mut shape_clauses: Box<[ClauseId]> = Box::default();
        let mut word_clauses: Box<[ClauseId]> = Box::default();
        let mut crossings: Box<[CrossingClausePlan]> = Box::default();
        let (mut needs_fields, mut needs_words) = (false, false);
        match cut {
            CutStatus::FileLocal => {
                let lists = self.intern_requirement_clauses(&entry.requirements, ctx);
                unsatisfiable = entry.requirements.unsatisfiable;
                needs_fields = lists.needs_fields == Presence::Present;
                needs_words = !lists.word_ids.is_empty();
                shape_clauses = lists.shape_ids;
                word_clauses = lists.word_ids;
            }
            CutStatus::Split => {
                let mut bound_crossings = Vec::with_capacity(entry.crossing_requirements.len());
                for crossing_req in &entry.crossing_requirements {
                    let lists = self.intern_requirement_clauses(crossing_req, ctx);
                    needs_fields |= lists.needs_fields == Presence::Present;
                    needs_words |= !lists.word_ids.is_empty();
                    bound_crossings.push(CrossingClausePlan {
                        unsatisfiable: crossing_req.unsatisfiable,
                        shape_clauses: lists.shape_ids,
                        word_clauses: lists.word_ids,
                    });
                }
                crossings = bound_crossings.into_boxed_slice();
            }
            CutStatus::ProjectOnly => {}
        }
        let mut extra = Vec::new();
        if needs_fields {
            extra.push(TreeNeed::Fields);
        }
        if needs_words {
            extra.push(TreeNeed::Words);
        }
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
        let plan = BindingClausePlan {
            unsatisfiable,
            shape_clauses,
            word_clauses,
            crossings,
            early_retire,
            cut,
            filled_reads: reads.filled.iter().map(|item| item.relation).collect(),
            has_late_reads,
        };
        InternedBindingPlan { plan, extra }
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
    fn intern_word_clause(
        &self,
        raw: &RawClause,
        origin: WordClauseOrigin,
        words: &mut Dictionary,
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
            let id: TextId = self.intern(words, TextBytes::from(spelling.0.as_bytes()));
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
        let (mut shape_dedup, mut word_dedup) = (FxHashMap::default(), FxHashMap::default());
        let mut extra_tree_needs: FxHashMap<BindingNumber, Vec<TreeNeed>> = FxHashMap::default();
        let (kinds_vocab, fields_vocab) = match target {
            ScreenTarget::Claimed(lang) => (lang.kinds, lang.fields),
            ScreenTarget::Unclaimed => (&[][..], &[][..]),
        };
        let mut intern_ctx = ClauseInternCtx {
            kinds_vocab,
            fields_vocab,
            table: &mut table,
            shape_dedup: &mut shape_dedup,
            word_dedup: &mut word_dedup,
            words,
        };
        for entry in &derived.entries {
            let Ok(reads) = BoundReadsView::from((bound, entry.binding)).0 else {
                continue;
            };
            let cut = match BoundCutView::from((bound, entry.binding)).0 {
                Ok(RuleCut::FileLocal) => CutStatus::FileLocal,
                Ok(RuleCut::Split(_)) => CutStatus::Split,
                Ok(RuleCut::ProjectOnly) | Err(_) => CutStatus::ProjectOnly,
            };
            let interned = self.intern_binding_plan(entry, cut, reads, &mut intern_ctx);
            if !interned.extra.is_empty() {
                let _old = extra_tree_needs.insert(entry.binding, interned.extra);
            }
            let _old = intern_ctx
                .table
                .by_binding
                .insert(entry.binding, interned.plan);
        }
        for domain in &program.domains {
            if let ScreenDomain::Text(spelling) = domain {
                let _id = self.intern(intern_ctx.words, TextBytes::from(spelling.0.as_bytes()));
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
