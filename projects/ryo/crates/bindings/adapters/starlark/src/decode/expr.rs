//! Iterative decoders for Stage-1 `FactExpr`, `FactSeries`, `FactCondition`, and `FactDisjunction`.

use crate::constants;
use crate::decode::atoms::codec as atoms;
use crate::decode::atoms::schema::{
    DecodedFactComparison, DecodedFactProperty, DecodedFlowOccurrence, DecodedSyntaxProperty,
};
use crate::decode::tests_spec as specs;
use crate::errors;
use crate::types::{StarlarkItemCount, WireTag, WireText};
use ryo::query::{
    FactCondition, FactDisjunction, FactExpr, FactProperty, FactSeries, FlowSelectorSpec, KindName,
    LiteralText, PathQuerySpec, QueryCaptureName, QueryRegex,
};
use ryo_bindings::BindingError;
use starlark::values::Value;
use starlark::values::dict::DictRef;

/// Unary `FactExpr` constructors applied once their child expression is decoded.
enum UnaryExprKind {
    /// Remove an exact prefix.
    StripPrefix(LiteralText),
    /// Remove an exact suffix.
    StripSuffix(LiteralText),
    /// Lowercase text transform.
    Lower,
    /// Natural sort key transform.
    NaturalKey,
    /// Unicode character count.
    CharLen,
    /// Non-overlapping regex match count.
    CountMatches(QueryRegex),
    /// Distinct non-overlapping regex match count.
    DistinctMatches(QueryRegex),
    /// First value in file preorder.
    FirstInFile,
    /// Immediately preceding value in file preorder.
    PrevInFile,
    /// Count of strictly earlier equal values in file preorder.
    PriorCountInFile,
    /// Total count of equal values in the file.
    CountInFile,
}

/// Binary `FactExpr` constructors applied once both operands are decoded.
enum BinaryExprKind {
    /// String concatenation.
    Concat,
    /// Checked integer sum.
    Add,
    /// Checked integer difference.
    Subtract,
}

/// Series-consuming `FactExpr` constructors.
enum SeriesExprKind {
    /// Maximum across witnesses.
    Maximum,
    /// Distinct count across witnesses.
    DistinctCount,
}

/// Binary `FactSeries` constructors.
enum SeriesBinaryKind {
    /// Row-wise difference.
    Difference,
    /// Prior maximum by ascending key.
    PriorMax,
}

/// Explicit stack frame for mutually iterative `FactExpr` and `FactSeries` decoding.
enum ExprTask<'v> {
    /// Decode one Starlark `FactExpr` dict.
    DecodeExpr(Value<'v>),
    /// Decode one Starlark `FactSeries` dict.
    DecodeSeries(Value<'v>),
    /// Assemble a unary `FactExpr`.
    BuildUnary(UnaryExprKind),
    /// Assemble a binary `FactExpr`.
    BuildBinary(BinaryExprKind),
    /// Assemble an N-ary `FactExpr::Tuple`.
    BuildTuple(StarlarkItemCount),
    /// Assemble a series-consuming `FactExpr`.
    BuildSeriesExpr(SeriesExprKind),
    /// Assemble a binary `FactSeries`.
    BuildSeriesBinary(SeriesBinaryKind),
    /// Assemble a `FactSeries::Value`.
    BuildSeriesValue,
}

/// Result of attempting to decode a leaf `FactExpr` variant before compound dispatch.
enum LeafDispatch {
    /// The tag was handled as a leaf expression.
    Handled,
    /// The tag was not a leaf and must be dispatched as a compound expression.
    Compound,
}

/// Stateful iterative worklist decoding arbitrarily nested `FactExpr` and `FactSeries` trees.
struct ExprDecoder<'v> {
    /// Pending decode and assembly frames.
    work: Vec<ExprTask<'v>>,
    /// Completed `FactExpr` operand stack.
    exprs: Vec<FactExpr>,
    /// Completed `FactSeries` operand stack.
    series: Vec<FactSeries>,
}

