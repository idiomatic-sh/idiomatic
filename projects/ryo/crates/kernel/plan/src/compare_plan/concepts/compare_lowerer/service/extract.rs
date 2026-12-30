//! Whole-program Stage-1 `extract` plan lowering.

use super::super::super::super::errors::ComparePlanError;
use super::super::super::super::types::{ExtractPlan, RelationSchema};
use super::super::schema::PlanTextSlice;
use super::super::types::{ExtractAccum, ExtractCtx};
use super::CompareLowererService;
use crate::pattern_lower::interface::PatternLowerServicePort;
use instrumentation::Instruments;
use ryo_relations::description::types::{KindVocabulary, ProviderCapabilities};
use ryo_relations::table::types::Count;
use ryo_ryoql::pattern::types::QueryProgram;
use std::collections::{BTreeMap, BTreeSet};
use std::ops::ControlFlow;

impl<PL, I> CompareLowererService<PL, I>
where
    PL: PatternLowerServicePort,
    I: Instruments,
{
    /// Lower all Stage-1 `extract` clauses in `program` into a validated `ExtractPlan`.
    pub(super) fn lower_extract_plan(
        &self,
        program: &QueryProgram,
        vocabulary: &KindVocabulary,
        node_count: Count,
        hosted_schemas: &[RelationSchema],
        capabilities: ProviderCapabilities,
    ) -> Result<ExtractPlan, ComparePlanError> {
        let mut hosted_names = BTreeSet::new();
        let mut dup_hosted = ControlFlow::Continue(());
        for hosted in hosted_schemas {
            if !hosted_names.insert(PlanTextSlice(hosted.name.as_ref())) {
                dup_hosted = ControlFlow::Break(&hosted.name);
                break;
            }
        }
        if let ControlFlow::Break(name) = dup_hosted {
            return Err(ComparePlanError::DuplicateRelation(name.clone()));
        }
        if program.extract_clauses.is_empty() {
            return Ok(ExtractPlan {
                clauses: Vec::new(),
                schemas: Vec::new(),
            });
        }
        let ctx = ExtractCtx {
            program,
            vocabulary,
            node_count,
            capabilities,
        };
        let mut acc = ExtractAccum {
            clauses: Vec::with_capacity(program.extract_clauses.len()),
            schema_by_rel: BTreeMap::new(),
            extracted_order: Vec::with_capacity(program.extract_clauses.len()),
        };
        for written in &program.extract_clauses {
            self.lower_one_extract(ctx, written, &hosted_names, &mut acc)?;
        }
        let schemas = acc
            .extracted_order
            .into_iter()
            .filter_map(|name| acc.schema_by_rel.get(&name).cloned())
            .collect();
        Ok(ExtractPlan {
            clauses: acc.clauses,
            schemas,
        })
    }
}
