//! Stage-2 binding environment, static expression domains, and leaf lowering helpers.

use super::super::errors::ComparePlanError;
use super::super::service::regex_check::validate_text_regex;
use super::super::types::{
    CompareBindingPlan, CompareCellType, CompareColumnRef, CompareDistinct, CompareEmitAnchor,
    CompareEmitField, CompareExpr, ComparePredicate, RelationSchema,
};
use super::expr::{StripSide, lower_expr};
use crate::pattern_plan::types::Comparison;
use ryo_ryoql::pattern::types::{
    ConstDefinition, ConstValue, NumberSet, TupleWordSet, WordSet, WrittenCompareBinding,
    WrittenCompareClause, WrittenCompareEmitField, WrittenDistinctSpec, WrittenEmitColumn,
    WrittenValue,
};
use ryo_ryoql::query_tokens::types::WordText;
use ryo_table::table::types::Count;
use std::collections::BTreeMap;

/// Static expression value domain in Stage-2 `compare` queries.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum ExprDomain {
    /// Text or file path string.
    TextLike,
    /// Signed 64-bit integer.
    Number,
    /// File-qualified byte span.
    Span,
    /// Fixed-arity tuple of scalars.
    Tuple(usize),
}

impl From<CompareCellType> for ExprDomain {
    fn from(cell: CompareCellType) -> Self {
        match cell {
            CompareCellType::Text | CompareCellType::File => Self::TextLike,
            CompareCellType::Number => Self::Number,
            CompareCellType::Span => Self::Span,
        }
    }
}

/// Resolve the static domain of a lowered `CompareExpr`.
pub(super) fn expr_domain(expr: &CompareExpr) -> ExprDomain {
    match expr {
        CompareExpr::Column(col_ref) => ExprDomain::from(col_ref.cell_type),
        CompareExpr::Text(_)
        | CompareExpr::TextSet(_)
        | CompareExpr::Concat(..)
        | CompareExpr::Capture(..)
        | CompareExpr::Lower(_)
        | CompareExpr::StripPrefix(..)
        | CompareExpr::StripSuffix(..)
        | CompareExpr::NaturalKey(_) => ExprDomain::TextLike,
        CompareExpr::Number(_)
        | CompareExpr::NumberSet(_)
        | CompareExpr::CharLen(_)
        | CompareExpr::Add(..)
        | CompareExpr::Subtract(..) => ExprDomain::Number,
        CompareExpr::Tuple(items) => ExprDomain::Tuple(items.len()),
        CompareExpr::TupleSet(rows) => ExprDomain::Tuple(rows.first().map_or(0_usize, Vec::len)),
    }
}

/// Validated `count(...)` header prepared before visiting the inner subquery predicate.
pub(super) struct PreparedCount<'a> {
    /// Scanned relation name.
    pub(super) relation: &'a WordText,
    /// Lowered distinct specification.
    pub(super) distinct: CompareDistinct,
    /// Comparison operator against `rhs`.
    pub(super) comparison: Comparison,
    /// Lowered numeric right-hand expression.
    pub(super) rhs: CompareExpr,
}

/// Active binding scope during Stage-2 lowering.
pub(super) struct CompareEnv<'a> {
    /// All known relations (hosted + Stage-1 extracted).
    pub(super) schemas: &'a BTreeMap<&'a str, &'a RelationSchema>,
    /// Declared `const` aliases available in the query.
    pub(super) consts: &'a [ConstDefinition],
    /// Ordered visible bindings (`alias -> (binding_index, schema)`).
    pub(super) bindings: Vec<(WordText, &'a RelationSchema)>,
}

