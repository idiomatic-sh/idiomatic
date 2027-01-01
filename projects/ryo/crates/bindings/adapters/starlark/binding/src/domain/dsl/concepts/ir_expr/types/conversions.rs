//! Leaf `From` conversions for budgeted `ExprVal`, `CondVal`, and `SeriesVal`.

use super::super::super::ir_ids::types::{ArenaDepth, TickCount};
use super::{BudgetedFlow, CondVal, ExprOrigin, ExprVal, FlowHandle, SeriesVal};
use ryo::query::select::{Cond, Expr, Flow, WindowSeries};
use std::sync::Arc;

impl From<Expr> for ExprVal {
    fn from(expr: Expr) -> Self {
        Self {
            expr,
            origin: ExprOrigin::Compound,
            nodes: TickCount(1_usize),
            depth: ArenaDepth(0_usize),
            payload_bytes: TickCount(64_usize),
        }
    }
}

impl From<Flow> for ExprVal {
    fn from(flow: Flow) -> Self {
        Self {
            expr: Expr::flow(flow.clone()),
            origin: ExprOrigin::Flow(FlowHandle(Arc::new(flow))),
            nodes: TickCount(1_usize),
            depth: ArenaDepth(0_usize),
            payload_bytes: TickCount(128_usize),
        }
    }
}

impl From<BudgetedFlow> for ExprVal {
    fn from(value: BudgetedFlow) -> Self {
        Self {
            expr: Expr::flow(value.flow.clone()),
            origin: ExprOrigin::Flow(FlowHandle(Arc::new(value.flow))),
            nodes: TickCount(1_usize),
            depth: ArenaDepth(0_usize),
            payload_bytes: value.payload_bytes,
        }
    }
}

impl From<Cond> for CondVal {
    fn from(cond: Cond) -> Self {
        Self {
            cond,
            payload_bytes: TickCount(128_usize),
        }
    }
}

impl From<WindowSeries> for SeriesVal {
    fn from(series: WindowSeries) -> Self {
        Self {
            series,
            nodes: TickCount(1_usize),
            depth: ArenaDepth(0_usize),
            payload_bytes: TickCount(64_usize),
        }
    }
}
