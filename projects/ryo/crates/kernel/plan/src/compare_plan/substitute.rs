//! Static parameter validation and AST substitution before structural or Stage-2 lowering.

mod leaf;
mod pred;
mod value;

use self::leaf::{BoundParams, build_sub_edge, build_sub_pattern};
use self::pred::sub_opt_pred;
use self::value::{sub_comparison, sub_or_groups, sub_value};
use super::errors::ComparePlanError;
use super::types::{ParamValue, ParameterBindings};
use crate::pattern_plan::types::PatternFault;
use ryo_ryoql::pattern::types::{
    ConstDefinition, ConstValue, NodeProperty, PatternDefinition, PatternEdge, QueryProgram,
    StepDefinition, WrapperStep, WrittenClause, WrittenCompareClause, WrittenCompareEmitField,
    WrittenExtractClause, WrittenExtractColumn, WrittenPattern,
};

/// Substitute all `$param` references in `program` into native AST constants and sets.
pub(super) fn substitute_program(
    program: QueryProgram,
    bindings: &ParameterBindings,
) -> Result<QueryProgram, ComparePlanError> {
    let env = BoundParams::validate(&program.params, bindings)?;
    let patterns = program
        .patterns
        .iter()
        .map(|def| sub_pattern_def(def, &env))
        .collect::<Result<Vec<_>, _>>()?;
    let steps = program
        .steps
        .iter()
        .map(|def| sub_step_def(def, &env))
        .collect::<Result<Vec<_>, _>>()?;
    let consts = program
        .consts
        .iter()
        .map(|def| sub_const_def(def, &env))
        .collect::<Result<Vec<_>, _>>()?;
    let match_clauses = program
        .match_clauses
        .iter()
        .map(|clause| sub_match_clause(clause, &env))
        .collect::<Result<Vec<_>, _>>()?;
    let extract_clauses = program
        .extract_clauses
        .iter()
        .map(|clause| sub_extract_clause(clause, &env))
        .collect::<Result<Vec<_>, _>>()?;
    let compare_clauses = program
        .compare_clauses
        .iter()
        .map(|clause| sub_compare_clause(clause, &env))
        .collect::<Result<Vec<_>, _>>()?;
    Ok(QueryProgram {
        params: program.params,
        patterns,
        steps,
        consts,
        match_clauses,
        extract_clauses,
        compare_clauses,
    })
}

/// Substitute parameters inside a `pattern` declaration.
fn sub_pattern_def(
    def: &PatternDefinition,
    env: &BoundParams<'_>,
) -> Result<PatternDefinition, ComparePlanError> {
    Ok(PatternDefinition {
        name: def.name.clone(),
        body: sub_pattern(&def.body, env)?,
        alternatives: def
            .alternatives
            .iter()
            .map(|alt| sub_pattern(alt, env))
            .collect::<Result<Vec<_>, _>>()?,
    })
}

/// Substitute parameters inside a `step` declaration.
fn sub_step_def(
    def: &StepDefinition,
    env: &BoundParams<'_>,
) -> Result<StepDefinition, ComparePlanError> {
    Ok(StepDefinition {
        name: def.name.clone(),
        first_branch: sub_wrapper_step(&def.first_branch, env)?,
        alternatives: def
            .alternatives
            .iter()
            .map(|alt| sub_wrapper_step(alt, env))
            .collect::<Result<Vec<_>, _>>()?,
    })
}

/// Substitute parameters inside one wrapper branch.
fn sub_wrapper_step(
    step: &WrapperStep,
    env: &BoundParams<'_>,
) -> Result<WrapperStep, ComparePlanError> {
    Ok(WrapperStep {
        kind: step.kind.clone(),
        field: step.field.clone(),
        properties: step
            .properties
            .iter()
            .map(|prop| env.sub_node_property(prop))
            .collect::<Result<Vec<_>, _>>()?,
    })
}

/// Substitute parameters inside a `const` declaration.
fn sub_const_def(
    def: &ConstDefinition,
    env: &BoundParams<'_>,
) -> Result<ConstDefinition, ComparePlanError> {
    let value = match &def.value {
        ConstValue::Words(items) => ConstValue::Words(items.clone()),
        ConstValue::Tuples(rows) => ConstValue::Tuples(rows.clone()),
        ConstValue::Param(param) => match env.lookup(param)? {
            ParamValue::TextList(items) => ConstValue::Words(items.clone()),
            ParamValue::Text(_) | ParamValue::Number(_) | ParamValue::NumberList(_) => {
                return Err(ComparePlanError::ParamTypeMismatch(param.clone()));
            }
        },
    };
    Ok(ConstDefinition {
        name: def.name.clone(),
        value,
    })
}

