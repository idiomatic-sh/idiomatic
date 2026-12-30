//! Iterative decoder for Stage-2 `ComparePredSpec` and `CompareClauseSpec`.

use crate::constants;
use crate::decode::atoms::codec as atoms;
use crate::decode::atoms::schema::{DecodedFactComparison, DecodedOrderComparison};
use crate::decode::compare_value as cmp_val;
use crate::errors;
use crate::types::{OptionalValue, WireTag};
use ryo::query::{
    ColumnName, CompareBindingSpec, CompareClauseSpec, CompareDistinctSpec, CompareEmitAnchorSpec,
    CompareEmitFieldSpec, ComparePredSpec, CompareValueExpr, OrderComparison, QueryCaptureName,
    QueryRelationName,
};
use ryo_bindings::BindingError;
use starlark::values::Value;
use starlark::values::dict::DictRef;
use starlark::values::list::ListRef;
use starlark::values::tuple::TupleRef;

/// Binary logical predicate operator applied once both children are decoded.
enum CmpBoolOp {
    /// Logical conjunction (`And`).
    And,
    /// Logical disjunction (`Or`).
    Or,
}

/// Correlated subquery quantifier kind.
enum SubqueryKind {
    /// Correlated semijoin (`Exists`).
    Exists,
    /// Correlated antijoin (`NotExists`).
    NotExists,
}

/// Explicit stack frame for iterative `ComparePredSpec` decoding.
enum CmpPredTask<'v> {
    /// Decode one Starlark `ComparePredSpec` dict.
    Decode(Value<'v>),
    /// Assemble `ComparePredSpec::And` or `ComparePredSpec::Or`.
    BuildBool(CmpBoolOp),
    /// Assemble `ComparePredSpec::Exists` or `ComparePredSpec::NotExists`.
    BuildSubquery {
        /// Semijoin vs antijoin quantifier.
        kind: SubqueryKind,
        /// Inner relation binding.
        binding: CompareBindingSpec,
    },
    /// Assemble `ComparePredSpec::Count`.
    BuildCount {
        /// Inner relation binding.
        binding: CompareBindingSpec,
        /// All rows vs distinct column selector.
        distinct: CompareDistinctSpec,
        /// Numeric comparison operator.
        comparison: OrderComparison,
        /// Right-hand numeric expression.
        rhs: CompareValueExpr,
    },
}

/// Decode one `CompareBindingSpec` dict (`binding(alias, relation)`).
pub(crate) fn decode_compare_binding(val: Value<'_>) -> Result<CompareBindingSpec, BindingError> {
    let ctx = constants::CTX_CMP_BINDING;
    let dict = atoms::require_dict(val, ctx)?;
    atoms::expect_tag(&dict, constants::TAG_CMP_BINDING, ctx)?;
    Ok(CompareBindingSpec {
        alias: QueryCaptureName::from(atoms::field_text(&dict, constants::KEY_ALIAS, ctx)?.0),
        relation: QueryRelationName::from(
            atoms::field_text(&dict, constants::KEY_RELATION, ctx)?.0,
        ),
    })
}

/// Stateful iterative worklist decoding arbitrarily nested `ComparePredSpec` trees.
struct ComparePredDecoder<'v> {
    /// Pending decode and assembly frames.
    work: Vec<CmpPredTask<'v>>,
    /// Completed `ComparePredSpec` stack.
    preds: Vec<ComparePredSpec>,
}

impl<'v> ComparePredDecoder<'v> {
    /// Seed a decoder with one root `ComparePredSpec` Starlark value.
    fn new(root: Value<'v>) -> Self {
        let mut work = Vec::with_capacity(8);
        work.push(CmpPredTask::Decode(root));
        Self {
            work,
            preds: Vec::with_capacity(8),
        }
    }

    /// Pop the top completed `ComparePredSpec` or fail closed on underflow.
    fn pop_pred(&mut self) -> Result<ComparePredSpec, BindingError> {
        match self.preds.pop() {
            Some(pred) => Ok(pred),
            None => Err(errors::invalid_export(constants::ERR_STACK_IMBALANCE)),
        }
    }

