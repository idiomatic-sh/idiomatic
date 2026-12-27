//! Lower Stage-2 `compare ... where ...; emit ...;` clauses against extracted and hosted relation schemas.

mod expr;

use self::expr::{CompareEnv, ExprDomain, expr_domain, lower_comparison, lower_expr};
use super::errors::ComparePlanError;
use super::service::join_check::validate_compare_clause_joins;
use super::types::{
    CompareBindingPlan, CompareCellType, CompareClause, CompareColumnRef, CompareDistinct,
    CompareEmitAnchor, CompareEmitField, CompareExpr, ComparePlan, ComparePredicate,
    RelationSchema,
};
use crate::pattern_plan::types::Comparison;
use ryo_ryoql::pattern::types::{
    ConstDefinition, WrittenCompareBinding, WrittenCompareClause, WrittenCompareEmitField,
    WrittenComparePredicate, WrittenDistinctSpec, WrittenEmitColumn, WrittenOptionalPredicate,
    WrittenValue,
};
use ryo_ryoql::query_tokens::types::WordText;
use ryo_table::table::types::Count;
use std::collections::{BTreeMap, BTreeSet};
use std::ops::ControlFlow;

/// Push a correlated subquery binding onto `env.bindings`.
fn push_subquery_binding(
    binding: &WrittenCompareBinding,
    env: &mut CompareEnv<'_>,
) -> Result<(), ComparePlanError> {
    let schema = env.relation(&binding.relation)?;
    env.bindings.push((binding.alias.clone(), schema));
    Ok(())
}

/// Validate and prepare a `count(...)` subquery header, pushing its inner binding onto `env`.
fn prepare_count_predicate<'a>(
    binding: &'a WrittenCompareBinding,
    distinct: &WrittenDistinctSpec,
    operator: &WordText,
    rhs: &WrittenValue,
    env: &mut CompareEnv<'_>,
) -> Result<LowerPredWork<'a>, ComparePlanError> {
    let schema = env.relation(&binding.relation)?;
    let lowered_distinct = match distinct {
        WrittenDistinctSpec::AllRows => CompareDistinct::AllRows,
        WrittenDistinctSpec::DistinctColumn(col_name) => {
            let Some(col_idx) = schema.columns.iter().position(|col| col.name == *col_name) else {
                return Err(ComparePlanError::UnknownColumn(col_name.clone()));
            };
            CompareDistinct::Column(Count::from(col_idx))
        }
    };
    let lowered_rhs = lower_expr(rhs, env)?;
    if expr_domain(&lowered_rhs) != ExprDomain::Number {
        return Err(ComparePlanError::InvalidExpression);
    }
    let cmp = match operator.as_ref() {
        "=" => Comparison::Equal,
        "!=" => Comparison::Unequal,
        "<" => Comparison::Less,
        "<=" => Comparison::AtMost,
        ">" => Comparison::Greater,
        ">=" => Comparison::AtLeast,
        _ => return Err(ComparePlanError::InvalidExpression),
    };
    env.bindings.push((binding.alias.clone(), schema));
    Ok(LowerPredWork::BuildCount {
        relation: &binding.relation,
        distinct: lowered_distinct,
        comparison: cmp,
        rhs: lowered_rhs,
    })
}

/// Build a lowered `NotExists` predicate after popping its inner binding.
fn finish_not_exists(relation: &WordText, predicate: ComparePredicate) -> ComparePredicate {
    ComparePredicate::NotExists {
        relation: relation.clone(),
        predicate: Box::new(predicate),
    }
}

/// Build a lowered `Exists` predicate after popping its inner binding.
fn finish_exists(relation: &WordText, predicate: ComparePredicate) -> ComparePredicate {
    ComparePredicate::Exists {
        relation: relation.clone(),
        predicate: Box::new(predicate),
    }
}

/// Build a lowered `Count` predicate after popping its inner binding.
fn finish_count_predicate(
    relation: &WordText,
    distinct: CompareDistinct,
    predicate: ComparePredicate,
    comparison: Comparison,
    rhs: CompareExpr,
) -> ComparePredicate {
    ComparePredicate::Count {
        relation: relation.clone(),
        distinct,
        predicate: Box::new(predicate),
        comparison,
        rhs,
    }
}