impl<'v> ExprDecoder<'v> {
    /// Create a decoder seeded with one root `FactExpr` Starlark value.
    fn new(root: Value<'v>) -> Self {
        let mut work = Vec::with_capacity(8);
        work.push(ExprTask::DecodeExpr(root));
        Self {
            work,
            exprs: Vec::with_capacity(8),
            series: Vec::with_capacity(4),
        }
    }

    /// Pop the top completed `FactExpr` or fail closed on stack underflow.
    fn pop_expr(&mut self) -> Result<FactExpr, BindingError> {
        match self.exprs.pop() {
            Some(expr) => Ok(expr),
            None => Err(errors::invalid_export(constants::ERR_STACK_IMBALANCE)),
        }
    }

    /// Pop the top completed `FactSeries` or fail closed on stack underflow.
    fn pop_series(&mut self) -> Result<FactSeries, BindingError> {
        match self.series.pop() {
            Some(item) => Ok(item),
            None => Err(errors::invalid_export(constants::ERR_STACK_IMBALANCE)),
        }
    }

    /// Attempt to decode a leaf `FactExpr` directly onto `self.exprs`.
    fn try_decode_leaf(
        &mut self,
        dict: &DictRef<'v>,
        tag: WireText<'v>,
    ) -> Result<LeafDispatch, BindingError> {
        let ctx = constants::CTX_FACT_EXPR;
        let leaf = match WireTag(tag.0) {
            constants::TAG_EXPR_READ => FactExpr::Read(
                QueryCaptureName::from(atoms::field_text(dict, constants::KEY_CAPTURE, ctx)?.0),
                DecodedFactProperty::try_from(atoms::field_text(dict, constants::KEY_PROP, ctx)?)?
                    .0,
            ),
            constants::TAG_EXPR_FACT => FactExpr::Read(
                QueryCaptureName::from(atoms::field_text(dict, constants::KEY_CAPTURE, ctx)?.0),
                FactProperty::Fact(
                    DecodedSyntaxProperty::try_from(atoms::field_text(
                        dict,
                        constants::KEY_PROP,
                        ctx,
                    )?)?
                    .0,
                ),
            ),
            constants::TAG_EXPR_TEXT => FactExpr::Text(LiteralText::from(
                atoms::field_text(dict, constants::KEY_VALUE, ctx)?.0,
            )),
            constants::TAG_EXPR_TEXT_SET => {
                FactExpr::TextSet(atoms::decode_text_list::<LiteralText>(
                    atoms::field_value(dict, constants::KEY_VALUES, ctx)?,
                    ctx,
                )?)
            }
            constants::TAG_EXPR_NUM => {
                FactExpr::Number(atoms::field_int(dict, constants::KEY_VALUE, ctx)?)
            }
            constants::TAG_EXPR_TUPLE_SET => FactExpr::TupleSet(atoms::decode_tuple_set(
                atoms::field_value(dict, constants::KEY_ROWS, ctx)?,
                ctx,
            )?),
            constants::TAG_EXPR_BETWEEN => FactExpr::Between(
                QueryCaptureName::from(atoms::field_text(dict, constants::KEY_A, ctx)?.0),
                QueryCaptureName::from(atoms::field_text(dict, constants::KEY_B, ctx)?.0),
            ),
            constants::TAG_EXPR_LEADING_GAP => FactExpr::LeadingGap(QueryCaptureName::from(
                atoms::field_text(dict, constants::KEY_CAPTURE, ctx)?.0,
            )),
            constants::TAG_EXPR_TRAILING_GAP => FactExpr::TrailingGap(QueryCaptureName::from(
                atoms::field_text(dict, constants::KEY_CAPTURE, ctx)?.0,
            )),
            constants::TAG_EXPR_ANCESTOR_COUNT => FactExpr::AncestorCount(
                QueryCaptureName::from(atoms::field_text(dict, constants::KEY_CAPTURE, ctx)?.0),
                atoms::decode_text_list::<KindName>(
                    atoms::field_value(dict, constants::KEY_KINDS, ctx)?,
                    ctx,
                )?,
            ),
            constants::TAG_EXPR_CHILD_COUNT => FactExpr::ChildCount(
                QueryCaptureName::from(atoms::field_text(dict, constants::KEY_CAPTURE, ctx)?.0),
                atoms::decode_text_list::<KindName>(
                    atoms::field_value(dict, constants::KEY_KINDS, ctx)?,
                    ctx,
                )?,
            ),
            constants::TAG_EXPR_PATH_VOID => FactExpr::Path(PathQuerySpec::Void),
            constants::TAG_EXPR_PATH_BEFORE => FactExpr::Path(PathQuerySpec::Before {
                targets: atoms::decode_text_list::<KindName>(
                    atoms::field_value(dict, constants::KEY_TARGETS, ctx)?,
                    ctx,
                )?,
                child: KindName::from(atoms::field_text(dict, constants::KEY_CHILD, ctx)?.0),
                parent: KindName::from(atoms::field_text(dict, constants::KEY_PARENT, ctx)?.0),
            }),
            constants::TAG_EXPR_PATH_COUNT => {
                let test = DecodedFlowOccurrence::try_from(atoms::field_text(
                    dict,
                    constants::KEY_TEST,
                    ctx,
                )?)?
                .0;
                let sel_list = atoms::require_list(
                    atoms::field_value(dict, constants::KEY_SELECTORS, ctx)?,
                    ctx,
                )?;
                let selectors = sel_list
                    .content()
                    .iter()
                    .map(|&item| specs::decode_flow_selector(item))
                    .collect::<Result<Vec<FlowSelectorSpec>, BindingError>>()?;
                FactExpr::Path(PathQuerySpec::Count { test, selectors })
            }
            _ => return Ok(LeafDispatch::Compound),
        };
        self.exprs.push(leaf);
        Ok(LeafDispatch::Handled)
    }

