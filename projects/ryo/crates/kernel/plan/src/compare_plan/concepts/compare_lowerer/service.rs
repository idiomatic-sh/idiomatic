//! Profiled admissibility, glob-translation, and join-classification service implementing `CompareLowererServicePort`.

use super::super::super::errors::ComparePlanError;
use super::super::super::types::{CompareClause, CompareExpr, ExtractPlan, ScalarEquiDir};
use super::interface::CompareLowererServicePort;
use super::types::PatternValidationCache;
use crate::pattern_plan::types::MatchClause;
use instrumentation::{Instruments, PointName};
use rustc_hash::{FxBuildHasher, FxHashSet};
use ryo_relations::description::types::{ProviderCapabilities, WordText};
use ryo_relations::table::types::Count;

mod admit;
mod join_canon;
mod join_check;
mod join_fold;
mod regex_check;
mod regex_glob;
mod regex_hir;
mod regex_value;

impl PatternValidationCache {
    /// Create an empty compile-pass pattern validation cache with zero initial heap allocations.
    #[must_use = "pass the validation cache to admit_match_clause_cached or admit_compare_clause_cached"]
    pub fn empty() -> Self {
        Self {
            verified_byte_regexes: FxHashSet::with_hasher(FxBuildHasher),
            verified_text_regexes: FxHashSet::with_hasher(FxBuildHasher),
            verified_globs: FxHashSet::with_hasher(FxBuildHasher),
        }
    }
}

impl ExtractPlan {
    /// Create an empty extraction plan with no clauses or schemas.
    #[must_use = "empty extraction plan is intended as a starting value"]
    pub const fn empty() -> Self {
        Self {
            clauses: Vec::new(),
            schemas: Vec::new(),
        }
    }
}

/// Measured implementation of `CompareLowererServicePort`.
pub(super) struct CompareLowererService<I> {
    /// Exclusive measurement kit injected at construction.
    instruments: I,
}

impl<I> CompareLowererService<I>
where
    I: Instruments,
{
    /// Bind caller instrumentation into the compare lowerer service.
    pub(super) const fn new(instruments: I) -> Self {
        Self { instruments }
    }
}

impl<I> CompareLowererServicePort for CompareLowererService<I>
where
    I: Instruments,
{
    fn classify_scalar_equi_pair(
        &self,
        left: &CompareExpr,
        right: &CompareExpr,
        joined: &[Count],
        next_binding: Count,
    ) -> ScalarEquiDir {
        self.instruments
            .measure(PointName::from(module_path!()), || {
                let mut joined_set =
                    FxHashSet::with_capacity_and_hasher(joined.len(), FxBuildHasher);
                joined_set.extend(joined.iter().copied());
                join_canon::classify_scalar_equi_pair(left, right, &joined_set, next_binding)
            })
    }

    fn glob_to_regex_source(&self, glob: &WordText) -> WordText {
        self.instruments
            .measure(PointName::from(module_path!()), || {
                regex_glob::glob_to_regex_word(glob)
            })
    }

    fn admit_match_clause(
        &self,
        clause: &MatchClause,
        capabilities: ProviderCapabilities,
    ) -> Result<(), ComparePlanError> {
        self.instruments
            .measure(PointName::from(module_path!()), || {
                let mut cache = PatternValidationCache::empty();
                cache.validate_match_clause_regexes(clause)?;
                drop(admit::admit_match_clause(clause, capabilities)?);
                Ok(())
            })
    }

    fn admit_match_clause_cached(
        &self,
        clause: &MatchClause,
        capabilities: ProviderCapabilities,
        cache: &mut PatternValidationCache,
    ) -> Result<(), ComparePlanError> {
        self.instruments
            .measure(PointName::from(module_path!()), || {
                cache.validate_match_clause_regexes(clause)?;
                drop(admit::admit_match_clause(clause, capabilities)?);
                Ok(())
            })
    }

    fn admit_compare_clause(&self, clause: &CompareClause) -> Result<(), ComparePlanError> {
        self.instruments
            .measure(PointName::from(module_path!()), || {
                let mut cache = PatternValidationCache::empty();
                cache.validate_compare_clause_regexes(clause)?;
                join_check::validate_compare_joins(clause)
            })
    }

    fn admit_compare_clause_cached(
        &self,
        clause: &CompareClause,
        cache: &mut PatternValidationCache,
    ) -> Result<(), ComparePlanError> {
        self.instruments
            .measure(PointName::from(module_path!()), || {
                cache.validate_compare_clause_regexes(clause)?;
                join_check::validate_compare_joins(clause)
            })
    }
}
