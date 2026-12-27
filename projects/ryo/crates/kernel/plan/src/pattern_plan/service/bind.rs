//! Binding of one concrete non-disjunctive expanded clause into a vocabulary-bound `MatchClause`.

use super::shape::bind_expanded_clause;
use super::{BoundClauseSlots, RuleDefs};
use crate::pattern_plan::concepts::expand::schema::ExpandedShapes;
use crate::pattern_plan::types::PatternFault;
use rustc_hash::FxHashSet;
use ryo_relations::description::types::{KindVocabulary, MultiValuedFields};
use ryo_ryoql::pattern::types::{ConstDefinition, ConstValue, WrittenClause};
use ryo_ryoql::query_tokens::types::WordText;
use ryo_table::table::types::Count;

/// Validate one `const` definition's shape and absence of unresolved params.
pub(super) fn validate_const(constant: &ConstDefinition) -> Result<(), PatternFault> {
    let valid = match &constant.value {
        ConstValue::Words(words) => !words.is_empty(),
        ConstValue::Tuples(rows) => rows.first().is_some_and(|first_row| {
            first_row.len() >= 2 && rows.iter().all(|row| row.len() == first_row.len())
        }),
        ConstValue::Param(name) => return Err(PatternFault::Definition(name.clone())),
    };
    if !valid {
        return Err(PatternFault::Element);
    }
    Ok(())
}

/// Expand disjunctive patterns/`contains_self` and bind every resulting concrete clause.
pub(super) fn expand_and_bind_clause(
    defs: RuleDefs<'_>,
    clause: &WrittenClause,
    extra_slots: &[WordText],
    vocabulary: &KindVocabulary,
    node_count: Count,
    multi_valued_fields: MultiValuedFields,
) -> Result<Vec<BoundClauseSlots>, PatternFault> {
    let mut active = FxHashSet::default();
    let ExpandedShapes(expanded_roots) = ExpandedShapes::try_from((
        &clause.root,
        defs.patterns,
        vocabulary,
        node_count,
        &mut active,
    ))?;
    let mut bound_clauses = Vec::with_capacity(expanded_roots.len());
    for expanded_root in &expanded_roots {
        bound_clauses.push(bind_expanded_clause(
            defs,
            clause,
            extra_slots,
            expanded_root,
            vocabulary,
            node_count,
            multi_valued_fields,
        )?);
    }
    Ok(bound_clauses)
}
