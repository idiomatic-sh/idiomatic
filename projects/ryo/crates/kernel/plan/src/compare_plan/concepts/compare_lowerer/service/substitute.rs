//! Whole-`QueryProgram` static parameter substitution before Stage-1 or Stage-2 lowering.

use super::super::super::super::errors::ComparePlanError;
use super::super::super::super::types::{ParamValue, ParameterBindings};
use super::super::types::BoundParams;
use super::{substitute_leaf, substitute_pat, substitute_pred, substitute_val};
use ryo_ryoql::pattern::types::{
    ConstDefinition, ConstValue, PatternDefinition, QueryProgram, StepDefinition, WrittenClause,
    WrittenCompareClause, WrittenCompareEmitField, WrittenExtractClause, WrittenExtractColumn,
};

/// Substitute `$param` references in an owned `PatternDefinition`.
fn substitute_pattern_def(
    def: PatternDefinition,
    env: &BoundParams<'_>,
) -> Result<PatternDefinition, ComparePlanError> {
    Ok(PatternDefinition {
        name: def.name,
        body: substitute_pat::substitute_pattern(def.body, env)?,
        alternatives: def
            .alternatives
            .into_iter()
            .map(|alt| substitute_pat::substitute_pattern(alt, env))
            .collect::<Result<Vec<_>, ComparePlanError>>()?,
    })
}

/// Substitute `$param` references in an owned `StepDefinition`.
fn substitute_step_def(
    def: StepDefinition,
    env: &BoundParams<'_>,
) -> Result<StepDefinition, ComparePlanError> {
    Ok(StepDefinition {
        name: def.name,
        first_branch: substitute_val::substitute_wrapper_step(def.first_branch, env)?,
        alternatives: def
            .alternatives
            .into_iter()
            .map(|alt| substitute_val::substitute_wrapper_step(alt, env))
            .collect::<Result<Vec<_>, ComparePlanError>>()?,
    })
}

/// Substitute `$param` references in an owned `ConstDefinition`.
fn substitute_const_def(
    def: ConstDefinition,
    env: &BoundParams<'_>,
) -> Result<ConstDefinition, ComparePlanError> {
    let value = match def.value {
        ConstValue::Words(items) => ConstValue::Words(items),
        ConstValue::Tuples(rows) => ConstValue::Tuples(rows),
        ConstValue::Param(param) => match substitute_leaf::lookup_param(env, &param)? {
            ParamValue::TextList(items) => ConstValue::Words(items.clone()),
            ParamValue::Text(_) | ParamValue::Number(_) | ParamValue::NumberList(_) => {
                return Err(ComparePlanError::ParamTypeMismatch(param));
            }
        },
    };
    Ok(ConstDefinition {
        name: def.name,
        value,
    })
}

/// Substitute `$param` references in an owned Stage-1 `WrittenClause`.
fn substitute_match_clause(
    clause: WrittenClause,
    env: &BoundParams<'_>,
) -> Result<WrittenClause, ComparePlanError> {
    Ok(WrittenClause {
        root: substitute_pat::substitute_pattern(clause.root, env)?,
        emit: clause.emit,
        extent: clause.extent,
        conditions: clause
            .conditions
            .into_iter()
            .map(|comp| substitute_val::substitute_comparison(comp, env))
            .collect::<Result<Vec<_>, ComparePlanError>>()?,
        or_groups: substitute_val::substitute_or_groups(clause.or_groups, env)?,
        suppression: clause.suppression,
    })
}

/// Substitute `$param` references in an owned Stage-1 `WrittenExtractClause`.
fn substitute_extract_clause(
    clause: WrittenExtractClause,
    env: &BoundParams<'_>,
) -> Result<WrittenExtractClause, ComparePlanError> {
    let columns = clause
        .columns
        .into_iter()
        .map(|col| {
            Ok(WrittenExtractColumn {
                name: col.name,
                value: substitute_val::substitute_value(col.value, env)?,
            })
        })
        .collect::<Result<Vec<_>, ComparePlanError>>()?;
    Ok(WrittenExtractClause {
        root: substitute_pat::substitute_pattern(clause.root, env)?,
        conditions: clause
            .conditions
            .into_iter()
            .map(|comp| substitute_val::substitute_comparison(comp, env))
            .collect::<Result<Vec<_>, ComparePlanError>>()?,
        or_groups: substitute_val::substitute_or_groups(clause.or_groups, env)?,
        suppression: clause.suppression,
        relation: clause.relation,
        columns,
    })
}

/// Substitute `$param` references in an owned Stage-2 `WrittenCompareClause`.
fn substitute_compare_clause(
    clause: WrittenCompareClause,
    env: &BoundParams<'_>,
) -> Result<WrittenCompareClause, ComparePlanError> {
    let emit_fields = clause
        .emit_fields
        .into_iter()
        .map(|field| {
            Ok(WrittenCompareEmitField {
                name: field.name,
                value: substitute_val::substitute_value(field.value, env)?,
            })
        })
        .collect::<Result<Vec<_>, ComparePlanError>>()?;
    Ok(WrittenCompareClause {
        bindings: clause.bindings,
        predicate: substitute_pred::substitute_opt_pred(clause.predicate, env)?,
        emit_alias: clause.emit_alias,
        emit_column: clause.emit_column,
        emit_fields,
    })
}

/// Substitute all `$param` references throughout an owned `QueryProgram`.
pub(super) fn substitute_program(
    program: QueryProgram,
    bindings: &ParameterBindings,
) -> Result<QueryProgram, ComparePlanError> {
    let env = substitute_leaf::build_bound_params(program.params.as_slice(), bindings)?;
    let patterns = program
        .patterns
        .into_iter()
        .map(|def| substitute_pattern_def(def, &env))
        .collect::<Result<Vec<_>, ComparePlanError>>()?;
    let steps = program
        .steps
        .into_iter()
        .map(|def| substitute_step_def(def, &env))
        .collect::<Result<Vec<_>, ComparePlanError>>()?;
    let consts = program
        .consts
        .into_iter()
        .map(|def| substitute_const_def(def, &env))
        .collect::<Result<Vec<_>, ComparePlanError>>()?;
    let match_clauses = program
        .match_clauses
        .into_iter()
        .map(|clause| substitute_match_clause(clause, &env))
        .collect::<Result<Vec<_>, ComparePlanError>>()?;
    let extract_clauses = program
        .extract_clauses
        .into_iter()
        .map(|clause| substitute_extract_clause(clause, &env))
        .collect::<Result<Vec<_>, ComparePlanError>>()?;
    let compare_clauses = program
        .compare_clauses
        .into_iter()
        .map(|clause| substitute_compare_clause(clause, &env))
        .collect::<Result<Vec<_>, ComparePlanError>>()?;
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
