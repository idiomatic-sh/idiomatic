//! Profiled structural pattern clause finalization, key inference, and scan-bounds service.

use super::interface::PatternLowererServicePort;
#[cfg(test)]
use crate::pattern_plan::concepts::lowerer_invert::types::GrammarIndexNeed;
use crate::pattern_plan::types::{MatchClause, PatternFault, SlotNames, StructuralMatch};
use instrumentation::{Instruments, PointName};
#[cfg(test)]
use rustc_hash::FxHashSet;
#[cfg(test)]
use ryo_relations::description::types::KindBits;
use ryo_relations::description::types::{KindVocabulary, MultiValuedFields};
use ryo_relations::table::types::Count;

mod guards;
mod invert;
mod invert_audit;
mod invert_facts;
mod invert_selectivity;
mod keys;
mod keys_cache;
mod keys_descendant;
mod keys_engine;
mod keys_match;
mod keys_summary;
mod op_tags;
mod promote;
mod scans;
mod scans_frame;
mod shape;

/// Measured implementation of `PatternLowererServicePort`.
pub(super) struct PatternLowererService<I> {
    /// Exclusive measurement kit injected at construction.
    instruments: I,
}

impl<I: Instruments> PatternLowererService<I> {
    /// Bind caller instrumentation into the structural pattern lowerer service.
    pub(super) const fn new(instruments: I) -> Self {
        Self { instruments }
    }
}

impl<I: Instruments> PatternLowererServicePort for PatternLowererService<I> {
    fn check_descendant_scans(
        &self,
        root: &StructuralMatch,
        vocabulary: &KindVocabulary,
        multi_valued_fields: MultiValuedFields,
    ) -> Result<(), PatternFault> {
        self.instruments
            .measure(PointName::from(module_path!()), || {
                scans::check_descendant_scans(root, vocabulary, multi_valued_fields)
            })
    }

    fn finalize_clause(
        &self,
        clause: MatchClause,
        names: SlotNames,
        vocabulary: &KindVocabulary,
        node_count: Count,
        multi_valued_fields: MultiValuedFields,
    ) -> Result<MatchClause, PatternFault> {
        self.instruments
            .measure(PointName::from(module_path!()), || {
                shape::finalize_clause(clause, names.0, vocabulary, node_count, multi_valued_fields)
            })
    }

    fn finalize_clause_with_pinned(
        &self,
        clause: MatchClause,
        names: SlotNames,
        vocabulary: &KindVocabulary,
        node_count: Count,
        multi_valued_fields: MultiValuedFields,
        pinned_slots: &[Count],
    ) -> Result<MatchClause, PatternFault> {
        self.instruments
            .measure(PointName::from(module_path!()), || {
                shape::finalize_clause_with_pinned(
                    clause,
                    names.0,
                    vocabulary,
                    node_count,
                    multi_valued_fields,
                    pinned_slots,
                )
            })
    }
}

#[cfg(test)]
pub(super) fn invert_facts_root_kinds_for_test(
    vocabulary: &KindVocabulary,
    node_count: Count,
) -> FxHashSet<KindBits> {
    invert_facts::build_vocab_index(vocabulary, node_count, GrammarIndexNeed::None).root_kinds
}
