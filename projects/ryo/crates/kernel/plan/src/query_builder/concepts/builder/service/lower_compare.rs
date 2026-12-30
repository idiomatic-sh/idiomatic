//! Stage-1 `ExtractClauseSpec` and Stage-2 `CompareClauseSpec` lowering into canonical `QueryPlan`.

use super::super::super::super::constants::{
    BUILTIN_FILES_RELATION, EMPTY_SLOT_TEXT, SYNTHETIC_EXTRACT_ROOT,
};
use super::super::super::super::errors::QueryBuildError;
use super::super::super::super::types::{
    CaptureBinding, ColumnName, CompareClauseSpec, ExtractClauseSpec, MatchQueryStage,
    MultiQuerySpec, QueryCaptureName, QueryClause, QueryRelationName, Shape,
};
use super::super::types::{
    BuilderTextSlice, LoweredExtractPair, RootCapture, SlotTable, VocabIndex,
};
use super::{BuilderService, lower_compare_expr, verify};
use crate::compare_plan::concepts::compare_lowerer::interface::CompareLowererServicePort;
use crate::compare_plan::types::{
    CompareBindingPlan, CompareCellType, CompareClause, CompareEmitAnchor, CompareEmitField,
    CompareExpr, ComparePlan, ExtractClause, ExtractColumnPlan, ExtractPlan, QueryPlan,
    RelationColumnSchema, RelationSchema, StageOneMatch,
};
use crate::pattern_lower::interface::PatternLowerServicePort;
use crate::pattern_plan::types::MatchExtent;
use instrumentation::Instruments;
use rustc_hash::{FxBuildHasher, FxHashMap, FxHashSet};
use ryo_relations::description::types::{KindVocabulary, ProviderCapabilities};
use ryo_relations::table::types::Count;
use ryo_ryoql::query_tokens::types::WordText;

/// Extract the root capture binding status of `shape`.
fn root_capture_slice(shape: &Shape) -> RootCapture<'_> {
    let binding = match shape {
        Shape::Node(a) => &a.node_bind,
        Shape::Element(a) => &a.element_bind,
        Shape::Token(a) => &a.token_bind,
        Shape::Line(a) => &a.bind,
        Shape::File(a) => &a.bind,
    };
    match binding {
        CaptureBinding::Named(name) => RootCapture::Named(BuilderTextSlice(name.as_ref())),
        CaptureBinding::Anonymous => RootCapture::Anonymous,
    }
}

/// Attach a synthetic root binding onto a cloned `Shape` when an extract clause has an anonymous root.
fn with_root_binding(shape: &Shape, name: QueryCaptureName) -> Shape {
    let mut cloned = shape.clone();
    match &mut cloned {
        Shape::Node(a) => a.node_bind = CaptureBinding::Named(name),
        Shape::Element(a) => a.element_bind = CaptureBinding::Named(name),
        Shape::Token(a) => a.token_bind = CaptureBinding::Named(name),
        Shape::Line(a) => a.bind = CaptureBinding::Named(name),
        Shape::File(a) => a.bind = CaptureBinding::Named(name),
    }
    cloned
}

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
        let extra_slots = lower_compare_expr::collect_extract_column_slots(spec);
        let root_name = root_capture_slice(&spec.clause.root);
        let synthetic_clause = if root_name == RootCapture::Anonymous && extra_slots.is_empty() {
            let synth = QueryCaptureName::from(SYNTHETIC_EXTRACT_ROOT);
            Some(QueryClause {
                root: with_root_binding(&spec.clause.root, synth),
                files: spec.clause.files.clone(),
                conditions: spec.clause.conditions.clone(),
                or_groups: spec.clause.or_groups.clone(),
            })
        } else {
            None
        };
        let (effective_clause, primary) =
            match (root_name, extra_slots.first(), synthetic_clause.as_ref()) {
                (RootCapture::Named(name), _, _) => (&spec.clause, name),
                (RootCapture::Anonymous, Some(&first_cap), _) => (&spec.clause, first_cap),
                (RootCapture::Anonymous, None, Some(patched)) => {
                    (patched, BuilderTextSlice(SYNTHETIC_EXTRACT_ROOT))
                }
                (RootCapture::Anonymous, None, None) => {
                    return Err(QueryBuildError::InvalidStructure);
                }
            };
        let lowered_match = self.lower_and_admit_clause(
            effective_clause,
            primary,
            MatchExtent::Single,
            extra_slots.as_slice(),
            &spec.suppression,
            vocabulary,
            vocab_index,
            node_count,
            capabilities,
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
            index_by_name: lowered_match.slot_map,
            bound_set: FxHashSet::with_hasher(FxBuildHasher),
            visible: FxHashSet::with_hasher(FxBuildHasher),
            visible_undo: Vec::new(),
            vocab_index,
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
            let cell = eval_table.lower_extract_column(&col.expr, initial_slots, capabilities)?;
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
        schemas: &[RelationSchema],
    ) -> Result<CompareClause, QueryBuildError> {
        if spec.compare_bindings.is_empty() {
            return Err(QueryBuildError::InvalidExpression);
        }
        let mut ctx =
            lower_compare_expr::build_compare_ctx(schemas, Count(spec.compare_bindings.len()));
        let mut seen_aliases: FxHashSet<BuilderTextSlice<'_>> =
            FxHashSet::with_capacity_and_hasher(spec.compare_bindings.len(), FxBuildHasher);
        let mut bindings = Vec::with_capacity(spec.compare_bindings.len());
        for binding in &spec.compare_bindings {
            let alias_slice = BuilderTextSlice(binding.alias.as_ref());
            if !seen_aliases.insert(alias_slice) {
                return Err(QueryBuildError::DuplicateCapture(QueryCaptureName::from(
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
            CompareCellType::Number => return Err(QueryBuildError::InvalidExpression),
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
            fields,
        };
        self.compare_lower
            .admit_compare_clause(&clause)
            .map_err(verify::map_compare_error)?;
        Ok(clause)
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
        let match_plan = match &spec.match_query {
            MatchQueryStage::Absent => StageOneMatch::Absent,
            MatchQueryStage::Present(query_spec) => StageOneMatch::Present(Box::new(
                self.build_match_plan(query_spec, vocabulary, node_count, capabilities)?,
            )),
        };
        let vocab_index = verify::build_vocab_index(vocabulary, node_count)?;
        let hosted_names: FxHashSet<BuilderTextSlice<'_>> = hosted_schemas
            .iter()
            .map(|schema| BuilderTextSlice(schema.name.as_ref()))
            .collect();
        let lowered_extracts = spec
            .extracts
            .iter()
            .map(|extract_spec| {
                self.lower_extract_clause(
                    extract_spec,
                    &hosted_names,
                    vocabulary,
                    &vocab_index,
                    node_count,
                    capabilities,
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
        let mut all_schemas = Vec::with_capacity(hosted_schemas.len() + derived_schemas.len());
        all_schemas.extend(hosted_schemas.iter().cloned());
        all_schemas.extend(derived_schemas.iter().cloned());
        let compare_clauses = spec
            .compares
            .iter()
            .map(|compare_spec| self.lower_compare_clause(compare_spec, all_schemas.as_slice()))
            .collect::<Result<Vec<_>, _>>()?;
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
}
