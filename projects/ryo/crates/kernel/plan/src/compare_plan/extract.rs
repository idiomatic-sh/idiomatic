//! Lower Stage-1 `match ...; extract <relation> (col = expr, ...);` clauses into `ExtractPlan`.

mod clause;
mod column;

use self::clause::lower_one_extract;
use super::errors::ComparePlanError;
use super::types::{
    ExtractClause, ExtractColumnPlan, ExtractPlan, RelationColumnSchema, RelationSchema,
};
use crate::pattern_plan::types::MatchClause;
use ryo_relations::description::types::{KindVocabulary, ProviderCapabilities};
use ryo_ryoql::pattern::types::QueryProgram;
use ryo_ryoql::query_tokens::types::WordText;
use ryo_table::table::types::Count;
use std::collections::{BTreeMap, BTreeSet};
use std::ops::ControlFlow;

/// Read-only lowering context threaded through Stage-1 extraction lowering helpers.
#[derive(Clone, Copy)]
struct ExtractCtx<'a> {
    /// Parsed and parameter-substituted query program.
    program: &'a QueryProgram,
    /// Target language grammar vocabulary.
    vocabulary: &'a KindVocabulary,
    /// Number of AST node kinds preceding token kinds in `vocabulary`.
    node_count: Count,
    /// Target provider's compile-time capability contract.
    capabilities: ProviderCapabilities,
}

/// Mutable accumulators threaded through Stage-1 extraction lowering.
struct ExtractAccum {
    /// Lowered Stage-1 extraction clauses.
    clauses: Vec<ExtractClause>,
    /// Deduplicated relation schemas keyed by relation name.
    schema_by_rel: BTreeMap<WordText, RelationSchema>,
    /// Deterministic declaration order of extracted relations.
    extracted_order: Vec<WordText>,
}

impl ExtractAccum {
    /// Validate schema consistency and append one lowered `ExtractClause`.
    fn record_clause(
        &mut self,
        matcher: MatchClause,
        relation: &WordText,
        columns: Vec<ExtractColumnPlan>,
    ) -> Result<(), ComparePlanError> {
        let derived = RelationSchema {
            name: relation.clone(),
            columns: columns
                .iter()
                .map(|col| RelationColumnSchema {
                    name: col.name.clone(),
                    cell_type: col.cell_type,
                })
                .collect(),
        };
        if let Some(existing) = self.schema_by_rel.get(relation) {
            if existing.columns != derived.columns {
                return Err(ComparePlanError::SchemaMismatch(relation.clone()));
            }
        } else {
            drop(self.schema_by_rel.insert(relation.clone(), derived));
        }
        if !self.extracted_order.contains(relation) {
            self.extracted_order.push(relation.clone());
        }
        self.clauses.push(ExtractClause {
            matcher,
            relation: relation.clone(),
            columns,
        });
        Ok(())
    }
}

/// Lower all Stage-1 `extract` clauses in `program` into an `ExtractPlan` validated against `capabilities`.
pub(super) fn lower_extract_plan_with_capabilities(
    program: &QueryProgram,
    vocabulary: &KindVocabulary,
    node_count: Count,
    hosted_schemas: &[RelationSchema],
    capabilities: ProviderCapabilities,
) -> Result<ExtractPlan, ComparePlanError> {
    let mut hosted_names = BTreeSet::new();
    let mut dup_hosted = ControlFlow::Continue(());
    for hosted in hosted_schemas {
        if !hosted_names.insert(hosted.name.as_ref()) {
            dup_hosted = ControlFlow::Break(&hosted.name);
            break;
        }
    }
    if let ControlFlow::Break(name) = dup_hosted {
        return Err(ComparePlanError::DuplicateRelation(name.clone()));
    }
    if program.extract_clauses.is_empty() {
        return Ok(ExtractPlan::empty());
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
        lower_one_extract(ctx, written, &hosted_names, &mut acc)?;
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

/// Borrowed reader allowing `validate_query_with_capabilities` to accept `&impl PatternServicePort` directly.
pub(super) struct BorrowedParserReader<'a, P>(pub(super) &'a P);

impl<P: ryo_ryoql::pattern::interface::PatternServicePort>
    ryo_ryoql::pattern::interface::PatternServicePort for BorrowedParserReader<'_, P>
{
    fn parse(
        &self,
        source: ryo_ryoql::query_tokens::types::QueryView<'_>,
    ) -> Result<ryo_ryoql::pattern::types::MatchRule, ryo_ryoql::pattern::types::PatternError> {
        self.0.parse(source)
    }

    fn parse_program(
        &self,
        source: ryo_ryoql::query_tokens::types::QueryView<'_>,
    ) -> Result<QueryProgram, ryo_ryoql::pattern::types::PatternError> {
        self.0.parse_program(source)
    }
}