    /// Decode a unary `FactExpr` operator kind from its tag and dict fields.
    fn decode_unary_kind(
        dict: &DictRef<'v>,
        tag: WireText<'v>,
    ) -> Result<UnaryExprKind, BindingError> {
        let ctx = constants::CTX_FACT_EXPR;
        match WireTag(tag.0) {
            constants::TAG_EXPR_STRIP_PREFIX => Ok(UnaryExprKind::StripPrefix(LiteralText::from(
                atoms::field_text(dict, constants::KEY_VALUE, ctx)?.0,
            ))),
            constants::TAG_EXPR_STRIP_SUFFIX => Ok(UnaryExprKind::StripSuffix(LiteralText::from(
                atoms::field_text(dict, constants::KEY_VALUE, ctx)?.0,
            ))),
            constants::TAG_EXPR_LOWER => Ok(UnaryExprKind::Lower),
            constants::TAG_EXPR_NATURAL_KEY => Ok(UnaryExprKind::NaturalKey),
            constants::TAG_EXPR_CHAR_LEN => Ok(UnaryExprKind::CharLen),
            constants::TAG_EXPR_COUNT_MATCHES => Ok(UnaryExprKind::CountMatches(QueryRegex::from(
                atoms::field_text(dict, constants::KEY_PATTERN, ctx)?.0,
            ))),
            constants::TAG_EXPR_DISTINCT_MATCHES => Ok(UnaryExprKind::DistinctMatches(
                QueryRegex::from(atoms::field_text(dict, constants::KEY_PATTERN, ctx)?.0),
            )),
            constants::TAG_EXPR_FIRST_IN_FILE => Ok(UnaryExprKind::FirstInFile),
            constants::TAG_EXPR_PREV_IN_FILE => Ok(UnaryExprKind::PrevInFile),
            constants::TAG_EXPR_PRIOR_COUNT_IN_FILE => Ok(UnaryExprKind::PriorCountInFile),
            constants::TAG_EXPR_COUNT_IN_FILE => Ok(UnaryExprKind::CountInFile),
            _ => Err(errors::unexpected_text(ctx, tag)),
        }
    }