    /// Push a `cmp_count` build task and its inner predicate decode task.
    fn push_count(&mut self, dict: &DictRef<'v>) -> Result<(), BindingError> {
        let ctx = constants::CTX_CMP_PRED;
        let binding =
            decode_compare_binding(atoms::field_value(dict, constants::KEY_BINDING, ctx)?)?;
        let distinct = match atoms::optional_field(dict, constants::KEY_DISTINCT) {
            OptionalValue::Absent => CompareDistinctSpec::AllRows,
            OptionalValue::Present(col_val) => CompareDistinctSpec::DistinctColumn(
                ColumnName::from(atoms::require_text(col_val, ctx)?.0),
            ),
        };
        let comparison =
            DecodedOrderComparison::try_from(atoms::field_text(dict, constants::KEY_OP, ctx)?)?.0;
        let rhs =
            cmp_val::decode_compare_value(atoms::field_value(dict, constants::KEY_RHS, ctx)?)?;
        let inner = atoms::field_value(dict, constants::KEY_PRED, ctx)?;
        self.work.push(CmpPredTask::BuildCount {
            binding,
            distinct,
            comparison,
            rhs,
        });
        self.work.push(CmpPredTask::Decode(inner));
        Ok(())
    }

    /// Expand one Starlark `ComparePredSpec` dict onto the work or operand stack.
    fn step_decode(&mut self, val: Value<'v>) -> Result<(), BindingError> {
        let ctx = constants::CTX_CMP_PRED;
        let dict = atoms::require_dict(val, ctx)?;
        let tag = atoms::require_tag(&dict, ctx)?;
        match WireTag(tag.0) {
            constants::TAG_CMP_TRUE => self.preds.push(ComparePredSpec::True),
            constants::TAG_CMP_AND | constants::TAG_CMP_OR => {
                let op = if WireTag(tag.0) == constants::TAG_CMP_AND {
                    CmpBoolOp::And
                } else {
                    CmpBoolOp::Or
                };
                self.work.push(CmpPredTask::BuildBool(op));
                self.work.push(CmpPredTask::Decode(atoms::field_value(
                    &dict,
                    constants::KEY_B,
                    ctx,
                )?));
                self.work.push(CmpPredTask::Decode(atoms::field_value(
                    &dict,
                    constants::KEY_A,
                    ctx,
                )?));
            }
            constants::TAG_CMP_COND => {
                let left = cmp_val::decode_compare_value(atoms::field_value(
                    &dict,
                    constants::KEY_LEFT,
                    ctx,
                )?)?;
                let comparison = DecodedFactComparison::try_from(atoms::field_text(
                    &dict,
                    constants::KEY_OP,
                    ctx,
                )?)?
                .0;
                let right = cmp_val::decode_compare_value(atoms::field_value(
                    &dict,
                    constants::KEY_RIGHT,
                    ctx,
                )?)?;
                self.preds.push(ComparePredSpec::Compare {
                    left,
                    comparison,
                    right,
                });
            }
            constants::TAG_CMP_EXISTS | constants::TAG_CMP_NOT_EXISTS => {
                let kind = if WireTag(tag.0) == constants::TAG_CMP_EXISTS {
                    SubqueryKind::Exists
                } else {
                    SubqueryKind::NotExists
                };
                let binding = decode_compare_binding(atoms::field_value(
                    &dict,
                    constants::KEY_BINDING,
                    ctx,
                )?)?;
                let inner = atoms::field_value(&dict, constants::KEY_PRED, ctx)?;
                self.work.push(CmpPredTask::BuildSubquery { kind, binding });
                self.work.push(CmpPredTask::Decode(inner));
            }
            constants::TAG_CMP_COUNT => self.push_count(&dict)?,
            constants::TAG_CMP_CYCLIC => {
                let edge_relation = QueryRelationName::from(
                    atoms::field_text(&dict, constants::KEY_EDGE_RELATION, ctx)?.0,
                );
                let src_column =
                    ColumnName::from(atoms::field_text(&dict, constants::KEY_SRC, ctx)?.0);
                let dst_column =
                    ColumnName::from(atoms::field_text(&dict, constants::KEY_DST, ctx)?.0);
                let from_expr = cmp_val::decode_compare_value(atoms::field_value(
                    &dict,
                    constants::KEY_FROM_EXPR,
                    ctx,
                )?)?;
                let to_expr = cmp_val::decode_compare_value(atoms::field_value(
                    &dict,
                    constants::KEY_TO_EXPR,
                    ctx,
                )?)?;
                self.preds.push(ComparePredSpec::Cyclic {
                    edge_relation,
                    src_column,
                    dst_column,
                    from_expr,
                    to_expr,
                });
            }
            _ => return Err(errors::unexpected_text(ctx, tag)),
        }
        Ok(())
    }