/// Lower one `cyclic(edge_rel, src_col, dst_col, from_expr, to_expr)` predicate.
fn lower_cyclic_predicate(
    edge_relation: &WordText,
    src_column: &WordText,
    dst_column: &WordText,
    from_expr: &WrittenValue,
    to_expr: &WrittenValue,
    env: &CompareEnv<'_>,
) -> Result<ComparePredicate, ComparePlanError> {
    let schema = env.relation(edge_relation)?;
    let Some((src_idx, src_col)) = schema
        .columns
        .iter()
        .enumerate()
        .find(|(_, col)| col.name == *src_column)
    else {
        return Err(ComparePlanError::UnknownColumn(src_column.clone()));
    };
    let Some((dst_idx, dst_col)) = schema
        .columns
        .iter()
        .enumerate()
        .find(|(_, col)| col.name == *dst_column)
    else {
        return Err(ComparePlanError::UnknownColumn(dst_column.clone()));
    };
    let from_lowered = lower_expr(from_expr, env)?;
    let to_lowered = lower_expr(to_expr, env)?;
    let edge_dom = ExprDomain::from(src_col.cell_type);
    if edge_dom != ExprDomain::from(dst_col.cell_type)
        || expr_domain(&from_lowered) != edge_dom
        || expr_domain(&to_lowered) != edge_dom
    {
        return Err(ComparePlanError::InvalidExpression);
    }
    Ok(ComparePredicate::Cyclic {
        edge_relation: edge_relation.clone(),
        src_column: Count::from(src_idx),
        dst_column: Count::from(dst_idx),
        from_expr: from_lowered,
        to_expr: to_lowered,
    })
}