    /// Push child tasks for a compound `FactExpr` variant onto `self.work`.
    fn push_compound_expr(
        &mut self,
        dict: &DictRef<'v>,
        tag: WireText<'v>,
    ) -> Result<(), BindingError> {
        let ctx = constants::CTX_FACT_EXPR;
        match WireTag(tag.0) {
            constants::TAG_EXPR_TUPLE => {
                let list =
                    atoms::require_list(atoms::field_value(dict, constants::KEY_ITEMS, ctx)?, ctx)?;
                self.work
                    .push(ExprTask::BuildTuple(StarlarkItemCount(list.len())));
                self.work.extend(
                    list.content()
                        .iter()
                        .rev()
                        .copied()
                        .map(ExprTask::DecodeExpr),
                );
            }
            constants::TAG_EXPR_CONCAT | constants::TAG_EXPR_ADD | constants::TAG_EXPR_SUB => {
                let op = if WireTag(tag.0) == constants::TAG_EXPR_CONCAT {
                    BinaryExprKind::Concat
                } else if WireTag(tag.0) == constants::TAG_EXPR_ADD {
                    BinaryExprKind::Add
                } else {
                    BinaryExprKind::Subtract
                };
                self.work.push(ExprTask::BuildBinary(op));
                self.work.push(ExprTask::DecodeExpr(atoms::field_value(
                    dict,
                    constants::KEY_B,
                    ctx,
                )?));
                self.work.push(ExprTask::DecodeExpr(atoms::field_value(
                    dict,
                    constants::KEY_A,
                    ctx,
                )?));
            }
            constants::TAG_EXPR_MAXIMUM | constants::TAG_EXPR_DISTINCT_COUNT => {
                let kind = if WireTag(tag.0) == constants::TAG_EXPR_MAXIMUM {
                    SeriesExprKind::Maximum
                } else {
                    SeriesExprKind::DistinctCount
                };
                self.work.push(ExprTask::BuildSeriesExpr(kind));
                self.work.push(ExprTask::DecodeSeries(atoms::field_value(
                    dict,
                    constants::KEY_SERIES,
                    ctx,
                )?));
            }
            _ => {
                let kind = Self::decode_unary_kind(dict, tag)?;
                self.work.push(ExprTask::BuildUnary(kind));
                self.work.push(ExprTask::DecodeExpr(atoms::field_value(
                    dict,
                    constants::KEY_EXPR,
                    ctx,
                )?));
            }
        }
        Ok(())
    }

