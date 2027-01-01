//! Stage-1 `QuerySpec` / `QueryClause` lowering through the canonical finalizer and admitter.

use super::super::super::super::errors::{QueryBuildError, QueryPackBuildError};
use super::super::super::super::schema::{EmitExtent, QueryClause, QuerySpec, RuleArm};
use super::super::super::super::types::{CaptureName, EmitBound, SuppressionPolicy};
use super::super::types::{
    BuilderTextSlice, BuilderValidationCache, LoweredMatchClause, SlotTable, VocabIndex,
};
use super::{BuilderService, lower_filters, verify};
use crate::compare_plan::concepts::compare_lowerer::interface::CompareLowererServicePort;
use crate::compare_plan::concepts::compare_lowerer::types::PatternValidationCache;
use crate::pattern_lower::interface::PatternLowerServicePort;
use crate::pattern_plan::types::{MatchClause, MatchExtent, MatchPlan, SlotNames, SpanBound};
use instrumentation::Instruments;
use rustc_hash::{FxBuildHasher, FxHashMap, FxHashSet};
use ryo_relations::description::types::{KindVocabulary, ProviderCapabilities};
use ryo_relations::table::types::Count;

/// Create a fresh empty compile-pass validation cache with zero initial heap allocations.
pub(super) fn make_validation_cache<'a>() -> BuilderValidationCache<'a> {
    BuilderValidationCache {
        verified_directives: FxHashSet::with_hasher(FxBuildHasher),
        verified_extract_regexes: FxHashSet::with_hasher(FxBuildHasher),
        pattern_cache: PatternValidationCache::empty(),
    }
}

/// Create a fresh empty `SlotTable` referencing `vocab_index`.
pub(super) fn make_slot_table<'a>(vocab_index: &'a VocabIndex<'a>) -> SlotTable<'a> {
    SlotTable {
        names: Vec::with_capacity(4_usize),
        outer_slot_count: Count::ZERO,
        scoped_depth: Count::ZERO,
        index_by_name: FxHashMap::with_hasher(FxBuildHasher),
        bound_set: FxHashSet::with_hasher(FxBuildHasher),
        visible: FxHashMap::with_hasher(FxBuildHasher),
        visible_undo: Vec::with_capacity(4_usize),
        vocab_index,
    }
}

impl<'a> SlotTable<'a> {
    /// Lower one `EmitBound` into canonical `SpanBound`.
    fn lower_bound(&mut self, bound: &'a EmitBound) -> SpanBound {
        match bound {
            EmitBound::Start(cap) => SpanBound::Start(self.alloc_slot(cap)),
            EmitBound::End(cap) => SpanBound::End(self.alloc_slot(cap)),
            EmitBound::LineStart(cap) => SpanBound::LineStart(self.alloc_slot(cap)),
            EmitBound::NextLine(cap) => SpanBound::NextLine(self.alloc_slot(cap)),
        }
    }

    /// Lower one `EmitExtent` into canonical `MatchExtent`.
    fn lower_extent(&mut self, extent: &'a EmitExtent) -> MatchExtent {
        match extent {
            EmitExtent::Primary => MatchExtent::Single,
            EmitExtent::First => MatchExtent::First,
            EmitExtent::Line => MatchExtent::Line,
            EmitExtent::Span(other) => MatchExtent::Span(self.alloc_slot(other)),
            EmitExtent::Keyed(key) => MatchExtent::Keyed(self.alloc_slot(key)),
            EmitExtent::Bounds(start, end) => {
                MatchExtent::Bounds(self.lower_bound(start), self.lower_bound(end))
            }
        }
    }

    /// Lower the body of a `QueryClause` (conditions, disjunctions, suppression, shape) into an unfinalized `MatchClause`.
    fn lower_clause_body<'s: 'a>(
        &mut self,
        clause: &'a QueryClause,
        extent: MatchExtent,
        suppression_spec: &'s SuppressionPolicy,
        cache: &mut BuilderValidationCache<'s>,
    ) -> Result<MatchClause, QueryBuildError> {
        let mut conditions = lower_filters::lower_file_filter(&clause.files);
        conditions.reserve(clause.conditions.len());
        for cond in &clause.conditions {
            conditions.push(self.lower_fact_condition(cond)?);
        }
        let or_groups = self.lower_disjunctions(&clause.or_groups)?;
        let suppression = self.lower_suppression(suppression_spec, cache)?;
        self.outer_slot_count = Count(self.names.len());
        self.preallocate_shape_refs(&clause.root);
        let required_count = self.names.len();
        let root = self.lower_shape_tree(&clause.root)?;
        if let Some(required) = self.names.get(..required_count) {
            for name in required {
                let key = BuilderTextSlice(name.as_ref());
                if !self.bound_set.contains(&key) {
                    return Err(QueryBuildError::UnboundCapture(CaptureName::from(
                        name.as_ref(),
                    )));
                }
            }
        }
        Ok(MatchClause {
            root,
            extent,
            conditions,
            or_groups,
            suppression,
        })
    }
}

