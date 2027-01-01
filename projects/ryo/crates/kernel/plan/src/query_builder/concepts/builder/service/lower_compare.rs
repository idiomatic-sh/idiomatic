//! Stage-1 `ExtractClauseSpec` and Stage-2 `CompareClauseSpec` lowering into canonical `QueryPlan`.

use super::super::super::super::constants::{
    BUILTIN_FILES_RELATION, EMPTY_SLOT_TEXT, SYNTHETIC_EXTRACT_ROOT,
};
use super::super::super::super::errors::{QueryBuildError, QueryPackBuildError};
use super::super::super::super::schema::{
    CaptureBinding, MatchQueryStage, MultiQuerySpec, QueryClause, Shape,
};
use super::super::super::super::schema::{ColumnName, QueryRelationName};
use super::super::super::super::schema::{
    CompareClauseSpec, CompareWitnessSpec, ExtractClauseSpec,
};
use super::super::super::super::types::CaptureName;
use super::super::types::{
    BuilderTextSlice, BuilderValidationCache, CompareSchemaIndex, ExtractVerifyCtx,
    LoweredExtractPair, RootCapture, SlotTable, VocabIndex,
};
use super::{BuilderService, lower_compare_expr, lower_extract, lower_match, verify};
use crate::compare_plan::concepts::compare_lowerer::interface::CompareLowererServicePort;
use crate::compare_plan::types::{
    CompareBindingPlan, CompareCellType, CompareClause, CompareEmitAnchor, CompareEmitField,
    CompareEmitWitness, CompareExpr, ComparePlan, ExtractClause, ExtractColumnPlan, ExtractPlan,
    QueryPlan, RelationColumnSchema, RelationSchema, StageOneMatch,
};
use crate::pattern_lower::interface::PatternLowerServicePort;
use instrumentation::Instruments;
use rustc_hash::{FxBuildHasher, FxHashMap, FxHashSet};
use ryo_relations::description::types::{KindVocabulary, ProviderCapabilities, WordText};
use ryo_relations::table::types::Count;