/// Worklist step for iterative post-order Stage-2 predicate lowering.
enum LowerPredWork<'a> {
    /// Descend into a `WrittenComparePredicate`.
    Visit(&'a WrittenComparePredicate),
    /// Descend into a `WrittenOptionalPredicate`.
    VisitOpt(&'a WrittenOptionalPredicate),
    /// Combine the top two lowered predicates into `And`.
    BuildAnd,
    /// Combine the top two lowered predicates into `Or`.
    BuildOr,
    /// Pop the inner binding and build a `NotExists` predicate.
    BuildNotExists(&'a WordText),
    /// Pop the inner binding and build an `Exists` predicate.
    BuildExists(&'a WordText),
    /// Pop the inner binding and build a `Count` predicate.
    BuildCount {
        /// Scanned relation name.
        relation: &'a WordText,
        /// Lowered distinct specification.
        distinct: CompareDistinct,
        /// Comparison operator against `rhs`.
        comparison: Comparison,
        /// Lowered numeric right-hand expression.
        rhs: CompareExpr,
    },
}

/// Enqueue or lower one `WrittenComparePredicate` node during iterative traversal.
fn visit_written_predicate<'a>(
    cur: &'a WrittenComparePredicate,
    env: &mut CompareEnv<'_>,
    work: &mut Vec<LowerPredWork<'a>>,
    results: &mut Vec<ComparePredicate>,
) -> Result<(), ComparePlanError> {
    match cur {
        WrittenComparePredicate::And(lhs, rhs) => {
            work.push(LowerPredWork::BuildAnd);
            work.push(LowerPredWork::Visit(rhs));
            work.push(LowerPredWork::Visit(lhs));
        }
        WrittenComparePredicate::Or(lhs, rhs) => {
            work.push(LowerPredWork::BuildOr);
            work.push(LowerPredWork::Visit(rhs));
            work.push(LowerPredWork::Visit(lhs));
        }
        WrittenComparePredicate::Compare(comp) => {
            results.push(ComparePredicate::Compare(lower_comparison(comp, env)?));
        }
        WrittenComparePredicate::NotExists { binding, predicate } => {
            push_subquery_binding(binding, env)?;
            work.push(LowerPredWork::BuildNotExists(&binding.relation));
            work.push(LowerPredWork::VisitOpt(predicate));
        }
        WrittenComparePredicate::Exists { binding, predicate } => {
            push_subquery_binding(binding, env)?;
            work.push(LowerPredWork::BuildExists(&binding.relation));
            work.push(LowerPredWork::VisitOpt(predicate));
        }
        WrittenComparePredicate::Count {
            binding,
            distinct,
            predicate,
            operator,
            rhs,
        } => {
            let build = prepare_count_predicate(binding, distinct, operator, rhs, env)?;
            work.push(build);
            work.push(LowerPredWork::VisitOpt(predicate));
        }
        WrittenComparePredicate::Cyclic {
            edge_relation,
            src_column,
            dst_column,
            from_expr,
            to_expr,
        } => results.push(lower_cyclic_predicate(
            edge_relation,
            src_column,
            dst_column,
            from_expr,
            to_expr,
            env,
        )?),
    }
    Ok(())
}

/// Lower an optional Stage-2 predicate tree iteratively.
fn lower_opt_predicate(
    pred: &WrittenOptionalPredicate,
    env: &mut CompareEnv<'_>,
) -> Result<ComparePredicate, ComparePlanError> {
    let mut work = vec![LowerPredWork::VisitOpt(pred)];
    let mut results = Vec::new();
    while let Some(step) = work.pop() {
        match step {
            LowerPredWork::VisitOpt(WrittenOptionalPredicate::Unconditional) => {
                results.push(ComparePredicate::True);
            }
            LowerPredWork::VisitOpt(WrittenOptionalPredicate::Predicate(inner)) => {
                work.push(LowerPredWork::Visit(inner));
            }
            LowerPredWork::Visit(cur) => {
                visit_written_predicate(cur, env, &mut work, &mut results)?;
            }
            LowerPredWork::BuildAnd => {
                if let (Some(rhs), Some(lhs)) = (results.pop(), results.pop()) {
                    results.push(ComparePredicate::And(Box::new(lhs), Box::new(rhs)));
                }
            }
            LowerPredWork::BuildOr => {
                if let (Some(rhs), Some(lhs)) = (results.pop(), results.pop()) {
                    results.push(ComparePredicate::Or(Box::new(lhs), Box::new(rhs)));
                }
            }
            LowerPredWork::BuildNotExists(relation) => {
                drop(env.bindings.pop());
                if let Some(lowered) = results.pop() {
                    results.push(finish_not_exists(relation, lowered));
                }
            }
            LowerPredWork::BuildExists(relation) => {
                drop(env.bindings.pop());
                if let Some(lowered) = results.pop() {
                    results.push(finish_exists(relation, lowered));
                }
            }
            LowerPredWork::BuildCount {
                relation,
                distinct,
                comparison,
                rhs,
            } => {
                drop(env.bindings.pop());
                if let Some(lowered) = results.pop() {
                    results.push(finish_count_predicate(
                        relation, distinct, lowered, comparison, rhs,
                    ));
                }
            }
        }
    }
    results.pop().ok_or(ComparePlanError::InvalidExpression)
}

/// Resolve `emit <alias>[.<col>]` into a typed `CompareEmitAnchor`.
fn resolve_emit_anchor(
    clause: &WrittenCompareClause,
    env: &CompareEnv<'_>,
) -> Result<CompareEmitAnchor, ComparePlanError> {
    match &clause.emit_column {
        WrittenEmitColumn::Explicit(col_name) => {
            let col_ref = env.resolve_column(&clause.emit_alias, col_name)?;
            match col_ref.cell_type {
                CompareCellType::Span => Ok(CompareEmitAnchor::SpanColumn(col_ref)),
                CompareCellType::File | CompareCellType::Text => {
                    Ok(CompareEmitAnchor::FileColumn(col_ref))
                }
                CompareCellType::Number => Err(ComparePlanError::InvalidExpression),
            }
        }
        WrittenEmitColumn::Implicit => {
            let Some((binding_idx, (_, schema))) = env
                .bindings
                .iter()
                .enumerate()
                .find(|(_, (alias, _))| *alias == clause.emit_alias)
            else {
                return Err(ComparePlanError::UnknownAlias(clause.emit_alias.clone()));
            };
            if let Some((col_idx, _)) = schema
                .columns
                .iter()
                .enumerate()
                .find(|(_, col)| col.cell_type == CompareCellType::Span)
            {
                return Ok(CompareEmitAnchor::SpanColumn(CompareColumnRef {
                    binding: Count::from(binding_idx),
                    column: Count::from(col_idx),
                    cell_type: CompareCellType::Span,
                }));
            }
            if let Some((col_idx, col)) = schema
                .columns
                .iter()
                .enumerate()
                .find(|(_, col)| col.cell_type == CompareCellType::File)
            {
                return Ok(CompareEmitAnchor::FileColumn(CompareColumnRef {
                    binding: Count::from(binding_idx),
                    column: Count::from(col_idx),
                    cell_type: col.cell_type,
                }));
            }
            if let Some((col_idx, col)) = schema.columns.iter().enumerate().find(|(_, col)| {
                col.name.as_ref() == "file" && col.cell_type == CompareCellType::Text
            }) {
                return Ok(CompareEmitAnchor::FileColumn(CompareColumnRef {
                    binding: Count::from(binding_idx),
                    column: Count::from(col_idx),
                    cell_type: col.cell_type,
                }));
            }
            Err(ComparePlanError::InvalidExpression)
        }
    }
}

/// Validate and bind one `WrittenCompareBinding` into `env`.
fn lower_compare_binding<'a>(
    binding: &'a WrittenCompareBinding,
    seen_aliases: &mut BTreeSet<&'a str>,
    env: &mut CompareEnv<'a>,
) -> Result<CompareBindingPlan, ComparePlanError> {
    if !seen_aliases.insert(binding.alias.as_ref()) {
        return Err(ComparePlanError::DuplicateAlias(binding.alias.clone()));
    }
    let schema = env.relation(&binding.relation)?;
    env.bindings.push((binding.alias.clone(), schema));
    Ok(CompareBindingPlan {
        alias: binding.alias.clone(),
        relation: binding.relation.clone(),
    })
}

/// Validate and lower one `WrittenCompareEmitField`.
fn lower_emit_field<'a>(
    field: &'a WrittenCompareEmitField,
    seen_fields: &mut BTreeSet<&'a str>,
    env: &CompareEnv<'_>,
) -> Result<CompareEmitField, ComparePlanError> {
    if !seen_fields.insert(field.name.as_ref()) {
        return Err(ComparePlanError::DuplicateColumn(field.name.clone()));
    }
    let expr = lower_expr(&field.value, env)?;
    if matches!(
        expr,
        CompareExpr::TextSet(_)
            | CompareExpr::NumberSet(_)
            | CompareExpr::TupleSet(_)
            | CompareExpr::Tuple(_)
    ) {
        return Err(ComparePlanError::InvalidExpression);
    }
    Ok(CompareEmitField {
        name: field.name.clone(),
        expr,
    })
}

