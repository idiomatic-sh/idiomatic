//! Pure borrowed view unpacking `through`, `outside`, `StarLineScope`, and flag filter arguments.

use super::super::super::constants;
use super::super::super::errors::DslError;
use super::super::super::types::DslByteBudget;
use super::super::args::view::ArgsView;
use super::super::ir_call::types::{ArgIdx, ArgLookup, ArgNode, CallInput, DictEntry, RyoData};
use super::super::ir_expr::types::{ModifierOp, ModifierPayload};
use super::super::ir_handle::types::{StarFlagFilter, StarLineScope, StarPath};
use super::super::ir_ids::types::{StarAttr, StarText, TickCount};
use super::super::ir_ops::view::FaultView;
use super::super::value_text::constants as val_const;
use super::types::ParsedWrapperStep;
use ryo::query::select::WrapperStep;

/// Conservative per-`NodeTest` slot size inside `WrapperBranch::wrapper_tests` (`Vec<NodeTest>`).
const WRAPPER_TEST_SLOT_BYTES: usize = 64_usize;
/// Per-string heap header allowance for owned `KindName`/`AstFieldName`/`LiteralText`/`OperatorName`.
const WRAPPER_STR_HEADER_BYTES: usize = 16_usize;
/// Fixed overhead for a kind-only `WrapperStep` (`WrapperBranch` inline slot + owned kind header).
const WRAPPER_KIND_OVERHEAD: usize = size_of::<WrapperStep>() + WRAPPER_STR_HEADER_BYTES + 16_usize;
/// Fixed overhead for a `(kind, field)` `WrapperStep` (`WrapperBranch` inline slot + both headers).
const WRAPPER_FIELD_OVERHEAD: usize =
    size_of::<WrapperStep>() + WRAPPER_STR_HEADER_BYTES * 2_usize + 16_usize;

/// Pure borrowed view preflighting and applying inline wrapper test dicts (`text`, `op`, `tag`).
#[derive(Clone, Copy)]
struct WrapperDictView<'a>(&'a CallInput<'a>);

impl<'a> WrapperDictView<'a> {
    /// Zero-allocation exact estimate of `Vec<NodeTest>` backing + per-test `Vec<Box<str>>` + owned strings.
    fn estimate_bytes(
        self,
        entries: &[DictEntry<'_>],
        budget: DslByteBudget,
    ) -> Result<TickCount, DslError> {
        let args = ArgsView(self.0);
        let vec_bytes = if entries.is_empty() {
            0_usize
        } else {
            entries
                .len()
                .next_power_of_two()
                .max(4_usize)
                .saturating_mul(WRAPPER_TEST_SLOT_BYTES)
        };
        let mut total = vec_bytes;
        if total > budget.0 {
            return Err(FaultView(StarAttr(constants::ERR_NATIVE_BUDGET)).into_error());
        }
        for entry in entries {
            let ctx = match entry.key.as_ref() {
                val_const::KW_TEXT => val_const::CTX_WRAPPER_TEXT,
                val_const::KW_OP => val_const::CTX_WRAPPER_OP,
                val_const::KW_TAG => val_const::CTX_WRAPPER_TAG,
                other => {
                    return Err(FaultView(StarAttr(val_const::ERR_UNSUPPORTED_WRAPPER_TEST))
                        .with_detail(StarAttr(other)));
                }
            };
            match self.0.node(entry.value)? {
                ArgNode::Text(lit) => {
                    let extra = if entry.key.as_ref() == val_const::KW_TEXT {
                        lit.as_ref().len().saturating_add(WRAPPER_STR_HEADER_BYTES)
                    } else {
                        size_of::<Box<str>>()
                            .saturating_add(lit.as_ref().len())
                            .saturating_add(WRAPPER_STR_HEADER_BYTES)
                    };
                    total = total.saturating_add(extra);
                    if total > budget.0 {
                        return Err(FaultView(StarAttr(constants::ERR_NATIVE_BUDGET)).into_error());
                    }
                }
                ArgNode::List(list) | ArgNode::Tuple(list) => {
                    if list.is_empty() {
                        return Err(
                            FaultView(ctx).with_detail(StarAttr(val_const::ERR_LIST_NON_EMPTY))
                        );
                    }
                    total = total.saturating_add(list.len().saturating_mul(size_of::<Box<str>>()));
                    if total > budget.0 {
                        return Err(FaultView(StarAttr(constants::ERR_NATIVE_BUDGET)).into_error());
                    }
                    total = list.iter().try_fold(total, |acc, &item_idx| {
                        let text = args.unpack_str(item_idx, ctx)?;
                        let next = acc
                            .saturating_add(text.0.len())
                            .saturating_add(WRAPPER_STR_HEADER_BYTES);
                        if next > budget.0 {
                            return Err(
                                FaultView(StarAttr(constants::ERR_NATIVE_BUDGET)).into_error()
                            );
                        }
                        Ok(next)
                    })?;
                }
                ArgNode::None
                | ArgNode::BoolTrue
                | ArgNode::BoolFalse
                | ArgNode::Int(_)
                | ArgNode::Dict(_)
                | ArgNode::Ryo(_) => {
                    return Err(
                        FaultView(ctx).with_detail(StarAttr(val_const::ERR_EXPECTED_STR_OR_LIST))
                    );
                }
            }
        }
        Ok(TickCount(total))
    }

    /// Stream borrowed `StarAttr` values from a string or non-empty string list without allocating owned string copies.
    fn borrowed_str_list(
        self,
        val_idx: ArgIdx,
        ctx: StarAttr<'_>,
    ) -> Result<Vec<StarAttr<'a>>, DslError> {
        let args = ArgsView(self.0);
        match self.0.node(val_idx)? {
            ArgNode::Text(text) => Ok(vec![*text]),
            ArgNode::List(items) | ArgNode::Tuple(items) => {
                if items.is_empty() {
                    return Err(FaultView(ctx).with_detail(StarAttr(val_const::ERR_LIST_NON_EMPTY)));
                }
                items
                    .iter()
                    .map(|&child| args.unpack_str(child, ctx))
                    .collect()
            }
            ArgNode::None
            | ArgNode::BoolTrue
            | ArgNode::BoolFalse
            | ArgNode::Int(_)
            | ArgNode::Dict(_)
            | ArgNode::Ryo(_) => {
                Err(FaultView(ctx).with_detail(StarAttr(val_const::ERR_EXPECTED_STR_OR_LIST)))
            }
        }
    }