    /// Execute the iterative worklist until the root `ComparePredSpec` is assembled.
    fn run(mut self) -> Result<ComparePredSpec, BindingError> {
        while let Some(task) = self.work.pop() {
            match task {
                CmpPredTask::Decode(val) => self.step_decode(val)?,
                CmpPredTask::BuildBool(op) => {
                    let right = Box::new(self.pop_pred()?);
                    let left = Box::new(self.pop_pred()?);
                    let built = match op {
                        CmpBoolOp::And => ComparePredSpec::And(left, right),
                        CmpBoolOp::Or => ComparePredSpec::Or(left, right),
                    };
                    self.preds.push(built);
                }
                CmpPredTask::BuildSubquery { kind, binding } => {
                    let predicate = Box::new(self.pop_pred()?);
                    let built = match kind {
                        SubqueryKind::Exists => ComparePredSpec::Exists { binding, predicate },
                        SubqueryKind::NotExists => {
                            ComparePredSpec::NotExists { binding, predicate }
                        }
                    };
                    self.preds.push(built);
                }
                CmpPredTask::BuildCount {
                    binding,
                    distinct,
                    comparison,
                    rhs,
                } => {
                    let predicate = Box::new(self.pop_pred()?);
                    self.preds.push(ComparePredSpec::Count {
                        binding,
                        distinct,
                        predicate,
                        comparison,
                        rhs,
                    });
                }
            }
        }
        let result = self.pop_pred()?;
        if !self.preds.is_empty() {
            return Err(errors::invalid_export(constants::ERR_STACK_IMBALANCE));
        }
        Ok(result)
    }
}

/// Decode one Stage-2 payload field (`cmp_field(name, expr)` or `(name, expr)` / `[name, expr]`).
pub(crate) fn decode_compare_emit_field(
    val: Value<'_>,
) -> Result<CompareEmitFieldSpec, BindingError> {
    let ctx = constants::CTX_CMP_FIELD;
    if let Some(dict) = DictRef::from_value(val) {
        atoms::expect_tag(&dict, constants::TAG_CMP_FIELD, ctx)?;
        let name = ColumnName::from(atoms::field_text(&dict, constants::KEY_NAME, ctx)?.0);
        let expr =
            cmp_val::decode_compare_value(atoms::field_value(&dict, constants::KEY_EXPR, ctx)?)?;
        return Ok(CompareEmitFieldSpec { name, expr });
    }
    if let Some(tuple) = TupleRef::from_value(val) {
        if let [first, second] = tuple.content() {
            let name = ColumnName::from(atoms::require_text(*first, ctx)?.0);
            let expr = cmp_val::decode_compare_value(*second)?;
            return Ok(CompareEmitFieldSpec { name, expr });
        }
        return Err(errors::invalid_export(constants::ERR_CMP_FIELD_PAIR));
    }
    if let Some(list) = ListRef::from_value(val) {
        if let [first, second] = list.content() {
            let name = ColumnName::from(atoms::require_text(*first, ctx)?.0);
            let expr = cmp_val::decode_compare_value(*second)?;
            return Ok(CompareEmitFieldSpec { name, expr });
        }
        return Err(errors::invalid_export(constants::ERR_CMP_FIELD_PAIR));
    }
    Err(errors::invalid_export(constants::ERR_CMP_FIELD_PAIR))
}

/// Decode one Stage-2 `CompareClauseSpec` dict.
pub(crate) fn decode_compare_clause(val: Value<'_>) -> Result<CompareClauseSpec, BindingError> {
    let ctx = constants::CTX_COMPARE;
    let dict = atoms::require_dict(val, ctx)?;
    atoms::expect_tag(&dict, constants::TAG_COMPARE, ctx)?;
    let bindings_list = atoms::require_list(
        atoms::field_value(&dict, constants::KEY_BINDINGS, ctx)?,
        ctx,
    )?;
    let compare_bindings = bindings_list
        .content()
        .iter()
        .map(|&item| decode_compare_binding(item))
        .collect::<Result<Vec<CompareBindingSpec>, BindingError>>()?;
    let compare_predicate =
        ComparePredDecoder::new(atoms::field_value(&dict, constants::KEY_PREDICATE, ctx)?).run()?;
    let compare_anchor = CompareEmitAnchorSpec {
        alias: QueryCaptureName::from(
            atoms::field_text(&dict, constants::KEY_ANCHOR_ALIAS, ctx)?.0,
        ),
        column: ColumnName::from(atoms::field_text(&dict, constants::KEY_ANCHOR_COL, ctx)?.0),
    };
    let fields_list =
        atoms::require_list(atoms::field_value(&dict, constants::KEY_FIELDS, ctx)?, ctx)?;
    let compare_fields = fields_list
        .content()
        .iter()
        .map(|&item| decode_compare_emit_field(item))
        .collect::<Result<Vec<CompareEmitFieldSpec>, BindingError>>()?;
    Ok(CompareClauseSpec {
        compare_bindings,
        compare_predicate,
        compare_anchor,
        compare_fields,
    })
}
