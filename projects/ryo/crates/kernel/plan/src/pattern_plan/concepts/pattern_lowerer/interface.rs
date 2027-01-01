//! Structural pattern clause finalization, key inference, and scan-bounds validation contract.

use crate::pattern_plan::types::{MatchClause, PatternFault, SlotNames, StructuralMatch};
use ryo_relations::description::types::{KindVocabulary, MultiValuedFields};
use ryo_relations::table::types::Count;

/// Stateless compiler contract optimizing and validating vocabulary-bound structural clauses.
pub trait PatternLowererServicePort: Send + Sync {
    /// Validate descendant and sibling scan bounds over a lowered `StructuralMatch`.
    ///
    /// # Errors
    ///
    /// Refuses Cartesian products, nested range siblings, and unbounded ancestor scans.
    fn check_descendant_scans(
        &self,
        root: &StructuralMatch,
        vocabulary: &KindVocabulary,
        multi_valued_fields: MultiValuedFields,
    ) -> Result<(), PatternFault>;

    /// Optimize (`specialize_op_tags`, `invert_root`, `infer_keys_with_metrics`) and validate
    /// (`check_clause_guards`, `check_clause_scans`) a pre-bound `MatchClause`.
    ///
    /// # Errors
    ///
    /// Refuses empty node/element roots, invalid regex or `or` guards, and unbounded or Cartesian scans.
    fn finalize_clause(
        &self,
        clause: MatchClause,
        names: SlotNames,
        vocabulary: &KindVocabulary,
        node_count: Count,
        multi_valued_fields: MultiValuedFields,
    ) -> Result<MatchClause, PatternFault>;

    /// Optimize and validate a pre-bound `MatchClause` while keeping `pinned_slots` materialized.
    ///
    /// # Errors
    ///
    /// Refuses empty node/element roots, invalid regex or `or` guards, and unbounded or Cartesian scans.
    fn finalize_clause_with_pinned(
        &self,
        clause: MatchClause,
        names: SlotNames,
        vocabulary: &KindVocabulary,
        node_count: Count,
        multi_valued_fields: MultiValuedFields,
        pinned_slots: &[Count],
    ) -> Result<MatchClause, PatternFault>;
}
