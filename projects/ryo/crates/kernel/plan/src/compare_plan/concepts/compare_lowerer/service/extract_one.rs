//! Expansion of one `WrittenExtractClause` into bound Stage-1 `ExtractClause`s.

use super::super::super::super::errors::ComparePlanError;
use super::super::constants::{RESERVED_FILES_RELATION, SYNTHETIC_ROOT};
use super::super::schema::PlanTextSlice;
use super::super::types::{ExtractAccum, ExtractCtx};
use super::CompareLowererService;
use super::extract_col;
use crate::pattern_lower::interface::PatternLowerServicePort;
use crate::pattern_lower::types::RuleDefs;
use instrumentation::Instruments;
use ryo_ryoql::pattern::types::{CaptureName, WrittenClause, WrittenExtent, WrittenExtractClause};
use ryo_ryoql::query_tokens::types::WordText;
use std::collections::BTreeSet;

impl<PL, I> CompareLowererService<PL, I>
where
    PL: PatternLowerServicePort,
    I: Instruments,
{
    /// Expand and lower one `WrittenExtractClause` into `ExtractAccum`.
    pub(super) fn lower_one_extract(
        &self,
        ctx: ExtractCtx<'_>,
        written: &WrittenExtractClause,
        hosted_names: &BTreeSet<PlanTextSlice<'_>>,
        acc: &mut ExtractAccum,
    ) -> Result<(), ComparePlanError> {
        if written.relation.as_ref() == RESERVED_FILES_RELATION {
            return Err(ComparePlanError::ReservedRelation(written.relation.clone()));
        }
        if hosted_names.contains(&PlanTextSlice(written.relation.as_ref())) {
            return Err(ComparePlanError::DuplicateRelation(
                written.relation.clone(),
            ));
        }
        if written.columns.is_empty() {
            return Err(ComparePlanError::InvalidExtractColumn(
                written.relation.clone(),
            ));
        }
        let extra_slots = extract_col::collect_column_bindings(written.columns.as_slice())?;

        let mut root = written.root.clone();
        let primary_emit = match &root.bind {
            CaptureName::Named(name) => name.clone(),
            CaptureName::Anonymous => {
                if let Some(first_slot) = extra_slots.first() {
                    first_slot.clone()
                } else {
                    let synth = WordText::from(SYNTHETIC_ROOT);
                    root.bind = CaptureName::Named(synth.clone());
                    synth
                }
            }
        };

        let synth_clause = WrittenClause {
            root,
            emit: primary_emit,
            extent: WrittenExtent::Single,
            conditions: written.conditions.clone(),
            or_groups: written.or_groups.clone(),
            suppression: written.suppression.clone(),
        };
        let defs = RuleDefs {
            patterns: ctx.program.patterns.as_slice(),
            steps: ctx.program.steps.as_slice(),
            consts: ctx.program.consts.as_slice(),
        };

        let bound_list = self.pattern_lowerer.bind_clause_set(
            defs,
            &synth_clause,
            extra_slots.as_slice(),
            ctx.vocabulary,
            ctx.node_count,
            ctx.capabilities.multi_valued_fields,
        )?;
        for bound in bound_list.0 {
            self.lower_bound_extract(ctx, written, bound, acc)?;
        }
        Ok(())
    }
}
