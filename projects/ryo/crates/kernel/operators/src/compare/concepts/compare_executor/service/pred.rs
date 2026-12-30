//! Unified single-worklist iterative predicate, subquery-probe, and local-filter evaluator.

use super::super::super::super::errors::CompareExecError;
use super::super::super::super::schema::CompareRow;
use super::super::super::ir::schema::{BindingIndex, CompiledComparePred, SubqueryId};
use super::super::types::{
    BoundRow, ClauseIndexes, CursorPos, EvalPredFrame, EvalPredState, JoinBudget, PredVerdict,
};
use super::{cycle, eval, pred_step};
use ryo_language::Flag;

impl EvalPredState<'_, '_, '_, '_> {
    /// Drain `self.frames` in one flat iterative worklist loop and return the final `Flag`.
    fn drain(&mut self) -> Result<Flag, CompareExecError> {
        while let Some(frame) = self.frames.pop() {
            pred_step::step_pred_frame(frame, self)?;
        }
        Ok(match self.verdict {
            PredVerdict::Matched => Flag::Raised,
            PredVerdict::Rejected => Flag::Lowered,
        })
    }
}

/// Probe one prebuilt hoisted subquery index by `SubqueryId`.
pub(super) fn probe_subquery<'a, 'p>(
    id: SubqueryId,
    outer_rows: &[BoundRow<'a>],
    indexes: &'p ClauseIndexes<'a, 'p>,
    budget: &mut JoinBudget,
) -> Result<Flag, CompareExecError> {
    let mut state = EvalPredState {
        base_rows: outer_rows,
        indexes,
        budget,
        frames: vec![EvalPredFrame::ProbeSubquery(id)],
        slot_stack: Vec::new(),
        verdict: PredVerdict::Rejected,
    };
    state.drain()
}

/// Evaluate a slice of conjunctive predicates against `rows`.
pub(super) fn eval_all_preds<'a, 'p>(
    preds: &'p [CompiledComparePred],
    rows: &[BoundRow<'a>],
    indexes: &'p ClauseIndexes<'a, 'p>,
    budget: &mut JoinBudget,
) -> Result<Flag, CompareExecError> {
    if preds.is_empty() {
        return Ok(Flag::Raised);
    }
    if let [single] = preds {
        match single {
            CompiledComparePred::True => return Ok(Flag::Raised),
            CompiledComparePred::Compare(comp) => {
                return eval::eval_comparison(comp.as_ref(), rows);
            }
            CompiledComparePred::Cycle(id) => return cycle::eval_cycle(*id, rows, indexes),
            CompiledComparePred::Subquery(_)
            | CompiledComparePred::And(..)
            | CompiledComparePred::Or(..) => {}
        }
    }
    let mut state = EvalPredState {
        base_rows: rows,
        indexes,
        budget,
        frames: vec![EvalPredFrame::ConjSlice {
            preds,
            next_idx: CursorPos(0_usize),
        }],
        slot_stack: Vec::new(),
        verdict: PredVerdict::Matched,
    };
    state.drain()
}

/// Evaluate single-binding local filters for `row` bound at `binding_idx`.
pub(super) fn eval_local_filters<'a, 'p>(
    filters: &'p [CompiledComparePred],
    binding_idx: BindingIndex,
    row: &'a CompareRow,
    indexes: &'p ClauseIndexes<'a, 'p>,
    budget: &mut JoinBudget,
) -> Result<Flag, CompareExecError> {
    if filters.is_empty() {
        return Ok(Flag::Raised);
    }
    let mut slots = vec![BoundRow::Empty; binding_idx.0 + 1_usize];
    if let Some(slot) = slots.get_mut(binding_idx.0) {
        *slot = BoundRow::Row(row);
    }
    eval_all_preds(filters, slots.as_slice(), indexes, budget)
}