    /// Apply wrapper inline-test dict entries (`text`, `op`, `tag`) onto `base` streaming borrowed `&str` directly into SDK.
    fn apply_tests(
        self,
        base: WrapperStep,
        entries: &[DictEntry<'_>],
        base_bytes: TickCount,
        budget: DslByteBudget,
    ) -> Result<ParsedWrapperStep, DslError> {
        let rem_dict = DslByteBudget(budget.0.saturating_sub(base_bytes.0));
        let dict_bytes = self.estimate_bytes(entries, rem_dict)?;
        let total_bytes = base_bytes.0.saturating_add(dict_bytes.0);
        if total_bytes > budget.0 {
            return Err(FaultView(StarAttr(constants::ERR_NATIVE_BUDGET)).into_error());
        }
        let step = entries.iter().try_fold(base, |step, entry| {
            let (key, val_idx) = (&entry.key, &entry.value);
            match key.as_ref() {
                val_const::KW_TEXT => {
                    if let ArgNode::Text(lit) = self.0.node(*val_idx)? {
                        Ok(step.text(lit.as_ref()))
                    } else {
                        let list = self.borrowed_str_list(*val_idx, val_const::CTX_WRAPPER_TEXT)?;
                        Ok(step.text_in(list.into_iter().map(|item| item.0)))
                    }
                }
                val_const::KW_OP => {
                    let ops_list = self.borrowed_str_list(*val_idx, val_const::CTX_WRAPPER_OP)?;
                    Ok(step.op_in(ops_list.into_iter().map(|item| item.0)))
                }
                val_const::KW_TAG => {
                    let tags = self.borrowed_str_list(*val_idx, val_const::CTX_WRAPPER_TAG)?;
                    Ok(step.tag(tags.into_iter().map(|item| item.0)))
                }
                other => Err(FaultView(StarAttr(val_const::ERR_UNSUPPORTED_WRAPPER_TEST))
                    .with_detail(StarAttr(other))),
            }
        })?;
        Ok(ParsedWrapperStep {
            step,
            payload_bytes: TickCount(total_bytes),
        })
    }
}

/// Pure borrowed view unpacking and preflighting 2- or 3-element wrapper step tuples (`through = (...)`).
#[derive(Clone, Copy)]
struct WrapperTupleView<'a>(&'a CallInput<'a>);

impl WrapperTupleView<'_> {
    /// Zero-allocation exact preflight estimating complete owned wrapper + `Vec<NodeTest>` + inner string list bytes.
    fn estimate_tuple_bytes(
        self,
        items: &[ArgIdx],
        budget: DslByteBudget,
    ) -> Result<TickCount, DslError> {
        let args = ArgsView(self.0);
        let (kind_idx, field_idx, dict_lookup) = match items {
            [first, second] => (*first, *second, ArgLookup::Absent),
            [first, second, third] => (*first, *second, ArgLookup::Present(*third)),
            _ => return Err(FaultView(StarAttr(val_const::ERR_WRAPPER_TUPLE_LEN)).into_error()),
        };
        let kind_str = args.unpack_str(kind_idx, val_const::CTX_WRAPPER_KIND)?;
        let base_bytes = match self.0.node(field_idx)? {
            ArgNode::None => kind_str.0.len().saturating_add(WRAPPER_KIND_OVERHEAD),
            ArgNode::Text(field_str) => kind_str
                .0
                .len()
                .saturating_add(field_str.as_ref().len())
                .saturating_add(WRAPPER_FIELD_OVERHEAD),
            ArgNode::BoolTrue
            | ArgNode::BoolFalse
            | ArgNode::Int(_)
            | ArgNode::List(_)
            | ArgNode::Tuple(_)
            | ArgNode::Dict(_)
            | ArgNode::Ryo(_) => {
                return Err(FaultView(StarAttr(val_const::ERR_WRAPPER_FIELD)).into_error());
            }
        };
        if base_bytes > budget.0 {
            return Err(FaultView(StarAttr(constants::ERR_NATIVE_BUDGET)).into_error());
        }
        let dict_bytes = match dict_lookup {
            ArgLookup::Absent => 0_usize,
            ArgLookup::Present(dict_idx) => match self.0.node(dict_idx)? {
                ArgNode::None => 0_usize,
                ArgNode::Dict(entries) => {
                    let rem = DslByteBudget(budget.0.saturating_sub(base_bytes));
                    WrapperDictView(self.0)
                        .estimate_bytes(entries.as_slice(), rem)?
                        .0
                }
                ArgNode::BoolTrue
                | ArgNode::BoolFalse
                | ArgNode::Int(_)
                | ArgNode::Text(_)
                | ArgNode::List(_)
                | ArgNode::Tuple(_)
                | ArgNode::Ryo(_) => {
                    return Err(FaultView(StarAttr(val_const::ERR_WRAPPER_TESTS_DICT)).into_error());
                }
            },
        };
        let total = base_bytes.saturating_add(dict_bytes);
        if total > budget.0 {
            return Err(FaultView(StarAttr(constants::ERR_NATIVE_BUDGET)).into_error());
        }
        Ok(TickCount(total))
    }