impl<PL, CL, I> BuilderService<PL, CL, I>
where
    PL: PatternLowerServicePort,
    CL: CompareLowererServicePort,
    I: Instruments,
{
    /// Lower one Stage-1 `ExtractClauseSpec` into `LoweredExtractPair`.
    fn lower_extract_clause<'a>(
        &self,
        spec: &'a ExtractClauseSpec,
        hosted_names: &FxHashSet<BuilderTextSlice<'_>>,
        vocabulary: &'a KindVocabulary,
        vocab_index: &'a VocabIndex<'a>,
        node_count: Count,
        capabilities: ProviderCapabilities,
        cache: &mut BuilderValidationCache<'a>,
    ) -> Result<LoweredExtractPair, QueryBuildError> {
        let rel_str = spec.relation.as_ref();
        if rel_str.trim().is_empty()
            || rel_str == BUILTIN_FILES_RELATION
            || hosted_names.contains(&BuilderTextSlice(rel_str))
            || spec.columns.is_empty()
        {
            return Err(QueryBuildError::InvalidRelation(QueryRelationName::from(
                rel_str,
            )));
        }
        let extra_slots = lower_extract::collect_extract_column_slots(spec);
        let root_binding = match &spec.clause.root {
            Shape::Auto(a) => &a.auto_bind,
            Shape::Line(a) => &a.bind,
            Shape::File(a) => &a.bind,
        };
        let root_name = match root_binding {
            CaptureBinding::Named(name) => RootCapture::Named(BuilderTextSlice(name.as_ref())),
            CaptureBinding::Anonymous => RootCapture::Anonymous,
        };
        let explicit_primary = match &spec.primary {
            CaptureBinding::Named(name) => RootCapture::Named(BuilderTextSlice(name.as_ref())),
            CaptureBinding::Anonymous => RootCapture::Anonymous,
        };
        let synthetic_clause = if explicit_primary == RootCapture::Anonymous
            && root_name == RootCapture::Anonymous
            && extra_slots.is_empty()
        {
            let synth = CaptureName::from(SYNTHETIC_EXTRACT_ROOT);
            let mut bound_root = spec.clause.root.clone();
            match &mut bound_root {
                Shape::Auto(a) => a.auto_bind = CaptureBinding::Named(synth),
                Shape::Line(a) => a.bind = CaptureBinding::Named(synth),
                Shape::File(a) => a.bind = CaptureBinding::Named(synth),
            }
            Some(QueryClause {
                root: bound_root,
                files: spec.clause.files.clone(),
                conditions: spec.clause.conditions.clone(),
                or_groups: spec.clause.or_groups.clone(),
                language: spec.clause.language.clone(),
            })
        } else {
            None
        };
        let (effective_clause, primary) = match (
            explicit_primary,
            root_name,
            extra_slots.first(),
            synthetic_clause.as_ref(),
        ) {
            (RootCapture::Named(name), _, _, _) => (&spec.clause, name),
            (RootCapture::Anonymous, RootCapture::Named(name), _, _) => (&spec.clause, name),
            (RootCapture::Anonymous, RootCapture::Anonymous, Some(&first_cap), _) => {
                (&spec.clause, first_cap)
            }
            (RootCapture::Anonymous, RootCapture::Anonymous, None, Some(patched)) => {
                (patched, BuilderTextSlice(SYNTHETIC_EXTRACT_ROOT))
            }
            (RootCapture::Anonymous, RootCapture::Anonymous, None, None) => {
                return Err(QueryBuildError::InvalidStructure);
            }
        };
        let lowered_match = self.lower_and_admit_clause(
            effective_clause,
            primary,
            &spec.extent,
            extra_slots.as_slice(),
            &spec.suppression,
            vocabulary,
            vocab_index,
            node_count,
            capabilities,
            cache,
        )?;
        let mut eval_names: Vec<WordText> =
            vec![WordText::from(EMPTY_SLOT_TEXT); lowered_match.slot_map.len()];
        for (&cap, &slot) in &lowered_match.slot_map {
            if let Some(entry) = eval_names.get_mut(slot.0) {
                *entry = WordText::from(cap.0);
            }
        }
        let initial_slots = Count(eval_names.len());
        let mut eval_table = SlotTable {
            names: eval_names,
            outer_slot_count: initial_slots,
            scoped_depth: Count::ZERO,
            index_by_name: lowered_match.slot_map,
            bound_set: FxHashSet::with_hasher(FxBuildHasher),
            visible: FxHashMap::with_hasher(FxBuildHasher),
            visible_undo: Vec::new(),
            vocab_index,
        };
        let slot_elements = lower_extract::collect_slot_elements(&lowered_match.clause.root);
        let expanded_collections =
            lower_extract::collect_expanded_collections(&lowered_match.clause);
        let verify_ctx = ExtractVerifyCtx {
            initial_slots,
            capabilities,
            slot_elements: &slot_elements,
            expanded_collections: &expanded_collections,
        };
        let mut seen_cols: FxHashSet<BuilderTextSlice<'_>> =
            FxHashSet::with_capacity_and_hasher(spec.columns.len(), FxBuildHasher);
        let mut columns = Vec::with_capacity(spec.columns.len());
        let mut col_schemas = Vec::with_capacity(spec.columns.len());
        for col in &spec.columns {
            let col_str = col.name.as_ref();
            if col_str.trim().is_empty() || !seen_cols.insert(BuilderTextSlice(col_str)) {
                return Err(QueryBuildError::InvalidColumn(ColumnName::from(col_str)));
            }
            let cell = eval_table.lower_extract_column(&col.expr, &verify_ctx, cache)?;
            columns.push(ExtractColumnPlan {
                name: WordText::from(col_str),
                cell_type: cell.cell_type,
                expr: cell.expr,
            });
            col_schemas.push(RelationColumnSchema {
                name: WordText::from(col_str),
                cell_type: cell.cell_type,
            });
        }
        Ok(LoweredExtractPair {
            clause: ExtractClause {
                matcher: lowered_match.clause,
                relation: WordText::from(rel_str),
                columns,
            },
            schema: RelationSchema {
                name: WordText::from(rel_str),
                columns: col_schemas,
            },
        })
    }

    /// Lower and admit one Stage-2 `CompareClauseSpec`.
    fn lower_compare_clause(
        &self,
        spec: &CompareClauseSpec,
        schema_index: &CompareSchemaIndex<'_>,
        cache: &mut BuilderValidationCache<'_>,
    ) -> Result<CompareClause, QueryBuildError> {
        if spec.compare_bindings.is_empty() {
            return Err(QueryBuildError::InvalidExpression);
        }
        let mut ctx =
            lower_compare_expr::build_compare_ctx(schema_index, Count(spec.compare_bindings.len()));
        let mut seen_aliases: FxHashSet<BuilderTextSlice<'_>> =
            FxHashSet::with_capacity_and_hasher(spec.compare_bindings.len(), FxBuildHasher);
        let mut bindings = Vec::with_capacity(spec.compare_bindings.len());
        for binding in &spec.compare_bindings {
            let alias_slice = BuilderTextSlice(binding.alias.as_ref());
            if !seen_aliases.insert(alias_slice) {
                return Err(QueryBuildError::DuplicateCapture(CaptureName::from(
                    binding.alias.as_ref(),
                )));
            }
            let schema_idx =
                ctx.resolve_schema_index(BuilderTextSlice(binding.relation.as_ref()))?;
            ctx.push_binding(alias_slice, schema_idx);
            bindings.push(CompareBindingPlan {
                alias: WordText::from(binding.alias.as_ref()),
                relation: WordText::from(binding.relation.as_ref()),
            });
        }
        let predicate = ctx.lower_compare_pred(&spec.compare_predicate)?;
        let anchor_ref =
            ctx.resolve_column_ref(&spec.compare_anchor.alias, &spec.compare_anchor.column)?;
        let anchor = match anchor_ref.cell_type {
            CompareCellType::Span => CompareEmitAnchor::SpanColumn(anchor_ref),
            CompareCellType::File | CompareCellType::Text => {
                CompareEmitAnchor::FileColumn(anchor_ref)
            }
            CompareCellType::Number | CompareCellType::Witness => {
                return Err(QueryBuildError::InvalidExpression);
            }
        };
        let witness = match &spec.compare_witness {
            CompareWitnessSpec::Absent => CompareEmitWitness::Absent,
            CompareWitnessSpec::Column { alias, column } => {
                let witness_ref = ctx.resolve_column_ref(alias, column)?;
                if witness_ref.cell_type != CompareCellType::Witness {
                    return Err(QueryBuildError::InvalidExpression);
                }
                CompareEmitWitness::WitnessColumn(witness_ref)
            }
        };
        let mut seen_fields: FxHashSet<BuilderTextSlice<'_>> =
            FxHashSet::with_capacity_and_hasher(spec.compare_fields.len(), FxBuildHasher);
        let mut fields = Vec::with_capacity(spec.compare_fields.len());
        for field in &spec.compare_fields {
            let name_str = field.name.as_ref();
            if name_str.trim().is_empty() || !seen_fields.insert(BuilderTextSlice(name_str)) {
                return Err(QueryBuildError::InvalidColumn(ColumnName::from(name_str)));
            }
            let lowered = ctx.lower_compare_expr(&field.expr)?;
            if matches!(
                lowered.expr,
                CompareExpr::TextSet(_)
                    | CompareExpr::NumberSet(_)
                    | CompareExpr::TupleSet(_)
                    | CompareExpr::Tuple(_)
            ) {
                return Err(QueryBuildError::InvalidExpression);
            }
            fields.push(CompareEmitField {
                name: WordText::from(name_str),
                expr: lowered.expr,
            });
        }
        let clause = CompareClause {
            bindings,
            predicate,
            anchor,
            witness,
            fields,
        };
        self.compare_lower
            .admit_compare_clause_cached(&clause, &mut cache.pattern_cache)
            .map_err(verify::map_compare_error)?;
        Ok(clause)
    }

    /// Build, optimize, and verify one unified 2-stage `QueryPlan` reusing shared pack vocabulary and validation state.
    fn build_multi_query_plan_with_ctx<'a>(
        &self,
        spec: &'a MultiQuerySpec,
        vocabulary: &'a KindVocabulary,
        vocab_index: &'a VocabIndex<'a>,
        node_count: Count,
        hosted_schemas: &[RelationSchema],
        hosted_names: &FxHashSet<BuilderTextSlice<'_>>,
        capabilities: ProviderCapabilities,
        cache: &mut BuilderValidationCache<'a>,
    ) -> Result<QueryPlan, QueryBuildError> {
        if matches!(spec.match_query, MatchQueryStage::Absent)
            && spec.extracts.is_empty()
            && spec.compares.is_empty()
        {
            return Err(QueryBuildError::MissingEmitArm);
        }
        let match_plan = match &spec.match_query {
            MatchQueryStage::Absent => StageOneMatch::Absent,
            MatchQueryStage::Present(query_spec) => {
                StageOneMatch::Present(Box::new(self.build_match_plan_with_ctx(
                    query_spec,
                    vocabulary,
                    vocab_index,
                    node_count,
                    capabilities,
                    cache,
                )?))
            }
        };
        let lowered_extracts = spec
            .extracts
            .iter()
            .map(|extract_spec| {
                self.lower_extract_clause(
                    extract_spec,
                    hosted_names,
                    vocabulary,
                    vocab_index,
                    node_count,
                    capabilities,
                    cache,
                )
            })
            .collect::<Result<Vec<_>, _>>()?;
        let mut extract_clauses = Vec::with_capacity(lowered_extracts.len());
        let mut derived_schemas: Vec<RelationSchema> = Vec::with_capacity(lowered_extracts.len());
        let mut schema_index: FxHashMap<BuilderTextSlice<'_>, Count> =
            FxHashMap::with_capacity_and_hasher(lowered_extracts.len(), FxBuildHasher);
        for (extract_spec, pair) in spec.extracts.iter().zip(lowered_extracts) {
            let rel_key = BuilderTextSlice(extract_spec.relation.as_ref());
            if let Some(&idx) = schema_index.get(&rel_key) {
                if derived_schemas.get(idx.0) != Some(&pair.schema) {
                    return Err(QueryBuildError::InvalidRelation(QueryRelationName::from(
                        extract_spec.relation.as_ref(),
                    )));
                }
            } else {
                let next_idx = Count(derived_schemas.len());
                derived_schemas.push(pair.schema);
                schema_index.extend([(rel_key, next_idx)]);
            }
            extract_clauses.push(pair.clause);
        }
        let compare_clauses = if spec.compares.is_empty() {
            Vec::new()
        } else {
            let mut all_schemas = Vec::with_capacity(hosted_schemas.len() + derived_schemas.len());
            all_schemas.extend(hosted_schemas.iter().cloned());
            all_schemas.extend(derived_schemas.iter().cloned());
            let compare_schema_index =
                lower_compare_expr::build_schema_index(all_schemas.as_slice());
            spec.compares
                .iter()
                .map(|compare_spec| {
                    self.lower_compare_clause(compare_spec, &compare_schema_index, cache)
                })
                .collect::<Result<Vec<_>, _>>()?
        };
        Ok(QueryPlan {
            match_plan,
            extract_plan: ExtractPlan {
                clauses: extract_clauses,
                schemas: derived_schemas,
            },
            compare_plan: ComparePlan {
                clauses: compare_clauses,
            },
        })
    }

    /// Build, optimize, and verify a unified 2-stage `QueryPlan` from `spec`.
    pub(super) fn build_multi_query_plan(
        &self,
        spec: &MultiQuerySpec,
        vocabulary: &KindVocabulary,
        node_count: Count,
        hosted_schemas: &[RelationSchema],
        capabilities: ProviderCapabilities,
    ) -> Result<QueryPlan, QueryBuildError> {
        if matches!(spec.match_query, MatchQueryStage::Absent)
            && spec.extracts.is_empty()
            && spec.compares.is_empty()
        {
            return Err(QueryBuildError::MissingEmitArm);
        }
        let vocab_index = verify::build_vocab_index(vocabulary, node_count)?;
        let hosted_names: FxHashSet<BuilderTextSlice<'_>> = hosted_schemas
            .iter()
            .map(|schema| BuilderTextSlice(schema.name.as_ref()))
            .collect();
        let mut cache = lower_match::make_validation_cache();
        self.build_multi_query_plan_with_ctx(
            spec,
            vocabulary,
            &vocab_index,
            node_count,
            hosted_schemas,
            &hosted_names,
            capabilities,
            &mut cache,
        )
    }

    /// Build, optimize, and verify a pack of unified 2-stage `QueryPlan`s sharing one vocabulary index and pattern cache.
    pub(super) fn build_query_pack_plans(
        &self,
        specs: &[MultiQuerySpec],
        vocabulary: &KindVocabulary,
        node_count: Count,
        hosted_schemas: &[RelationSchema],
        capabilities: ProviderCapabilities,
    ) -> Result<Vec<QueryPlan>, QueryPackBuildError> {
        if specs.is_empty() {
            return Ok(Vec::new());
        }
        let vocab_index = verify::build_vocab_index(vocabulary, node_count).map_err(|error| {
            QueryPackBuildError {
                rule_index: Count::ZERO,
                error,
            }
        })?;
        let hosted_names: FxHashSet<BuilderTextSlice<'_>> = hosted_schemas
            .iter()
            .map(|schema| BuilderTextSlice(schema.name.as_ref()))
            .collect();
        let mut cache = lower_match::make_validation_cache();
        specs
            .iter()
            .enumerate()
            .map(|(idx, spec)| {
                self.build_multi_query_plan_with_ctx(
                    spec,
                    vocabulary,
                    &vocab_index,
                    node_count,
                    hosted_schemas,
                    &hosted_names,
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
