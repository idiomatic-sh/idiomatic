//! Iterative decoder for Stage-2 `CompareValueExpr` expression trees.

use crate::constants;
use crate::decode::atoms::codec as atoms;
use crate::errors;
use crate::types::{StarlarkItemCount, WireTag, WireText};
use ryo::query::{ColumnName, CompareValueExpr, LiteralText, QueryCaptureName, QueryRegex};
use ryo_bindings::BindingError;
use starlark::values::Value;
use starlark::values::dict::DictRef;

/// Unary `CompareValueExpr` constructors applied once their operand is decoded.
enum CmpUnaryKind {
    /// Regex capture group 1 extraction.
    Capture(QueryRegex),
    /// Lowercase text transform.
    Lower,
    /// Exact prefix removal.
    StripPrefix(LiteralText),
    /// Exact suffix removal.
    StripSuffix(LiteralText),
    /// Unicode character count.
    CharLen,
    /// Natural sort key transform.
    NaturalKey,
}

/// Binary `CompareValueExpr` constructors applied once both operands are decoded.
enum CmpBinaryKind {
    /// String concatenation.
    Concat,
    /// Checked integer sum.
    Add,
    /// Checked integer difference.
    Subtract,
}

/// Explicit stack frame for iterative `CompareValueExpr` decoding.
enum CmpValueTask<'v> {
    /// Decode one Starlark `CompareValueExpr` dict.
    Decode(Value<'v>),
    /// Assemble a unary `CompareValueExpr`.
    BuildUnary(CmpUnaryKind),
    /// Assemble a binary `CompareValueExpr`.
    BuildBinary(CmpBinaryKind),
    /// Assemble an N-ary `CompareValueExpr::Tuple`.
    BuildTuple(StarlarkItemCount),
}

/// Result of attempting to decode a leaf `CompareValueExpr`.
enum CmpLeafDispatch {
    /// Leaf value was pushed onto `values`.
    Handled,
    /// Tag requires compound work-stack dispatch.
    Compound,
}

/// Stateful iterative worklist decoding arbitrarily nested `CompareValueExpr` trees.
struct CompareValueDecoder<'v> {
    /// Pending decode and assembly frames.
    work: Vec<CmpValueTask<'v>>,
    /// Completed `CompareValueExpr` stack.
    values: Vec<CompareValueExpr>,
}

impl<'v> CompareValueDecoder<'v> {
    /// Seed a decoder with one root `CompareValueExpr` Starlark value.
    fn new(root: Value<'v>) -> Self {
        let mut work = Vec::with_capacity(8);
        work.push(CmpValueTask::Decode(root));
        Self {
            work,
            values: Vec::with_capacity(8),
        }
    }

    /// Pop the top completed `CompareValueExpr` or fail closed on underflow.
    fn pop_value(&mut self) -> Result<CompareValueExpr, BindingError> {
        match self.values.pop() {
            Some(val) => Ok(val),
            None => Err(errors::invalid_export(constants::ERR_STACK_IMBALANCE)),
        }
    }

    /// Attempt to decode a leaf `CompareValueExpr` directly onto `self.values`.
    fn try_decode_leaf(
        &mut self,
        dict: &DictRef<'v>,
        tag: WireText<'v>,
    ) -> Result<CmpLeafDispatch, BindingError> {
        let ctx = constants::CTX_CMP_VALUE;
        let leaf = match WireTag(tag.0) {
            constants::TAG_CMP_COL => CompareValueExpr::Column {
                alias: QueryCaptureName::from(
                    atoms::field_text(dict, constants::KEY_ALIAS, ctx)?.0,
                ),
                column: ColumnName::from(atoms::field_text(dict, constants::KEY_COLUMN, ctx)?.0),
            },
            constants::TAG_CMP_TEXT => CompareValueExpr::Text(LiteralText::from(
                atoms::field_text(dict, constants::KEY_VALUE, ctx)?.0,
            )),
            constants::TAG_CMP_NUM => {
                CompareValueExpr::Number(atoms::field_int(dict, constants::KEY_VALUE, ctx)?)
            }
            constants::TAG_CMP_TEXT_SET => {
                CompareValueExpr::TextSet(atoms::decode_text_list::<LiteralText>(
                    atoms::field_value(dict, constants::KEY_VALUES, ctx)?,
                    ctx,
                )?)
            }
            constants::TAG_CMP_NUM_SET => CompareValueExpr::NumberSet(atoms::decode_int_list(
                atoms::field_value(dict, constants::KEY_VALUES, ctx)?,
                ctx,
            )?),
            constants::TAG_CMP_TUPLE_SET => CompareValueExpr::TupleSet(atoms::decode_tuple_set(
                atoms::field_value(dict, constants::KEY_ROWS, ctx)?,
                ctx,
            )?),
            _ => return Ok(CmpLeafDispatch::Compound),
        };
        self.values.push(leaf);
        Ok(CmpLeafDispatch::Handled)
    }

