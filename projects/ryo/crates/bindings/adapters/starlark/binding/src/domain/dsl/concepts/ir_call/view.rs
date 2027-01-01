//! Zero-heap-allocation borrowed `CallInput` byte-footprint estimator view.

use super::super::super::constants;
use super::super::super::errors::DslError;
use super::super::super::types::DslByteBudget;
use super::super::ir_ids::types::{ArenaDepth, StarAttr, TickCount};
use super::super::ir_ops::view::{BudgetView, FaultView, ModifierPayloadView};
use super::super::value_text::constants as val_const;
use super::super::vocab::types::AttrProp;
use super::types::{
    ArgIdx, ArgLookup, ArgNode, CallInput, KeyExprCost, MeasuredArgNode, RyoData, WalkCursor,
    WalkEnter, WalkFrame,
};

/// Fixed stack depth for zero-allocation borrowed `ArgNode` budget walks (`MAX_LOWER_DEPTH + 2`).
const WALK_STACK_CAP: usize = constants::MAX_LOWER_DEPTH + 2_usize;

/// Pure borrowed view estimating owned native byte footprints across nested `CallInput` arguments without heap allocation.
#[derive(Clone, Copy)]
pub(crate) struct ArgWalkView<'a>(pub(crate) &'a CallInput<'a>);

impl ArgWalkView<'_> {
    /// Measure one visited `ArgNode`'s own byte charge and whether it opens a non-empty container frame.
    fn measure_node(self, cur: ArgIdx) -> Result<MeasuredArgNode, DslError> {
        let (bytes, enter) = match self.0.node(cur)? {
            ArgNode::Ryo(RyoData::Expr(expr)) => (
                expr.payload_bytes
                    .0
                    .max(expr.nodes.0.saturating_mul(64_usize)),
                WalkEnter::Leaf,
            ),
            ArgNode::Ryo(RyoData::Modifier(_, payload)) => (
                ModifierPayloadView(payload.as_ref()).payload_bytes().0,
                WalkEnter::Leaf,
            ),
            ArgNode::Text(text) => (
                text.as_ref().len().saturating_add(24_usize),
                WalkEnter::Leaf,
            ),
            ArgNode::List(items) | ArgNode::Tuple(items) => (
                24_usize,
                if items.is_empty() {
                    WalkEnter::Leaf
                } else {
                    WalkEnter::Container
                },
            ),
            ArgNode::Dict(entries) => (
                24_usize,
                if entries.is_empty() {
                    WalkEnter::Leaf
                } else {
                    WalkEnter::Container
                },
            ),
            ArgNode::BoolTrue
            | ArgNode::BoolFalse
            | ArgNode::Int(_)
            | ArgNode::None
            | ArgNode::Ryo(_) => (24_usize, WalkEnter::Leaf),
        };
        Ok(MeasuredArgNode {
            bytes: TickCount(bytes),
            enter,
        })
    }

    /// Estimate the owned native byte footprint of any borrowed `ArgNode` (including `Dict`) within `cap` with zero heap allocation.
    pub(crate) fn estimate_bytes(
        self,
        root_idx: ArgIdx,
        cap: DslByteBudget,
    ) -> Result<TickCount, DslError> {
        let mut total = 0_usize;
        let mut frames = [WalkFrame {
            idx: ArgIdx(0_usize),
            next_child: WalkCursor(0_usize),
        }; WALK_STACK_CAP];
        let mut depth = 0_usize;
        let root_step = self.measure_node(root_idx)?;
        total = total.saturating_add(root_step.bytes.0);
        if total > cap.0 {
            return Err(FaultView(StarAttr(constants::ERR_NATIVE_BUDGET)).into_error());
        }
        if root_step.enter == WalkEnter::Container {
            let Some(slot) = frames.get_mut(depth) else {
                return Err(FaultView(StarAttr(constants::ERR_LOWER_DEPTH)).into_error());
            };
            *slot = WalkFrame {
                idx: root_idx,
                next_child: WalkCursor(0_usize),
            };
            depth = depth.saturating_add(1_usize);
        }
        while depth > 0_usize {
            let top_idx = depth.saturating_sub(1_usize);
            let Some(&WalkFrame {
                idx: container_idx,
                next_child: WalkCursor(child_pos),
            }) = frames.get(top_idx)
            else {
                break;
            };
            let next_child_idx = match self.0.node(container_idx)? {
                ArgNode::List(items) | ArgNode::Tuple(items) => {
                    if let Some(&child) = items.get(child_pos) {
                        if let Some(slot) = frames.get_mut(top_idx) {
                            slot.next_child = WalkCursor(child_pos.saturating_add(1_usize));
                        }
                        ArgLookup::Present(child)
                    } else {
                        depth = top_idx;
                        ArgLookup::Absent
                    }
                }
                ArgNode::Dict(entries) => {
                    if let Some(entry) = entries.get(child_pos) {
                        if let Some(slot) = frames.get_mut(top_idx) {
                            slot.next_child = WalkCursor(child_pos.saturating_add(1_usize));
                        }
                        total = total
                            .saturating_add(entry.key.as_ref().len())
                            .saturating_add(24_usize);
                        if total > cap.0 {
                            return Err(
                                FaultView(StarAttr(constants::ERR_NATIVE_BUDGET)).into_error()
                            );
                        }
                        ArgLookup::Present(entry.value)
                    } else {
                        depth = top_idx;
                        ArgLookup::Absent
                    }
                }
                ArgNode::None
                | ArgNode::BoolTrue
                | ArgNode::BoolFalse
                | ArgNode::Int(_)
                | ArgNode::Text(_)
                | ArgNode::Ryo(_) => {
                    depth = top_idx;
                    ArgLookup::Absent
                }
            };
            if let ArgLookup::Present(child) = next_child_idx {
                let child_step = self.measure_node(child)?;
                total = total.saturating_add(child_step.bytes.0);
                if total > cap.0 {
                    return Err(FaultView(StarAttr(constants::ERR_NATIVE_BUDGET)).into_error());
                }
                if child_step.enter == WalkEnter::Container {
                    let Some(slot) = frames.get_mut(depth) else {
                        return Err(FaultView(StarAttr(constants::ERR_LOWER_DEPTH)).into_error());
                    };
                    *slot = WalkFrame {
                        idx: child,
                        next_child: WalkCursor(0_usize),
                    };
                    depth = depth.saturating_add(1_usize);
                }
            }
        }
        Ok(TickCount(total))
    }
}

