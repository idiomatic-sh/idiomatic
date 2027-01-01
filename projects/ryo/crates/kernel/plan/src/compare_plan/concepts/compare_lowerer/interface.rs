//! Internal service port for Stage-1/Stage-2 admissibility, glob lowering, and equi-join key classification.

use super::super::super::errors::ComparePlanError;
use super::super::super::types::{CompareClause, CompareExpr, ScalarEquiDir};
use super::types::PatternValidationCache;
use crate::pattern_plan::types::MatchClause;
use ryo_relations::description::types::{ProviderCapabilities, WordText};
use ryo_relations::table::types::Count;

/// Stateless admissibility, glob-translation, and join-classification contract for Stage-1/Stage-2 plans.
pub trait CompareLowererServicePort: Send + Sync {
    /// Classify whether two scalar expressions form a non-constant equi-join key between `joined` and `next_binding`.
    fn classify_scalar_equi_pair(
        &self,
        left: &CompareExpr,
        right: &CompareExpr,
        joined: &[Count],
        next_binding: Count,
    ) -> ScalarEquiDir;

    /// Convert a wildcard glob pattern (`*`, `**`, `?`, `{a,b}`) into an anchored regex source.
    fn glob_to_regex_source(&self, glob: &WordText) -> WordText;

    /// Validate regexes, provider capabilities, and physical dispatch admissibility on one `MatchClause`.
    ///
    /// # Errors
    /// Refuses invalid regex/glob patterns, unsupported provider properties, or unindexable clauses.
    fn admit_match_clause(
        &self,
        clause: &MatchClause,
        capabilities: ProviderCapabilities,
    ) -> Result<(), ComparePlanError>;

    /// Validate regexes, provider capabilities, and physical dispatch admissibility on one `MatchClause`,
    /// reusing `cache` across clauses in the same compile pass to avoid recompiling identical valid patterns.
    ///
    /// # Errors
    /// Refuses invalid regex/glob patterns, unsupported provider properties, or unindexable clauses.
    fn admit_match_clause_cached(
        &self,
        clause: &MatchClause,
        capabilities: ProviderCapabilities,
        cache: &mut PatternValidationCache,
    ) -> Result<(), ComparePlanError>;

    /// Validate Stage-2 regex/glob literals and join hypergraph connectivity on one `CompareClause`.
    ///
    /// # Errors
    /// Refuses invalid regex/glob patterns, unbounded non-equi joins, constant-key Cartesian joins, or empty bindings.
    fn admit_compare_clause(&self, clause: &CompareClause) -> Result<(), ComparePlanError>;

    /// Validate Stage-2 regex/glob literals and join hypergraph connectivity on one `CompareClause`,
    /// reusing `cache` across clauses in the same compile pass to avoid recompiling identical valid patterns.
    ///
    /// # Errors
    /// Refuses invalid regex/glob patterns, unbounded non-equi joins, constant-key Cartesian joins, or empty bindings.
    fn admit_compare_clause_cached(
        &self,
        clause: &CompareClause,
        cache: &mut PatternValidationCache,
    ) -> Result<(), ComparePlanError>;
}