    /// Parse a 2- or 3-element wrapper step tuple into [`ParsedWrapperStep`] ONLY after complete zero-alloc preflight.
    fn parse_tuple(
        self,
        items: &[ArgIdx],
        budget: DslByteBudget,
    ) -> Result<ParsedWrapperStep, DslError> {
        let expected_bytes = self.estimate_tuple_bytes(items, budget)?;
        let args = ArgsView(self.0);
        let (kind_idx, field_idx, dict_lookup) = match items {
            [first, second] => (*first, *second, ArgLookup::Absent),
            [first, second, third] => (*first, *second, ArgLookup::Present(*third)),
            _ => return Err(FaultView(StarAttr(val_const::ERR_WRAPPER_TUPLE_LEN)).into_error()),
        };
        let kind_str = args.unpack_str(kind_idx, val_const::CTX_WRAPPER_KIND)?;
        let (base, bytes) = match self.0.node(field_idx)? {
            ArgNode::None => {
                let bytes = kind_str.0.len().saturating_add(WRAPPER_KIND_OVERHEAD);
                (WrapperStep::kind(kind_str.0), TickCount(bytes))
            }
            ArgNode::Text(field_str) => {
                let bytes = kind_str
                    .0
                    .len()
                    .saturating_add(field_str.as_ref().len())
                    .saturating_add(WRAPPER_FIELD_OVERHEAD);
                (
                    WrapperStep::field(kind_str.0, field_str.as_ref()),
                    TickCount(bytes),
                )
            }
            ArgNode::BoolTrue
            | ArgNode::BoolFalse
            | ArgNode::Int(_)
            | ArgNode::List(_)
            | ArgNode::Tuple(_)
            | ArgNode::Dict(_)
            | ArgNode::Ryo(_) => {
                return Err(FaultView(StarAttr(val_const::ERR_WRAPPER_FIELD)).into_error());
            }
        };
        match dict_lookup {
            ArgLookup::Absent => Ok(ParsedWrapperStep {
                step: base,
                payload_bytes: expected_bytes,
            }),
            ArgLookup::Present(dict_idx) => match self.0.node(dict_idx)? {
                ArgNode::None => Ok(ParsedWrapperStep {
                    step: base,
                    payload_bytes: expected_bytes,
                }),
                ArgNode::Dict(entries) => {
                    WrapperDictView(self.0).apply_tests(base, entries.as_slice(), bytes, budget)
                }
                ArgNode::BoolTrue
                | ArgNode::BoolFalse
                | ArgNode::Int(_)
                | ArgNode::Text(_)
                | ArgNode::List(_)
                | ArgNode::Tuple(_)
                | ArgNode::Ryo(_) => {
                    Err(FaultView(StarAttr(val_const::ERR_WRAPPER_TESTS_DICT)).into_error())
                }
            },
        }
    }
}