/// Borrowed single-row column estimator for `Expr::tuple_set` lists.
#[derive(Clone, Copy)]
struct TupleRowEstimateView<'a>(&'a CallInput<'a>);

impl TupleRowEstimateView<'_> {
    /// Estimate one `List`/`Tuple` row (`24 B` row container + `len + 24` per string column) within `budget`.
    fn estimate_row(self, cols: &[ArgIdx], budget: DslByteBudget) -> Result<TickCount, DslError> {
        if cols.is_empty() {
            return Err(FaultView(val_const::CTX_TUPLE_SET)
                .with_detail(StarAttr(val_const::ERR_LIST_NON_EMPTY)));
        }
        let mut row_bytes = 24_usize;
        if row_bytes > budget.0 {
            return Err(FaultView(StarAttr(constants::ERR_NATIVE_BUDGET)).into_error());
        }
        for &col in cols {
            let ArgNode::Text(text) = self.0.node(col)? else {
                return Err(FaultView(val_const::CTX_TUPLE_SET)
                    .with_detail(StarAttr(val_const::ERR_EXPECTED_STR)));
            };
            row_bytes = row_bytes
                .saturating_add(text.as_ref().len())
                .saturating_add(24_usize);
            if row_bytes > budget.0 {
                return Err(FaultView(StarAttr(constants::ERR_NATIVE_BUDGET)).into_error());
            }
        }
        Ok(TickCount(row_bytes))
    }
}

/// Zero-allocation borrowed estimator matching `ArgsView::unpack_expr_val` and `TupleExprView::build_tuple`.
#[derive(Clone, Copy)]
pub(crate) struct KeyExprEstimateView<'a>(pub(crate) &'a CallInput<'a>);

