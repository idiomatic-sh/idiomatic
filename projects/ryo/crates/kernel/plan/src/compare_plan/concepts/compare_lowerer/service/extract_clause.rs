//! Bound Stage-1 `extract` matcher lowering and schema consistency recording.

use super::super::super::super::errors::ComparePlanError;
use super::super::super::super::types::{
    ExtractClause, ExtractColumnPlan, ExtractExpr, RelationColumnSchema, RelationSchema,
};
use super::super::types::{ExtractAccum, ExtractCtx};
use super::CompareLowererService;
use super::{admit, extract_col, regex_check};
use crate::pattern_lower::interface::PatternLowerServicePort;
use crate::pattern_lower::types::{BoundClause, ConditionEnv};
use crate::pattern_plan::types::PatternFault;
use instrumentation::Instruments;
use ryo_ryoql::pattern::types::WrittenExtractClause;
use ryo_ryoql::query_tokens::types::WordText;

impl<PL, I> CompareLowererService<PL, I>
where
    PL: PatternLowerServicePort,
    I: Instruments,
{
    /// Lower and validate one bound Stage-1 extraction matcher and record its schema and clause.
    pub(super) fn lower_bound_extract(
        &self,
        ctx: ExtractCtx<'_>,
        written: &WrittenExtractClause,
        bound: BoundClause,
        acc: &mut ExtractAccum,
    ) -> Result<(), ComparePlanError> {
        let BoundClause {
            matcher,
            mut names,
            aliases,
        } = bound;
        self.pattern_lowerer.check_descendant_scans(
            &matcher.root,
            ctx.vocabulary,
            ctx.capabilities.multi_valued_fields,
        )?;
        regex_check::validate_match_clause_regexes(&matcher)?;
        let slot_elements = admit::admit_match_clause(&matcher, ctx.capabilities)?;
        let expanded_collections = extract_col::collect_expanded_collections(&matcher);
        let slot_count_before = names.len();
        let mut cond_env = ConditionEnv {
            names: &mut names,
            aliases: &aliases,
            consts: ctx.program.consts.as_slice(),
            vocabulary: ctx.vocabulary,
            node_count: ctx.node_count,
        };
        let mut cols = Vec::with_capacity(written.columns.len());
        for col in &written.columns {
            cols.push(self.lower_extract_column(col, &mut cond_env)?);
        }
        if names.len() != slot_count_before {
            let missing = match names.get(slot_count_before) {
                Some(found) => WordText::from(found.as_ref()),
                None => WordText::from(written.relation.as_ref()),
            };
            return Err(ComparePlanError::Pattern(PatternFault::Binding(missing)));
        }
        for col in &cols {
            if let ExtractExpr::Scalar(val) = &col.expr {
                extract_col::validate_extract_scalar(
                    val,
                    &col.name,
                    &slot_elements,
                    &expanded_collections,
                )?;
                admit::check_value_capabilities(val, &slot_elements, ctx.capabilities)?;
            }
        }
        let derived = RelationSchema {
            name: written.relation.clone(),
            columns: cols
                .iter()
                .map(|col: &ExtractColumnPlan| RelationColumnSchema {
                    name: col.name.clone(),
                    cell_type: col.cell_type,
                })
                .collect(),
        };
        if let Some(existing) = acc.schema_by_rel.get(&written.relation) {
            if existing.columns != derived.columns {
                return Err(ComparePlanError::SchemaMismatch(written.relation.clone()));
            }
        } else {
            drop(acc.schema_by_rel.insert(written.relation.clone(), derived));
            acc.extracted_order.push(written.relation.clone());
        }
        acc.clauses.push(ExtractClause {
            matcher,
            relation: written.relation.clone(),
            columns: cols,
        });
        Ok(())
    }
}