    /// Expand one Starlark `FactSeries` dict onto the operand or work stack.
    fn step_decode_series(&mut self, val: Value<'v>) -> Result<(), BindingError> {
        let ctx = constants::CTX_FACT_SERIES;
        let dict = atoms::require_dict(val, ctx)?;
        let tag = atoms::require_tag(&dict, ctx)?;
        match WireTag(tag.0) {
            constants::TAG_SERIES_START => {
                let cap = QueryCaptureName::from(
                    atoms::field_text(&dict, constants::KEY_CAPTURE, ctx)?.0,
                );
                self.series.push(FactSeries::Start(cap));
            }
            constants::TAG_SERIES_COL => {
                let cap = QueryCaptureName::from(
                    atoms::field_text(&dict, constants::KEY_CAPTURE, ctx)?.0,
                );
                let prop = DecodedSyntaxProperty::try_from(atoms::field_text(
                    &dict,
                    constants::KEY_PROP,
                    ctx,
                )?)?
                .0;
                self.series.push(FactSeries::Column(cap, prop));
            }
            constants::TAG_SERIES_DIFF => {
                self.work
                    .push(ExprTask::BuildSeriesBinary(SeriesBinaryKind::Difference));
                self.work.push(ExprTask::DecodeSeries(atoms::field_value(
                    &dict,
                    constants::KEY_B,
                    ctx,
                )?));
                self.work.push(ExprTask::DecodeSeries(atoms::field_value(
                    &dict,
                    constants::KEY_A,
                    ctx,
                )?));
            }
            constants::TAG_SERIES_PRIOR_MAX => {
                self.work
                    .push(ExprTask::BuildSeriesBinary(SeriesBinaryKind::PriorMax));
                self.work.push(ExprTask::DecodeSeries(atoms::field_value(
                    &dict,
                    constants::KEY_B,
                    ctx,
                )?));
                self.work.push(ExprTask::DecodeSeries(atoms::field_value(
                    &dict,
                    constants::KEY_A,
                    ctx,
                )?));
            }
            constants::TAG_SERIES_VALUE => {
                self.work.push(ExprTask::BuildSeriesValue);
                self.work.push(ExprTask::DecodeExpr(atoms::field_value(
                    &dict,
                    constants::KEY_EXPR,
                    ctx,
                )?));
            }
            _ => return Err(errors::unexpected_text(ctx, tag)),
        }
        Ok(())
    }

    /// Execute the iterative worklist until the root `FactExpr` is assembled.
    fn run(mut self) -> Result<FactExpr, BindingError> {
        while let Some(task) = self.work.pop() {
            match task {
                ExprTask::DecodeExpr(val) => {
                    let dict = atoms::require_dict(val, constants::CTX_FACT_EXPR)?;
                    let tag = atoms::require_tag(&dict, constants::CTX_FACT_EXPR)?;
                    if matches!(self.try_decode_leaf(&dict, tag)?, LeafDispatch::Compound) {
                        self.push_compound_expr(&dict, tag)?;
                    }
                }
                ExprTask::DecodeSeries(val) => self.step_decode_series(val)?,
                ExprTask::BuildUnary(kind) => {
                    let child = Box::new(self.pop_expr()?);
                    let built = match kind {
                        UnaryExprKind::StripPrefix(prefix) => FactExpr::StripPrefix(child, prefix),
                        UnaryExprKind::StripSuffix(suffix) => FactExpr::StripSuffix(child, suffix),
                        UnaryExprKind::Lower => FactExpr::Lower(child),
                        UnaryExprKind::NaturalKey => FactExpr::NaturalKey(child),
                        UnaryExprKind::CharLen => FactExpr::CharLen(child),
                        UnaryExprKind::CountMatches(re) => FactExpr::CountMatches(child, re),
                        UnaryExprKind::DistinctMatches(re) => FactExpr::DistinctMatches(child, re),
                        UnaryExprKind::FirstInFile => FactExpr::FirstInFile(child),
                        UnaryExprKind::PrevInFile => FactExpr::PrevInFile(child),
                        UnaryExprKind::PriorCountInFile => FactExpr::PriorCountInFile(child),
                        UnaryExprKind::CountInFile => FactExpr::CountInFile(child),
                    };
                    self.exprs.push(built);
                }
                ExprTask::BuildBinary(kind) => {
                    let right = Box::new(self.pop_expr()?);
                    let left = Box::new(self.pop_expr()?);
                    let built = match kind {
                        BinaryExprKind::Concat => FactExpr::Concat(left, right),
                        BinaryExprKind::Add => FactExpr::Add(left, right),
                        BinaryExprKind::Subtract => FactExpr::Subtract(left, right),
                    };
                    self.exprs.push(built);
                }
                ExprTask::BuildTuple(arity) => {
                    let Some(split_at) = self.exprs.len().checked_sub(arity.0) else {
                        return Err(errors::invalid_export(constants::ERR_STACK_IMBALANCE));
                    };
                    let items = self.exprs.split_off(split_at);
                    self.exprs.push(FactExpr::Tuple(items));
                }
                ExprTask::BuildSeriesExpr(kind) => {
                    let series = self.pop_series()?;
                    let built = match kind {
                        SeriesExprKind::Maximum => FactExpr::Maximum(series),
                        SeriesExprKind::DistinctCount => FactExpr::DistinctCount(series),
                    };
                    self.exprs.push(built);
                }
                ExprTask::BuildSeriesBinary(kind) => {
                    let right = Box::new(self.pop_series()?);
                    let left = Box::new(self.pop_series()?);
                    let built = match kind {
                        SeriesBinaryKind::Difference => FactSeries::Difference(left, right),
                        SeriesBinaryKind::PriorMax => FactSeries::PriorMax(left, right),
                    };
                    self.series.push(built);
                }
                ExprTask::BuildSeriesValue => {
                    let child = Box::new(self.pop_expr()?);
                    self.series.push(FactSeries::Value(child));
                }
            }
        }
        let result = self.pop_expr()?;
        if !self.exprs.is_empty() || !self.series.is_empty() {
            return Err(errors::invalid_export(constants::ERR_STACK_IMBALANCE));
        }
        Ok(result)
    }
}