impl<'a> CompareEnv<'a> {
    /// Look up a relation schema by name.
    pub(super) fn relation(&self, name: &WordText) -> Result<&'a RelationSchema, ComparePlanError> {
        self.schemas
            .get(name.as_ref())
            .copied()
            .ok_or_else(|| ComparePlanError::UnknownRelation(name.clone()))
    }

    /// Resolve `alias.column` in the active binding scope.
    pub(super) fn resolve_column(
        &self,
        alias: &WordText,
        column: &WordText,
    ) -> Result<CompareColumnRef, ComparePlanError> {
        let Some((binding_idx, (_, schema))) = self
            .bindings
            .iter()
            .enumerate()
            .rev()
            .find(|(_, (name, _))| name == alias)
        else {
            return Err(ComparePlanError::UnknownAlias(alias.clone()));
        };
        let Some((col_idx, col_schema)) = schema
            .columns
            .iter()
            .enumerate()
            .find(|(_, col)| col.name == *column)
        else {
            return Err(ComparePlanError::UnknownColumn(column.clone()));
        };
        Ok(CompareColumnRef {
            binding: Count::from(binding_idx),
            column: Count::from(col_idx),
            cell_type: col_schema.cell_type,
        })
    }

    /// Resolve a `WordSet` against `consts`.
    fn resolve_word_set(&self, set: &WordSet) -> Result<Vec<WordText>, ComparePlanError> {
        match set {
            WordSet::Literal(items) => Ok(items.clone()),
            WordSet::Const(name) => {
                let def = self
                    .consts
                    .iter()
                    .find(|item| item.name == *name)
                    .ok_or_else(|| ComparePlanError::UnknownConst(name.clone()))?;
                let ConstValue::Words(items) = &def.value else {
                    return Err(ComparePlanError::InvalidExpression);
                };
                Ok(items.clone())
            }
            WordSet::Param(name) => Err(ComparePlanError::UndeclaredParam(name.clone())),
        }
    }

    /// Resolve a `TupleWordSet` against `consts`.
    fn resolve_tuple_set(
        &self,
        set: &TupleWordSet,
    ) -> Result<Vec<Vec<WordText>>, ComparePlanError> {
        let rows = match set {
            TupleWordSet::Literal(items) => items,
            TupleWordSet::Const(name) => {
                let def = self
                    .consts
                    .iter()
                    .find(|item| item.name == *name)
                    .ok_or_else(|| ComparePlanError::UnknownConst(name.clone()))?;
                let ConstValue::Tuples(items) = &def.value else {
                    return Err(ComparePlanError::InvalidExpression);
                };
                items
            }
        };
        let Some(first) = rows.first() else {
            return Err(ComparePlanError::InvalidExpression);
        };
        if first.len() < 2 || rows.iter().any(|row| row.len() != first.len()) {
            return Err(ComparePlanError::InvalidExpression);
        }
        Ok(rows.clone())
    }

    /// Lower a non-compound leaf `WrittenValue`.
    pub(super) fn lower_expr_leaf(
        &self,
        value: &WrittenValue,
    ) -> Result<CompareExpr, ComparePlanError> {
        match value {
            WrittenValue::Property(alias, column) => {
                Ok(CompareExpr::Column(self.resolve_column(alias, column)?))
            }
            WrittenValue::Bytes(word) => Ok(CompareExpr::Text(word.clone())),
            WrittenValue::Number(num) => Ok(CompareExpr::Number(*num)),
            WrittenValue::ByteSet(set) => Ok(CompareExpr::TextSet(self.resolve_word_set(set)?)),
            WrittenValue::NumberSet(NumberSet::Literal(items)) => {
                Ok(CompareExpr::NumberSet(items.clone()))
            }
            WrittenValue::NumberSet(NumberSet::Param(name)) | WrittenValue::Param(name) => {
                Err(ComparePlanError::UndeclaredParam(name.clone()))
            }
            WrittenValue::TupleSet(set) => Ok(CompareExpr::TupleSet(self.resolve_tuple_set(set)?)),
            WrittenValue::Path(_)
            | WrittenValue::Tuple(_)
            | WrittenValue::Add(..)
            | WrittenValue::Subtract(..)
            | WrittenValue::Call(..) => Err(ComparePlanError::InvalidExpression),
        }
    }

    /// Bind one top-level `WrittenCompareBinding` into `self.bindings`.
    pub(super) fn bind_compare_relation(
        &mut self,
        binding: &WrittenCompareBinding,
    ) -> Result<CompareBindingPlan, ComparePlanError> {
        let schema = self.relation(&binding.relation)?;
        self.bindings.push((binding.alias.clone(), schema));
        Ok(CompareBindingPlan {
            alias: binding.alias.clone(),
            relation: binding.relation.clone(),
        })
    }

    /// Lower one `WrittenCompareEmitField` against `self`.
    pub(super) fn lower_emit_field(
        &self,
        field: &WrittenCompareEmitField,
    ) -> Result<CompareEmitField, ComparePlanError> {
        let expr = lower_expr(&field.value, self)?;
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

    /// Push a correlated subquery binding onto `self.bindings`.
    pub(super) fn push_subquery_binding(
        &mut self,
        binding: &WrittenCompareBinding,
    ) -> Result<(), ComparePlanError> {
        let schema = self.relation(&binding.relation)?;
        self.bindings.push((binding.alias.clone(), schema));
        Ok(())
    }

    /// Validate and prepare a `count(...)` subquery header, pushing its inner binding onto `self`.
    pub(super) fn prepare_count_predicate<'b>(
        &mut self,
        binding: &'b WrittenCompareBinding,
        distinct: &WrittenDistinctSpec,
        operator: &WordText,
        rhs: &WrittenValue,
    ) -> Result<PreparedCount<'b>, ComparePlanError> {
        let schema = self.relation(&binding.relation)?;
        let lowered_distinct = match distinct {
            WrittenDistinctSpec::AllRows => CompareDistinct::AllRows,
            WrittenDistinctSpec::DistinctColumn(col_name) => {
                let Some(col_idx) = schema.columns.iter().position(|col| col.name == *col_name)
                else {
                    return Err(ComparePlanError::UnknownColumn(col_name.clone()));
                };
                CompareDistinct::Column(Count::from(col_idx))
            }
        };
        let lowered_rhs = lower_expr(rhs, self)?;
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
        self.bindings.push((binding.alias.clone(), schema));
        Ok(PreparedCount {
            relation: &binding.relation,
            distinct: lowered_distinct,
            comparison: cmp,
            rhs: lowered_rhs,
        })
    }

    /// Lower one `cyclic(edge_rel, src_col, dst_col, from_expr, to_expr)` predicate.
    pub(super) fn lower_cyclic_predicate(
        &self,
        edge_relation: &WordText,
        src_column: &WordText,
        dst_column: &WordText,
        from_expr: &WrittenValue,
        to_expr: &WrittenValue,
    ) -> Result<ComparePredicate, ComparePlanError> {
        let schema = self.relation(edge_relation)?;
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
        let from_lowered = lower_expr(from_expr, self)?;
        let to_lowered = lower_expr(to_expr, self)?;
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

    /// Resolve `emit <alias>[.<col>]` into a typed `CompareEmitAnchor`.
    pub(super) fn resolve_emit_anchor(
        &self,
        clause: &WrittenCompareClause,
    ) -> Result<CompareEmitAnchor, ComparePlanError> {
        match &clause.emit_column {
            WrittenEmitColumn::Explicit(col_name) => {
                let col_ref = self.resolve_column(&clause.emit_alias, col_name)?;
                match col_ref.cell_type {
                    CompareCellType::Span => Ok(CompareEmitAnchor::SpanColumn(col_ref)),
                    CompareCellType::File | CompareCellType::Text => {
                        Ok(CompareEmitAnchor::FileColumn(col_ref))
                    }
                    CompareCellType::Number => Err(ComparePlanError::InvalidExpression),
                }
            }
            WrittenEmitColumn::Implicit => {
                let Some((binding_idx, (_, schema))) = self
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
}

/// Validate and wrap a text-like expression in `CompareExpr::Capture`.
pub(super) fn finish_capture_expr(
    input: CompareExpr,
    pattern: &WordText,
) -> Result<CompareExpr, ComparePlanError> {
    if expr_domain(&input) != ExprDomain::TextLike {
        return Err(ComparePlanError::InvalidExpression);
    }
    validate_text_regex(pattern.as_ref())?;
    Ok(CompareExpr::Capture(Box::new(input), pattern.clone()))
}

/// Wrap a text-like expression in `CompareExpr::StripPrefix` or `CompareExpr::StripSuffix`.
pub(super) fn finish_strip_expr(
    input: CompareExpr,
    affix: &WordText,
    side: StripSide,
) -> Result<CompareExpr, ComparePlanError> {
    if expr_domain(&input) != ExprDomain::TextLike {
        return Err(ComparePlanError::InvalidExpression);
    }
    Ok(match side {
        StripSide::Prefix => CompareExpr::StripPrefix(Box::new(input), affix.clone()),
        StripSide::Suffix => CompareExpr::StripSuffix(Box::new(input), affix.clone()),
    })
}

/// Build a lowered `NotExists` predicate after popping its inner binding.
pub(super) fn finish_not_exists_pred(
    relation: &WordText,
    predicate: ComparePredicate,
) -> ComparePredicate {
    ComparePredicate::NotExists {
        relation: relation.clone(),
        predicate: Box::new(predicate),
    }
}

/// Build a lowered `Exists` predicate after popping its inner binding.
pub(super) fn finish_exists_pred(
    relation: &WordText,
    predicate: ComparePredicate,
) -> ComparePredicate {
    ComparePredicate::Exists {
        relation: relation.clone(),
        predicate: Box::new(predicate),
    }
}

/// Verify every element in `items` has `ExprDomain::TextLike`.
pub(super) fn validate_all_text_items(items: &[CompareExpr]) -> Result<(), ComparePlanError> {
    for item in items {
        if expr_domain(item) != ExprDomain::TextLike {
            return Err(ComparePlanError::InvalidExpression);
        }
    }
    Ok(())
}

/// Build a lowered `Count` predicate after popping its inner binding.
pub(super) fn finish_count_pred(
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