    /// Push child tasks for a compound `CompareValueExpr` onto `self.work`.
    fn push_compound(&mut self, dict: &DictRef<'v>, tag: WireText<'v>) -> Result<(), BindingError> {
        let ctx = constants::CTX_CMP_VALUE;
        match WireTag(tag.0) {
            constants::TAG_CMP_TUPLE => {
                let list =
                    atoms::require_list(atoms::field_value(dict, constants::KEY_ITEMS, ctx)?, ctx)?;
                self.work
                    .push(CmpValueTask::BuildTuple(StarlarkItemCount(list.len())));
                self.work.extend(
                    list.content()
                        .iter()
                        .rev()
                        .copied()
                        .map(CmpValueTask::Decode),
                );
            }
            constants::TAG_CMP_CONCAT | constants::TAG_CMP_ADD | constants::TAG_CMP_SUB => {
                let op = if WireTag(tag.0) == constants::TAG_CMP_CONCAT {
                    CmpBinaryKind::Concat
                } else if WireTag(tag.0) == constants::TAG_CMP_ADD {
                    CmpBinaryKind::Add
                } else {
                    CmpBinaryKind::Subtract
                };
                self.work.push(CmpValueTask::BuildBinary(op));
                self.work.push(CmpValueTask::Decode(atoms::field_value(
                    dict,
                    constants::KEY_B,
                    ctx,
                )?));
                self.work.push(CmpValueTask::Decode(atoms::field_value(
                    dict,
                    constants::KEY_A,
                    ctx,
                )?));
            }
            _ => {
                let kind = match WireTag(tag.0) {
                    constants::TAG_CMP_CAPTURE => CmpUnaryKind::Capture(QueryRegex::from(
                        atoms::field_text(dict, constants::KEY_PATTERN, ctx)?.0,
                    )),
                    constants::TAG_CMP_LOWER => CmpUnaryKind::Lower,
                    constants::TAG_CMP_STRIP_PREFIX => CmpUnaryKind::StripPrefix(
                        LiteralText::from(atoms::field_text(dict, constants::KEY_VALUE, ctx)?.0),
                    ),
                    constants::TAG_CMP_STRIP_SUFFIX => CmpUnaryKind::StripSuffix(
                        LiteralText::from(atoms::field_text(dict, constants::KEY_VALUE, ctx)?.0),
                    ),
                    constants::TAG_CMP_CHAR_LEN => CmpUnaryKind::CharLen,
                    constants::TAG_CMP_NATURAL_KEY => CmpUnaryKind::NaturalKey,
                    _ => return Err(errors::unexpected_text(ctx, tag)),
                };
                self.work.push(CmpValueTask::BuildUnary(kind));
                self.work.push(CmpValueTask::Decode(atoms::field_value(
                    dict,
                    constants::KEY_EXPR,
                    ctx,
                )?));
            }
        }
        Ok(())
    }

    /// Execute the iterative worklist until the root `CompareValueExpr` is assembled.
    fn run(mut self) -> Result<CompareValueExpr, BindingError> {
        while let Some(task) = self.work.pop() {
            match task {
                CmpValueTask::Decode(val) => {
                    let dict = atoms::require_dict(val, constants::CTX_CMP_VALUE)?;
                    let tag = atoms::require_tag(&dict, constants::CTX_CMP_VALUE)?;
                    if matches!(self.try_decode_leaf(&dict, tag)?, CmpLeafDispatch::Compound) {
                        self.push_compound(&dict, tag)?;
                    }
                }
                CmpValueTask::BuildUnary(kind) => {
                    let child = Box::new(self.pop_value()?);
                    let built = match kind {
                        CmpUnaryKind::Capture(re) => CompareValueExpr::Capture(child, re),
                        CmpUnaryKind::Lower => CompareValueExpr::Lower(child),
                        CmpUnaryKind::StripPrefix(prefix) => {
                            CompareValueExpr::StripPrefix(child, prefix)
                        }
                        CmpUnaryKind::StripSuffix(suffix) => {
                            CompareValueExpr::StripSuffix(child, suffix)
                        }
                        CmpUnaryKind::CharLen => CompareValueExpr::CharLen(child),
                        CmpUnaryKind::NaturalKey => CompareValueExpr::NaturalKey(child),
                    };
                    self.values.push(built);
                }
                CmpValueTask::BuildBinary(kind) => {
                    let right = Box::new(self.pop_value()?);
                    let left = Box::new(self.pop_value()?);
                    let built = match kind {
                        CmpBinaryKind::Concat => CompareValueExpr::Concat(left, right),
                        CmpBinaryKind::Add => CompareValueExpr::Add(left, right),
                        CmpBinaryKind::Subtract => CompareValueExpr::Subtract(left, right),
                    };
                    self.values.push(built);
                }
                CmpValueTask::BuildTuple(arity) => {
                    let Some(split_at) = self.values.len().checked_sub(arity.0) else {
                        return Err(errors::invalid_export(constants::ERR_STACK_IMBALANCE));
                    };
                    let items = self.values.split_off(split_at);
                    self.values.push(CompareValueExpr::Tuple(items));
                }
            }
        }
        let result = self.pop_value()?;
        if !self.values.is_empty() {
            return Err(errors::invalid_export(constants::ERR_STACK_IMBALANCE));
        }
        Ok(result)
    }
}

/// Iteratively decode one `CompareValueExpr` from a prelude-constructed Starlark dict.
pub(crate) fn decode_compare_value(val: Value<'_>) -> Result<CompareValueExpr, BindingError> {
    CompareValueDecoder::new(val).run()
}