/// Pure borrowed view unpacking edge traversal paths, line scopes, and flag filters.
#[derive(Clone, Copy)]
pub(crate) struct PathArgsView<'a>(pub(crate) &'a CallInput<'a>);

impl PathArgsView<'_> {
    /// Parse `through = ("paren", "expr")` or `through = [...]` into [`StarPath`] within `budget` before allocating.
    pub(crate) fn parse_through_path(
        self,
        idx: ArgIdx,
        budget: DslByteBudget,
    ) -> Result<StarPath, DslError> {
        let args = ArgsView(self.0);
        let est = args.estimate_arg_bytes(idx, budget)?;
        if est.0 > budget.0 {
            return Err(FaultView(StarAttr(constants::ERR_NATIVE_BUDGET)).into_error());
        }
        match self.0.node(idx)? {
            ArgNode::None => Ok(StarPath::Direct),
            ArgNode::Text(kind_str) => {
                let bytes = kind_str
                    .as_ref()
                    .len()
                    .saturating_add(WRAPPER_KIND_OVERHEAD);
                if bytes > budget.0 {
                    return Err(FaultView(StarAttr(constants::ERR_NATIVE_BUDGET)).into_error());
                }
                Ok(StarPath::ThroughAny {
                    steps: vec![WrapperStep::kind(kind_str.as_ref())],
                    payload_bytes: TickCount(bytes),
                })
            }
            ArgNode::Tuple(items) => match items.as_slice() {
                [kind_idx, field_idx] => {
                    let kind_str = args.unpack_str(*kind_idx, val_const::CTX_THROUGH_KIND)?;
                    match self.0.node(*field_idx)? {
                        ArgNode::None => {
                            let bytes = kind_str.0.len().saturating_add(WRAPPER_KIND_OVERHEAD);
                            if bytes > budget.0 {
                                return Err(
                                    FaultView(StarAttr(constants::ERR_NATIVE_BUDGET)).into_error()
                                );
                            }
                            Ok(StarPath::ThroughAny {
                                steps: vec![WrapperStep::kind(kind_str.0)],
                                payload_bytes: TickCount(bytes),
                            })
                        }
                        ArgNode::Text(field_str) => {
                            let bytes = kind_str
                                .0
                                .len()
                                .saturating_add(field_str.as_ref().len())
                                .saturating_add(WRAPPER_FIELD_OVERHEAD);
                            if bytes > budget.0 {
                                return Err(
                                    FaultView(StarAttr(constants::ERR_NATIVE_BUDGET)).into_error()
                                );
                            }
                            Ok(StarPath::Through {
                                wrapper_kind: StarText(Box::from(kind_str.0)),
                                field: StarText(Box::from(field_str.0)),
                            })
                        }
                        ArgNode::BoolTrue
                        | ArgNode::BoolFalse
                        | ArgNode::Int(_)
                        | ArgNode::List(_)
                        | ArgNode::Tuple(_)
                        | ArgNode::Dict(_)
                        | ArgNode::Ryo(_) => {
                            Err(FaultView(StarAttr(val_const::ERR_THROUGH_FIELD)).into_error())
                        }
                    }
                }
                [_, _, _] => {
                    let parsed = WrapperTupleView(self.0).parse_tuple(items.as_slice(), budget)?;
                    Ok(StarPath::ThroughAny {
                        steps: vec![parsed.step],
                        payload_bytes: parsed.payload_bytes,
                    })
                }
                _ => Err(FaultView(StarAttr(val_const::ERR_THROUGH_TUPLE)).into_error()),
            },
            ArgNode::List(items) => self.parse_through_list(items.as_slice(), budget),
            ArgNode::BoolTrue
            | ArgNode::BoolFalse
            | ArgNode::Int(_)
            | ArgNode::Dict(_)
            | ArgNode::Ryo(_) => Err(FaultView(StarAttr(val_const::ERR_THROUGH_ARG)).into_error()),
        }
    }

    /// Zero-allocation preflight estimating `Kinds` filter bytes matching `ArgsView::parse_kind_selection`.
    pub(crate) fn estimate_kind_selection_bytes(
        self,
        idx: ArgIdx,
        budget: DslByteBudget,
    ) -> Result<TickCount, DslError> {
        let args = ArgsView(self.0);
        match self.0.node(idx)? {
            ArgNode::None => Ok(TickCount(0_usize)),
            ArgNode::Text(text) => {
                let text_ref = text.as_ref();
                if text_ref == val_const::KW_WILDCARD {
                    Ok(TickCount(0_usize))
                } else {
                    let bytes = text_ref.len().saturating_add(64_usize);
                    if bytes > budget.0 {
                        return Err(FaultView(StarAttr(constants::ERR_NATIVE_BUDGET)).into_error());
                    }
                    Ok(TickCount(bytes))
                }
            }
            ArgNode::Ryo(data) => {
                let RyoData::Modifier(op, payload) = *data else {
                    return Err(FaultView(StarAttr(val_const::ERR_KIND_ARG)).into_error());
                };
                if *op != ModifierOp::Not {
                    return Err(FaultView(StarAttr(val_const::ERR_KIND_MODIFIER)).into_error());
                }
                let bytes = match payload.as_ref() {
                    ModifierPayload::Text(single) => single.0.len().saturating_add(64_usize),
                    ModifierPayload::TextList(items) => items.iter().fold(64_usize, |acc, item| {
                        acc.saturating_add(item.0.len()).saturating_add(24_usize)
                    }),
                    ModifierPayload::TupleSet(_)
                    | ModifierPayload::Number(_)
                    | ModifierPayload::Expr(_) => {
                        return Err(FaultView(StarAttr(val_const::ERR_KIND_NOT_STR)).into_error());
                    }
                };
                if bytes > budget.0 {
                    return Err(FaultView(StarAttr(constants::ERR_NATIVE_BUDGET)).into_error());
                }
                Ok(TickCount(bytes))
            }
            ArgNode::List(items) | ArgNode::Tuple(items) => {
                if items.is_empty() {
                    return Err(FaultView(val_const::KW_KIND)
                        .with_detail(StarAttr(val_const::ERR_LIST_NON_EMPTY)));
                }
                let total = items.iter().try_fold(64_usize, |acc, &child| {
                    let text = args.unpack_str(child, val_const::KW_KIND)?;
                    let next = acc.saturating_add(text.0.len()).saturating_add(24_usize);
                    if next > budget.0 {
                        return Err(FaultView(StarAttr(constants::ERR_NATIVE_BUDGET)).into_error());
                    }
                    Ok(next)
                })?;
                Ok(TickCount(total))
            }
            ArgNode::BoolTrue | ArgNode::BoolFalse | ArgNode::Int(_) | ArgNode::Dict(_) => {
                Err(FaultView(StarAttr(val_const::ERR_KIND_ARG)).into_error())
            }
        }
    }

    /// Zero-allocation preflight estimating combined `through` or `outside` path bytes BEFORE constructing `WrapperStep`.
    pub(crate) fn estimate_edge_path_kwargs(
        self,
        through_lookup: ArgLookup,
        outside_lookup: ArgLookup,
        budget: DslByteBudget,
    ) -> Result<TickCount, DslError> {
        let has_through = matches!(through_lookup, ArgLookup::Present(idx) if !matches!(self.0.node(idx)?, ArgNode::None));
        let has_outside = matches!(outside_lookup, ArgLookup::Present(idx) if !matches!(self.0.node(idx)?, ArgNode::None));
        if has_through && has_outside {
            return Err(FaultView(StarAttr(val_const::ERR_THROUGH_AND_OUTSIDE)).into_error());
        }
        if let ArgLookup::Present(idx) = through_lookup
            && has_through
        {
            return self.estimate_through_arg_bytes(idx, budget);
        }
        if let ArgLookup::Present(idx) = outside_lookup
            && has_outside
        {
            let args = ArgsView(self.0);
            return match self.0.node(idx)? {
                ArgNode::Text(text) => {
                    let bytes = text.as_ref().len().saturating_add(88_usize);
                    if bytes > budget.0 {
                        return Err(FaultView(StarAttr(constants::ERR_NATIVE_BUDGET)).into_error());
                    }
                    Ok(TickCount(bytes))
                }
                ArgNode::List(items) | ArgNode::Tuple(items) => {
                    if items.is_empty() {
                        return Err(FaultView(val_const::KW_OUTSIDE)
                            .with_detail(StarAttr(val_const::ERR_LIST_NON_EMPTY)));
                    }
                    let total = items.iter().try_fold(64_usize, |acc, &child| {
                        let text = args.unpack_str(child, val_const::KW_OUTSIDE)?;
                        let next = acc.saturating_add(text.0.len()).saturating_add(24_usize);
                        if next > budget.0 {
                            return Err(
                                FaultView(StarAttr(constants::ERR_NATIVE_BUDGET)).into_error()
                            );
                        }
                        Ok(next)
                    })?;
                    Ok(TickCount(total))
                }
                ArgNode::None
                | ArgNode::BoolTrue
                | ArgNode::BoolFalse
                | ArgNode::Int(_)
                | ArgNode::Dict(_)
                | ArgNode::Ryo(_) => Err(FaultView(val_const::KW_OUTSIDE)
                    .with_detail(StarAttr(val_const::ERR_EXPECTED_STR_OR_LIST))),
            };
        }
        Ok(TickCount(0_usize))
    }

    /// Zero-allocation preflight estimating a single `through = ...` argument before constructing `WrapperStep`.
    fn estimate_through_arg_bytes(
        self,
        idx: ArgIdx,
        budget: DslByteBudget,
    ) -> Result<TickCount, DslError> {
        let args = ArgsView(self.0);
        match self.0.node(idx)? {
            ArgNode::None => Ok(TickCount(0_usize)),
            ArgNode::Text(kind_str) => {
                let bytes = kind_str
                    .as_ref()
                    .len()
                    .saturating_add(WRAPPER_KIND_OVERHEAD);
                if bytes > budget.0 {
                    return Err(FaultView(StarAttr(constants::ERR_NATIVE_BUDGET)).into_error());
                }
                Ok(TickCount(bytes))
            }
            ArgNode::Tuple(items) => match items.as_slice() {
                [kind_idx, field_idx] => {
                    let kind_str = args.unpack_str(*kind_idx, val_const::CTX_THROUGH_KIND)?;
                    let bytes = match self.0.node(*field_idx)? {
                        ArgNode::None => kind_str.0.len().saturating_add(WRAPPER_KIND_OVERHEAD),
                        ArgNode::Text(field_str) => kind_str
                            .0
                            .len()
                            .saturating_add(field_str.as_ref().len())
                            .saturating_add(WRAPPER_FIELD_OVERHEAD),
                        ArgNode::BoolTrue
                        | ArgNode::BoolFalse
                        | ArgNode::Int(_)
                        | ArgNode::List(_)
                        | ArgNode::Tuple(_)
                        | ArgNode::Dict(_)
                        | ArgNode::Ryo(_) => {
                            return Err(
                                FaultView(StarAttr(val_const::ERR_THROUGH_FIELD)).into_error()
                            );
                        }
                    };
                    if bytes > budget.0 {
                        return Err(FaultView(StarAttr(constants::ERR_NATIVE_BUDGET)).into_error());
                    }
                    Ok(TickCount(bytes))
                }
                [_, _, _] => {
                    WrapperTupleView(self.0).estimate_tuple_bytes(items.as_slice(), budget)
                }
                _ => Err(FaultView(StarAttr(val_const::ERR_THROUGH_TUPLE)).into_error()),
            },
            ArgNode::List(items) => self.estimate_through_list_bytes(items.as_slice(), budget),
            ArgNode::BoolTrue
            | ArgNode::BoolFalse
            | ArgNode::Int(_)
            | ArgNode::Dict(_)
            | ArgNode::Ryo(_) => Err(FaultView(StarAttr(val_const::ERR_THROUGH_ARG)).into_error()),
        }
    }

    /// Zero-allocation preflight summing exact wrapper bytes across a `through = [...]` list.
    fn estimate_through_list_bytes(
        self,
        items: &[ArgIdx],
        budget: DslByteBudget,
    ) -> Result<TickCount, DslError> {
        if items.is_empty() {
            return Err(FaultView(StarAttr(val_const::ERR_THROUGH_LIST_NON_EMPTY)).into_error());
        }
        let mut preflight = 0_usize;
        for &child in items {
            let rem = DslByteBudget(budget.0.saturating_sub(preflight));
            let entry_bytes = match self.0.node(child)? {
                ArgNode::Text(kind_str) => kind_str
                    .as_ref()
                    .len()
                    .saturating_add(WRAPPER_KIND_OVERHEAD),
                ArgNode::Tuple(tuple_items) => {
                    WrapperTupleView(self.0)
                        .estimate_tuple_bytes(tuple_items.as_slice(), rem)?
                        .0
                }
                ArgNode::None
                | ArgNode::BoolTrue
                | ArgNode::BoolFalse
                | ArgNode::Int(_)
                | ArgNode::List(_)
                | ArgNode::Dict(_)
                | ArgNode::Ryo(_) => {
                    return Err(FaultView(StarAttr(val_const::ERR_THROUGH_LIST_ENTRY)).into_error());
                }
            };
            preflight = preflight.saturating_add(entry_bytes);
            if preflight > budget.0 {
                return Err(FaultView(StarAttr(constants::ERR_NATIVE_BUDGET)).into_error());
            }
        }
        Ok(TickCount(preflight))
    }

    /// Parse a non-empty list of wrapper steps for `through = [...]` preserving complete preflighted owned footprint.
    fn parse_through_list(
        self,
        items: &[ArgIdx],
        budget: DslByteBudget,
    ) -> Result<StarPath, DslError> {
        let preflight = self.estimate_through_list_bytes(items, budget)?.0;
        let mut steps = Vec::with_capacity(items.len());
        let mut total_bytes = 0_usize;
        for &child in items {
            let rem = DslByteBudget(budget.0.saturating_sub(total_bytes));
            let parsed = match self.0.node(child)? {
                ArgNode::Text(kind_str) => ParsedWrapperStep {
                    step: WrapperStep::kind(kind_str.as_ref()),
                    payload_bytes: TickCount(
                        kind_str
                            .as_ref()
                            .len()
                            .saturating_add(WRAPPER_KIND_OVERHEAD),
                    ),
                },
                ArgNode::Tuple(tuple_items) => {
                    WrapperTupleView(self.0).parse_tuple(tuple_items.as_slice(), rem)?
                }
                ArgNode::None
                | ArgNode::BoolTrue
                | ArgNode::BoolFalse
                | ArgNode::Int(_)
                | ArgNode::List(_)
                | ArgNode::Dict(_)
                | ArgNode::Ryo(_) => {
                    return Err(FaultView(StarAttr(val_const::ERR_THROUGH_LIST_ENTRY)).into_error());
                }
            };
            total_bytes = total_bytes.saturating_add(parsed.payload_bytes.0);
            steps.push(parsed.step);
        }
        Ok(StarPath::ThroughAny {
            steps,
            payload_bytes: TickCount(total_bytes.max(preflight)),
        })
    }

    /// Parse `outside = "kind"` or `outside = [...]` into [`StarPath`] within `budget` before allocating.
    pub(crate) fn parse_outside_path(
        self,
        idx: ArgIdx,
        budget: DslByteBudget,
    ) -> Result<StarPath, DslError> {
        if matches!(self.0.node(idx)?, ArgNode::None) {
            return Ok(StarPath::Direct);
        }
        let items = ArgsView(self.0).unpack_str_or_list(idx, val_const::KW_OUTSIDE, budget)?;
        Ok(StarPath::Outside(items))
    }

    /// Parse combined optional `through` and `outside` kwargs within `budget`, rejecting conflicts.
    pub(crate) fn parse_edge_path_kwargs(
        self,
        through_lookup: ArgLookup,
        outside_lookup: ArgLookup,
        budget: DslByteBudget,
    ) -> Result<StarPath, DslError> {
        let has_through = match through_lookup {
            ArgLookup::Present(idx) => !matches!(self.0.node(idx)?, ArgNode::None),
            ArgLookup::Absent => false,
        };
        let has_outside = match outside_lookup {
            ArgLookup::Present(idx) => !matches!(self.0.node(idx)?, ArgNode::None),
            ArgLookup::Absent => false,
        };
        if has_through && has_outside {
            return Err(FaultView(StarAttr(val_const::ERR_THROUGH_AND_OUTSIDE)).into_error());
        }
        if let ArgLookup::Present(idx) = through_lookup
            && has_through
        {
            return self.parse_through_path(idx, budget);
        }
        if let ArgLookup::Present(idx) = outside_lookup
            && has_outside
        {
            return self.parse_outside_path(idx, budget);
        }
        Ok(StarPath::Direct)
    }

    /// Zero-allocation Phase-1 preflight for optional `outside` and `inside` line-scope kwargs.
    pub(crate) fn estimate_line_scope_bytes(
        self,
        outside: ArgLookup,
        inside: ArgLookup,
        budget: DslByteBudget,
    ) -> Result<TickCount, DslError> {
        let out_active = matches!(outside, ArgLookup::Present(idx) if !matches!(self.0.node(idx)?, ArgNode::None));
        let in_active = matches!(inside, ArgLookup::Present(idx) if !matches!(self.0.node(idx)?, ArgNode::None));
        if out_active && in_active {
            return Err(FaultView(StarAttr(val_const::ERR_LINE_OUTSIDE_INSIDE)).into_error());
        }
        match (outside, inside) {
            (ArgLookup::Present(idx), _) if out_active => {
                ArgsView(self.0).estimate_arg_bytes(idx, budget)
            }
            (_, ArgLookup::Present(idx)) if in_active => {
                ArgsView(self.0).estimate_arg_bytes(idx, budget)
            }
            _ => Ok(TickCount(0_usize)),
        }
    }

    /// Parse a [`StarLineScope`] from optional `outside` and `inside` lookups within `budget` before allocating.
    pub(crate) fn parse_line_scope(
        self,
        outside: ArgLookup,
        inside: ArgLookup,
        budget: DslByteBudget,
    ) -> Result<StarLineScope, DslError> {
        let args = ArgsView(self.0);
        let has_out = matches!(outside, ArgLookup::Present(idx) if !matches!(self.0.node(idx)?, ArgNode::None));
        let has_in = matches!(inside, ArgLookup::Present(idx) if !matches!(self.0.node(idx)?, ArgNode::None));
        if has_out && has_in {
            return Err(FaultView(StarAttr(val_const::ERR_LINE_OUTSIDE_INSIDE)).into_error());
        }
        if let ArgLookup::Present(idx) = outside
            && has_out
        {
            return Ok(StarLineScope::Outside(args.unpack_str_or_list(
                idx,
                val_const::KW_OUTSIDE,
                budget,
            )?));
        }
        if let ArgLookup::Present(idx) = inside
            && has_in
        {
            return Ok(StarLineScope::Inside(args.unpack_str_or_list(
                idx,
                val_const::KW_INSIDE,
                budget,
            )?));
        }
        Ok(StarLineScope::Any)
    }

    /// Parse a [`StarFlagFilter`] (`None` -> `Any`, `True` -> `Required`, `False` -> `Forbidden`).
    pub(crate) fn parse_flag_arg(
        self,
        idx: ArgIdx,
        label: StarAttr<'_>,
    ) -> Result<StarFlagFilter, DslError> {
        match self.0.node(idx)? {
            ArgNode::None => Ok(StarFlagFilter::Any),
            ArgNode::BoolTrue => Ok(StarFlagFilter::Required),
            ArgNode::BoolFalse => Ok(StarFlagFilter::Forbidden),
            ArgNode::Int(_)
            | ArgNode::Text(_)
            | ArgNode::List(_)
            | ArgNode::Tuple(_)
            | ArgNode::Dict(_)
            | ArgNode::Ryo(_) => {
                Err(FaultView(label).with_detail(StarAttr(val_const::ERR_EXPECTED_BOOL_OR_NONE)))
            }
        }
    }
}