/// Lower one Stage-2 `WrittenCompareClause` against `schemas` and `consts`.
fn lower_compare_clause<'a>(
    written: &'a WrittenCompareClause,
    schemas: &'a BTreeMap<&'a str, &'a RelationSchema>,
    consts: &'a [ConstDefinition],
) -> Result<CompareClause, ComparePlanError> {
    if written.bindings.is_empty() {
        return Err(ComparePlanError::InvalidExpression);
    }
    let mut env = CompareEnv {
        schemas,
        consts,
        bindings: Vec::with_capacity(written.bindings.len()),
    };
    let mut seen_aliases = BTreeSet::new();
    let mut binding_plans = Vec::with_capacity(written.bindings.len());
    for binding in &written.bindings {
        binding_plans.push(lower_compare_binding(binding, &mut seen_aliases, &mut env)?);
    }
    let predicate = lower_opt_predicate(&written.predicate, &mut env)?;
    let anchor = resolve_emit_anchor(written, &env)?;
    let mut seen_fields = BTreeSet::new();
    let mut fields = Vec::with_capacity(written.emit_fields.len());
    for field in &written.emit_fields {
        fields.push(lower_emit_field(field, &mut seen_fields, &env)?);
    }
    let lowered = CompareClause {
        bindings: binding_plans,
        predicate,
        anchor,
        fields,
    };
    validate_compare_clause_joins(&lowered)?;
    Ok(lowered)
}

/// Lower all Stage-2 `compare` clauses against the combined hosted and extracted relation schemas.
pub(super) fn lower_compare_plan(
    clauses: &[WrittenCompareClause],
    consts: &[ConstDefinition],
    hosted_schemas: &[RelationSchema],
    extracted_schemas: &[RelationSchema],
) -> Result<ComparePlan, ComparePlanError> {
    if clauses.is_empty() {
        return Ok(ComparePlan::empty());
    }
    let mut schemas: BTreeMap<&str, &RelationSchema> = BTreeMap::new();
    let mut dup_rel = ControlFlow::Continue(());
    for schema in hosted_schemas.iter().chain(extracted_schemas.iter()) {
        if schemas.insert(schema.name.as_ref(), schema).is_some() {
            dup_rel = ControlFlow::Break(&schema.name);
            break;
        }
    }
    if let ControlFlow::Break(name) = dup_rel {
        return Err(ComparePlanError::DuplicateRelation(name.clone()));
    }
    let mut lowered_clauses = Vec::with_capacity(clauses.len());
    for written in clauses {
        lowered_clauses.push(lower_compare_clause(written, &schemas, consts)?);
    }
    Ok(ComparePlan {
        clauses: lowered_clauses,
    })
}