impl KeyExprEstimateView<'_> {
    /// Estimate a `List` expression (`Expr::text_set` or `Expr::tuple_set`) without phantom container double-charge.
    fn estimate_list(self, items: &[ArgIdx], budget: DslByteBudget) -> Result<TickCount, DslError> {
        let Some(&first) = items.first() else {
            return Err(FaultView(StarAttr(val_const::ERR_EXPR_LIST_NON_EMPTY)).into_error());
        };
        let mut total = 64_usize;
        if total > budget.0 {
            return Err(FaultView(StarAttr(constants::ERR_NATIVE_BUDGET)).into_error());
        }
        if matches!(self.0.node(first)?, ArgNode::Text(_)) {
            for &child in items {
                let ArgNode::Text(text) = self.0.node(child)? else {
                    return Err(FaultView(val_const::CTX_TEXT_SET)
                        .with_detail(StarAttr(val_const::ERR_EXPECTED_STR)));
                };
                total = total
                    .saturating_add(text.as_ref().len())
                    .saturating_add(24_usize);
                if total > budget.0 {
                    return Err(FaultView(StarAttr(constants::ERR_NATIVE_BUDGET)).into_error());
                }
            }
            return Ok(TickCount(total));
        }
        for &row in items {
            let rem = DslByteBudget(budget.0.saturating_sub(total));
            match self.0.node(row)? {
                ArgNode::Text(text) => {
                    total = total
                        .saturating_add(24_usize)
                        .saturating_add(text.as_ref().len())
                        .saturating_add(24_usize);
                }
                ArgNode::List(cols) | ArgNode::Tuple(cols) => {
                    let row_bytes = TupleRowEstimateView(self.0)
                        .estimate_row(cols.as_slice(), rem)?
                        .0;
                    total = total.saturating_add(row_bytes);
                }
                ArgNode::None
                | ArgNode::BoolTrue
                | ArgNode::BoolFalse
                | ArgNode::Int(_)
                | ArgNode::Dict(_)
                | ArgNode::Ryo(_) => {
                    return Err(FaultView(val_const::CTX_TUPLE_SET)
                        .with_detail(StarAttr(val_const::ERR_EXPECTED_STR_OR_LIST)));
                }
            }
            if total > budget.0 {
                return Err(FaultView(StarAttr(constants::ERR_NATIVE_BUDGET)).into_error());
            }
        }
        Ok(TickCount(total))
    }

    /// Estimate one scalar expression atom (`Text`/`Int`/`Bool`/`PropRef`/`Expr`/`List`) within `budget`.
    fn estimate_scalar(self, idx: ArgIdx, budget: DslByteBudget) -> Result<KeyExprCost, DslError> {
        let cost = match self.0.node(idx)? {
            ArgNode::Text(text) => KeyExprCost {
                bytes: TickCount(text.as_ref().len().saturating_add(64_usize)),
                nodes: TickCount(1_usize),
                depth: ArenaDepth(0_usize),
            },
            ArgNode::BoolTrue | ArgNode::BoolFalse | ArgNode::Int(_) => KeyExprCost {
                bytes: TickCount(64_usize),
                nodes: TickCount(1_usize),
                depth: ArenaDepth(0_usize),
            },
            ArgNode::Ryo(data) => {
                if let RyoData::PropRef(pref) = *data {
                    match pref.prop {
                        AttrProp::Fact(_) => KeyExprCost {
                            bytes: TickCount(64_usize),
                            nodes: TickCount(1_usize),
                            depth: ArenaDepth(0_usize),
                        },
                        AttrProp::Bound(_) => {
                            return Err(
                                FaultView(StarAttr(val_const::ERR_BOUND_ONLY_SPAN)).into_error()
                            );
                        }
                    }
                } else if let RyoData::Expr(val) = *data {
                    KeyExprCost {
                        bytes: TickCount(val.payload_bytes.0.max(64_usize)),
                        nodes: val.nodes,
                        depth: val.depth,
                    }
                } else {
                    return Err(FaultView(StarAttr(val_const::ERR_EXPECTED_EXPR_ARG)).into_error());
                }
            }
            ArgNode::List(items) => KeyExprCost {
                bytes: self.estimate_list(items.as_slice(), budget)?,
                nodes: TickCount(1_usize),
                depth: ArenaDepth(0_usize),
            },
            ArgNode::None | ArgNode::Tuple(_) | ArgNode::Dict(_) => {
                return Err(FaultView(StarAttr(val_const::ERR_EXPECTED_EXPR_ARG)).into_error());
            }
        };
        if cost.bytes.0 > budget.0 {
            return Err(FaultView(StarAttr(constants::ERR_NATIVE_BUDGET)).into_error());
        }
        Ok(cost)
    }

    /// Estimate any borrowed expression argument (including tuples) enforcing bytes, `MAX_LOWER_NODES`, and `MAX_LOWER_DEPTH`.
    pub(crate) fn estimate_expr(
        self,
        idx: ArgIdx,
        budget: DslByteBudget,
    ) -> Result<TickCount, DslError> {
        let ArgNode::Tuple(items) = self.0.node(idx)? else {
            return Ok(self.estimate_scalar(idx, budget)?.bytes);
        };
        if items.len() < 2_usize {
            return Err(FaultView(StarAttr(val_const::ERR_TUPLE_MIN_TWO)).into_error());
        }
        BudgetView(TickCount(items.len().saturating_add(1_usize)))
            .check_with_depth(ArenaDepth(1_usize))?;
        let mut total_bytes = 64_usize;
        let mut total_nodes = 1_usize;
        let mut max_depth = 0_usize;
        if total_bytes > budget.0 {
            return Err(FaultView(StarAttr(constants::ERR_NATIVE_BUDGET)).into_error());
        }
        for &child in items {
            let rem = DslByteBudget(budget.0.saturating_sub(total_bytes));
            let child_cost = self.estimate_scalar(child, rem)?;
            total_nodes = total_nodes.saturating_add(child_cost.nodes.0);
            max_depth = max_depth.max(child_cost.depth.0);
            BudgetView(TickCount(total_nodes))
                .check_with_depth(ArenaDepth(max_depth.saturating_add(1_usize)))?;
            total_bytes = total_bytes.saturating_add(child_cost.bytes.0);
            if total_bytes > budget.0 {
                return Err(FaultView(StarAttr(constants::ERR_NATIVE_BUDGET)).into_error());
            }
        }
        Ok(TickCount(total_bytes))
    }
}