/// Iteratively decode one `FactExpr` from a prelude-constructed Starlark dict.
pub(crate) fn decode_fact_expr(val: Value<'_>) -> Result<FactExpr, BindingError> {
    ExprDecoder::new(val).run()
}

/// Decode one Stage-1 `FactCondition` dict.
pub(crate) fn decode_fact_condition(val: Value<'_>) -> Result<FactCondition, BindingError> {
    let ctx = constants::CTX_COND;
    let dict = atoms::require_dict(val, ctx)?;
    atoms::expect_tag(&dict, constants::TAG_COND, ctx)?;
    let lhs = decode_fact_expr(atoms::field_value(&dict, constants::KEY_LEFT, ctx)?)?;
    let op = DecodedFactComparison::try_from(atoms::field_text(&dict, constants::KEY_OP, ctx)?)?.0;
    let rhs = decode_fact_expr(atoms::field_value(&dict, constants::KEY_RIGHT, ctx)?)?;
    Ok(FactCondition { lhs, op, rhs })
}

/// Decode a list of Stage-1 `FactCondition` dicts.
pub(crate) fn decode_fact_conditions(val: Value<'_>) -> Result<Vec<FactCondition>, BindingError> {
    let list = atoms::require_list(val, constants::CTX_WHERE)?;
    list.content()
        .iter()
        .map(|&item| decode_fact_condition(item))
        .collect()
}

/// Decode one Stage-1 `FactDisjunction` (`or_group`) dict.
pub(crate) fn decode_fact_disjunction(val: Value<'_>) -> Result<FactDisjunction, BindingError> {
    let ctx = constants::CTX_OR_GROUP;
    let dict = atoms::require_dict(val, ctx)?;
    atoms::expect_tag(&dict, constants::TAG_OR_GROUP, ctx)?;
    let branches_list = atoms::require_list(
        atoms::field_value(&dict, constants::KEY_BRANCHES, ctx)?,
        ctx,
    )?;
    let branches = branches_list
        .content()
        .iter()
        .map(|&branch| decode_fact_conditions(branch))
        .collect::<Result<Vec<Vec<FactCondition>>, BindingError>>()?;
    Ok(FactDisjunction { branches })
}

/// Decode a list of Stage-1 `FactDisjunction` dicts.
pub(crate) fn decode_fact_disjunctions(
    val: Value<'_>,
) -> Result<Vec<FactDisjunction>, BindingError> {
    let list = atoms::require_list(val, constants::CTX_OR_GROUPS)?;
    list.content()
        .iter()
        .map(|&item| decode_fact_disjunction(item))
        .collect()
}