impl<PL, CL, I> BuilderService<PL, CL, I>
where
    PL: PatternLowerServicePort,
    CL: CompareLowererServicePort,
    I: Instruments,
{
    /// Lower, finalize, and admit one `QueryClause` given its projected capture, extent, extra slots, and suppression.
    pub(super) fn lower_and_admit_clause<'c, 's: 'c>(
        &self,
        clause: &'c QueryClause,
        primary: BuilderTextSlice<'c>,
        extent: &'c EmitExtent,
        extra_slots: &[BuilderTextSlice<'c>],
        suppression_spec: &'s SuppressionPolicy,
        vocabulary: &'s KindVocabulary,
        vocab_index: &'c VocabIndex<'c>,
        node_count: Count,
        capabilities: ProviderCapabilities,
        cache: &mut BuilderValidationCache<'s>,
    ) -> Result<LoweredMatchClause<'c>, QueryBuildError> {
        let mut table = make_slot_table(vocab_index);
        table.record_slot(primary);
        let lowered_extent = table.lower_extent(extent);
        let mut pinned_slots = Vec::with_capacity(extra_slots.len());
        for &extra in extra_slots {
            table.record_slot(extra);
            if let Some(&slot) = table.index_by_name.get(&extra) {
                pinned_slots.push(slot);
            }
        }
        let raw_clause =
            table.lower_clause_body(clause, lowered_extent, suppression_spec, cache)?;
        let match_clause = self
            .pattern_lower
            .finalize_clause_with_pinned(
                raw_clause,
                SlotNames(table.names),
                vocabulary,
                node_count,
                capabilities.multi_valued_fields,
                pinned_slots.as_slice(),
            )
            .map_err(verify::map_pattern_fault)?;
        self.compare_lower
            .admit_match_clause_cached(&match_clause, capabilities, &mut cache.pattern_cache)
            .map_err(verify::map_compare_error)?;
        Ok(LoweredMatchClause {
            clause: match_clause,
            slot_map: table.index_by_name,
        })
    }

    /// Lower one `RuleArm` into a finalized and admitted `MatchClause`.
    fn lower_rule_arm<'a>(
        &self,
        arm: &'a RuleArm,
        vocabulary: &'a KindVocabulary,
        vocab_index: &'a VocabIndex<'a>,
        node_count: Count,
        capabilities: ProviderCapabilities,
        cache: &mut BuilderValidationCache<'a>,
    ) -> Result<MatchClause, QueryBuildError> {
        let mut table = make_slot_table(vocab_index);
        let (clause, extent, suppression_spec) = match arm {
            RuleArm::Emit {
                clause,
                primary,
                extent,
                suppression,
            } => {
                table.record_slot(BuilderTextSlice(primary.as_ref()));
                let lowered_ext = table.lower_extent(extent);
                (clause, lowered_ext, suppression)
            }
            RuleArm::Exclude { clause, target } => {
                table.record_slot(BuilderTextSlice(target.as_ref()));
                (
                    clause,
                    MatchExtent::Exclude(Count::ZERO),
                    &SuppressionPolicy::None,
                )
            }
            RuleArm::ExcludeKeyed {
                clause,
                target,
                key,
            } => {
                table.record_slot(BuilderTextSlice(target.as_ref()));
                let key_slot = table.alloc_slot(key);
                (
                    clause,
                    MatchExtent::Exclude(key_slot),
                    &SuppressionPolicy::None,
                )
            }
            RuleArm::ExcludeSpan { clause, start, end } => {
                table.record_slot(BuilderTextSlice(start.as_ref()));
                let end_slot = table.alloc_slot(end);
                (
                    clause,
                    MatchExtent::ExcludeSpan(end_slot),
                    &SuppressionPolicy::None,
                )
            }
            RuleArm::ExcludeLine { clause, target } => {
                table.record_slot(BuilderTextSlice(target.as_ref()));
                (clause, MatchExtent::ExcludeLine, &SuppressionPolicy::None)
            }
            RuleArm::ExcludeBounds {
                clause,
                primary,
                start,
                end,
            } => {
                table.record_slot(BuilderTextSlice(primary.as_ref()));
                let lo = table.lower_bound(start);
                let hi = table.lower_bound(end);
                (
                    clause,
                    MatchExtent::ExcludeBounds(lo, hi),
                    &SuppressionPolicy::None,
                )
            }
        };
        let raw_clause = table.lower_clause_body(clause, extent, suppression_spec, cache)?;
        let match_clause = self
            .pattern_lower
            .finalize_clause(
                raw_clause,
                SlotNames(table.names),
                vocabulary,
                node_count,
                capabilities.multi_valued_fields,
            )
            .map_err(verify::map_pattern_fault)?;
        self.compare_lower
            .admit_match_clause_cached(&match_clause, capabilities, &mut cache.pattern_cache)
            .map_err(verify::map_compare_error)?;
        Ok(match_clause)
    }

    /// Build, optimize, and verify one single-file `MatchPlan` reusing pre-indexed vocabulary and validation state.
    pub(super) fn build_match_plan_with_ctx<'a>(
        &self,
        spec: &'a QuerySpec,
        vocabulary: &'a KindVocabulary,
        vocab_index: &'a VocabIndex<'a>,
        node_count: Count,
        capabilities: ProviderCapabilities,
        cache: &mut BuilderValidationCache<'a>,
    ) -> Result<MatchPlan, QueryBuildError> {
        let Some((first_arm, rest_arms)) = spec.arms.split_first() else {
            return Err(QueryBuildError::MissingEmitArm);
        };
        if !matches!(first_arm, RuleArm::Emit { .. }) {
            return Err(QueryBuildError::MissingEmitArm);
        }
        let first = self.lower_rule_arm(
            first_arm,
            vocabulary,
            vocab_index,
            node_count,
            capabilities,
            cache,
        )?;
        let alternatives = rest_arms
            .iter()
            .map(|arm| {
                self.lower_rule_arm(
                    arm,
                    vocabulary,
                    vocab_index,
                    node_count,
                    capabilities,
                    cache,
                )
            })
            .collect::<Result<Vec<_>, _>>()?;
        Ok(MatchPlan {
            first,
            alternatives,
        })
    }

    /// Build, optimize, and verify a complete single-file `MatchPlan` from `spec`.
    pub(super) fn build_match_plan(
        &self,
        spec: &QuerySpec,
        vocabulary: &KindVocabulary,
        node_count: Count,
        capabilities: ProviderCapabilities,
    ) -> Result<MatchPlan, QueryBuildError> {
        let Some((first_arm, _)) = spec.arms.split_first() else {
            return Err(QueryBuildError::MissingEmitArm);
        };
        if !matches!(first_arm, RuleArm::Emit { .. }) {
            return Err(QueryBuildError::MissingEmitArm);
        }
        let vocab_index = verify::build_vocab_index(vocabulary, node_count)?;
        let mut cache = make_validation_cache();
        self.build_match_plan_with_ctx(
            spec,
            vocabulary,
            &vocab_index,
            node_count,
            capabilities,
            &mut cache,
        )
    }

    /// Build, optimize, and verify a pack of single-file `MatchPlan`s sharing one vocabulary index and pattern cache.
    pub(super) fn build_match_pack_plans(
        &self,
        specs: &[QuerySpec],
        vocabulary: &KindVocabulary,
        node_count: Count,
        capabilities: ProviderCapabilities,
    ) -> Result<Vec<MatchPlan>, QueryPackBuildError> {
        if specs.is_empty() {
            return Ok(Vec::new());
        }
        let vocab_index = verify::build_vocab_index(vocabulary, node_count).map_err(|error| {
            QueryPackBuildError {
                rule_index: Count::ZERO,
                error,
            }
        })?;
        let mut cache = make_validation_cache();
        specs
            .iter()
            .enumerate()
            .map(|(idx, spec)| {
                self.build_match_plan_with_ctx(
                    spec,
                    vocabulary,
                    &vocab_index,
                    node_count,
                    capabilities,
                    &mut cache,
                )
                .map_err(|error| QueryPackBuildError {
                    rule_index: Count(idx),
                    error,
                })
            })
            .collect()
    }
}