/// Explicit post-order stack step for iterative parameter substitution inside `WrittenPattern`.
enum SubPatternTask<'a> {
    /// Enter `pattern` and push its edges/alternatives onto the work stack.
    Enter(&'a WrittenPattern),
    /// Assemble one `PatternEdge` from the top substituted target `WrittenPattern`.
    FinishEdge(&'a PatternEdge),
    /// Assemble one `WrittenPattern` from its substituted edges and alternative branches.
    FinishPattern {
        /// Source pattern metadata (`bind`, `head`, `class`, `spatial`).
        source: &'a WrittenPattern,
        /// Substituted inline node properties.
        properties: Vec<NodeProperty>,
        /// Number of direct edges on `edges_out` belonging to this pattern.
        edge_count: usize,
        /// Number of edges in each alternative branch in original order.
        alt_lengths: Vec<usize>,
    },
}

/// Substitute parameters iteratively inside a `WrittenPattern` without call-stack recursion.
fn sub_pattern(
    tree: &WrittenPattern,
    env: &BoundParams<'_>,
) -> Result<WrittenPattern, ComparePlanError> {
    let mut work = Vec::with_capacity(8_usize);
    work.push(SubPatternTask::Enter(tree));
    let mut patterns_out: Vec<WrittenPattern> = Vec::with_capacity(8_usize);
    let mut edges_out: Vec<PatternEdge> = Vec::with_capacity(8_usize);
    while let Some(task) = work.pop() {
        match task {
            SubPatternTask::Enter(cur) => {
                let properties = cur
                    .properties
                    .iter()
                    .map(|prop| env.sub_node_property(prop))
                    .collect::<Result<Vec<_>, _>>()?;
                let alt_lengths: Vec<usize> = cur.edge_alternatives.iter().map(Vec::len).collect();
                work.push(SubPatternTask::FinishPattern {
                    source: cur,
                    properties,
                    edge_count: cur.edges.len(),
                    alt_lengths,
                });
                work.extend(
                    cur.edge_alternatives
                        .iter()
                        .rev()
                        .flat_map(|branch| branch.iter().rev())
                        .flat_map(|edge| {
                            [
                                SubPatternTask::FinishEdge(edge),
                                SubPatternTask::Enter(&edge.target),
                            ]
                        }),
                );
                work.extend(cur.edges.iter().rev().flat_map(|edge| {
                    [
                        SubPatternTask::FinishEdge(edge),
                        SubPatternTask::Enter(&edge.target),
                    ]
                }));
            }
            SubPatternTask::FinishEdge(edge) => {
                let target = patterns_out
                    .pop()
                    .ok_or(ComparePlanError::Pattern(PatternFault::Element))?;
                edges_out.push(build_sub_edge(edge, target));
            }
            SubPatternTask::FinishPattern {
                source,
                properties,
                edge_count,
                alt_lengths,
            } => {
                patterns_out.push(build_sub_pattern(
                    source,
                    properties,
                    edge_count,
                    &alt_lengths,
                    &mut edges_out,
                ));
            }
        }
    }
    patterns_out
        .pop()
        .ok_or(ComparePlanError::Pattern(PatternFault::Element))
}

/// Substitute parameters inside one Stage-1 `WrittenClause`.
fn sub_match_clause(
    clause: &WrittenClause,
    env: &BoundParams<'_>,
) -> Result<WrittenClause, ComparePlanError> {
    Ok(WrittenClause {
        root: sub_pattern(&clause.root, env)?,
        emit: clause.emit.clone(),
        extent: clause.extent.clone(),
        conditions: clause
            .conditions
            .iter()
            .map(|comp| sub_comparison(comp, env))
            .collect::<Result<Vec<_>, _>>()?,
        or_groups: sub_or_groups(&clause.or_groups, env)?,
        suppression: clause.suppression.clone(),
    })
}

/// Substitute parameters inside one Stage-1 `WrittenExtractClause`.
fn sub_extract_clause(
    clause: &WrittenExtractClause,
    env: &BoundParams<'_>,
) -> Result<WrittenExtractClause, ComparePlanError> {
    let columns = clause
        .columns
        .iter()
        .map(|col| {
            Ok(WrittenExtractColumn {
                name: col.name.clone(),
                value: sub_value(&col.value, env)?,
            })
        })
        .collect::<Result<Vec<_>, ComparePlanError>>()?;
    Ok(WrittenExtractClause {
        root: sub_pattern(&clause.root, env)?,
        conditions: clause
            .conditions
            .iter()
            .map(|comp| sub_comparison(comp, env))
            .collect::<Result<Vec<_>, _>>()?,
        or_groups: sub_or_groups(&clause.or_groups, env)?,
        suppression: clause.suppression.clone(),
        relation: clause.relation.clone(),
        columns,
    })
}

/// Substitute parameters inside one Stage-2 `WrittenCompareClause`.
fn sub_compare_clause(
    clause: &WrittenCompareClause,
    env: &BoundParams<'_>,
) -> Result<WrittenCompareClause, ComparePlanError> {
    let emit_fields = clause
        .emit_fields
        .iter()
        .map(|field| {
            Ok(WrittenCompareEmitField {
                name: field.name.clone(),
                value: sub_value(&field.value, env)?,
            })
        })
        .collect::<Result<Vec<_>, ComparePlanError>>()?;
    Ok(WrittenCompareClause {
        bindings: clause.bindings.clone(),
        predicate: sub_opt_pred(&clause.predicate, env)?,
        emit_alias: clause.emit_alias.clone(),
        emit_column: clause.emit_column.clone(),
        emit_fields,
    })
}
