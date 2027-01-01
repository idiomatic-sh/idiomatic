//! Profiled `PatternLowerServicePort` delegating to the internal `PatternLowererServicePort`.

use super::interface::PatternLowerServicePort;
use crate::pattern_plan::concepts::pattern_lowerer::interface::PatternLowererServicePort;
use crate::pattern_plan::types::{MatchClause, PatternFault, SlotNames, StructuralMatch};
use instrumentation::{Instruments, PointName};
use ryo_relations::description::types::{KindVocabulary, MultiValuedFields};
use ryo_relations::table::types::Count;

/// Profiled facade implementing `PatternLowerServicePort`.
pub(super) struct PatternLowerService<L, I> {
    /// Internal structural pattern lowerer port.
    lowerer: L,
    /// Measurement kit recording top-level lowering calls.
    instruments: I,
}

impl<L, I> PatternLowerService<L, I>
where
    L: PatternLowererServicePort,
    I: Instruments,
{
    /// Bind the injected internal lowerer and instrumentation kit.
    pub(super) const fn new(lowerer: L, instruments: I) -> Self {
        Self {
            lowerer,
            instruments,
        }
    }
}

impl<L, I> PatternLowerServicePort for PatternLowerService<L, I>
where
    L: PatternLowererServicePort,
    I: Instruments,
{
    fn check_descendant_scans(
        &self,
        root: &StructuralMatch,
        vocabulary: &KindVocabulary,
        multi_valued_fields: MultiValuedFields,
    ) -> Result<(), PatternFault> {
        self.instruments
            .measure(PointName::from(module_path!()), || {
                self.lowerer
                    .check_descendant_scans(root, vocabulary, multi_valued_fields)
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
                self.lowerer.finalize_clause(
                    clause,
                    names,
                    vocabulary,
                    node_count,
                    multi_valued_fields,
                )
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
                self.lowerer.finalize_clause_with_pinned(
                    clause,
                    names,
                    vocabulary,
                    node_count,
                    multi_valued_fields,
                    pinned_slots,
                )
            })
    }
}
