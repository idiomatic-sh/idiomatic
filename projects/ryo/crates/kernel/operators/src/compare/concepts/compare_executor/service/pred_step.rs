//! Loop-free single-frame transition methods for unified iterative predicate and subquery evaluation.

use super::super::super::super::errors::CompareExecError;
use super::super::super::super::schema::RelationSet;
use super::super::super::ir::schema::{
    BindingIndex, BucketId, ColumnIndex, CompiledAntijoin, CompiledComparePred, CompiledGroupCount,
    CompiledSubquery, ExistencePolarity, ProbeCount, ScalarInt, SubqueryId,
};
use super::super::schema::EvalValue;
use super::super::types::{
    AntijoinBucketFrame, AntijoinCheckPhase, BoundRow, BucketRowEntry, BuiltAntijoin,
    BuiltGroupCount, BuiltSubquery, CursorPos, EvalOutcome, EvalPredFrame, EvalPredState,
    GroupCountAllFrame, GroupCountDistinctFrame, KeyCellOutcome, KeyOutcome, KeySide,
    PendingCandidateRow, PendingMultiplicity, PredVerdict,
};
use super::{ctx, cycle, eval, eval_step, ops};
use rustc_hash::{FxBuildHasher, FxHashSet};
use ryo_language::Flag;
use ryo_plan::compare_plan::types::CompareDistinct;

/// Apply existential polarity (`Present` vs `Absent`) to a match verdict.
const fn apply_polarity(polarity: ExistencePolarity, found: PredVerdict) -> PredVerdict {
    match (polarity, found) {
        (ExistencePolarity::Present, PredVerdict::Matched)
        | (ExistencePolarity::Absent, PredVerdict::Rejected) => PredVerdict::Matched,
        (ExistencePolarity::Present, PredVerdict::Rejected)
        | (ExistencePolarity::Absent, PredVerdict::Matched) => PredVerdict::Rejected,
    }
}

impl<'a, 'p> EvalPredState<'a, '_, '_, 'p> {
    /// Push a merged row-binding buffer copying active rows `..inner_idx` with a trailing slot.
    fn push_merged_slots(&mut self, inner_idx: BindingIndex) {
        let active_rows = match self.slot_stack.last() {
            Some(top) => top.as_slice(),
            None => self.base_rows,
        };
        let copy_len = active_rows.len().min(inner_idx.0);
        let mut merged = Vec::with_capacity(inner_idx.0 + 1_usize);
        if let Some(prefix) = active_rows.get(..copy_len) {
            merged.extend_from_slice(prefix);
        }
        merged.resize(inner_idx.0 + 1_usize, BoundRow::Empty);
        self.slot_stack.push(merged);
    }

    /// Initiate an antijoin/semijoin probe on `self`.
    fn probe_antijoin(
        &mut self,
        id: SubqueryId,
        spec: &'p CompiledAntijoin,
        built: &'p BuiltAntijoin<'a>,
    ) -> Result<(), CompareExecError> {
        let active_rows = match self.slot_stack.last() {
            Some(top) => top.as_slice(),
            None => self.base_rows,
        };
        match built {
            BuiltAntijoin::Uncorrelated { any_row } => {
                let found = match *any_row {
                    Flag::Raised => PredVerdict::Matched,
                    Flag::Lowered => PredVerdict::Rejected,
                };
                self.verdict = apply_polarity(spec.polarity, found);
            }
            BuiltAntijoin::KeySet { keys } => {
                self.budget.key_probes =
                    ProbeCount(self.budget.key_probes.0.saturating_add(1_usize));
                let found = match eval::eval_join_key(
                    spec.key_pairs.as_slice(),
                    KeySide::Probe,
                    active_rows,
                )? {
                    KeyOutcome::Ready(key) if keys.contains(&key) => PredVerdict::Matched,
                    KeyOutcome::Ready(_) | KeyOutcome::Absent => PredVerdict::Rejected,
                };
                self.verdict = apply_polarity(spec.polarity, found);
            }
            BuiltAntijoin::Buckets {
                table,
                key_to_bucket,
                bucket_rows,
            } => {
                let key_out =
                    eval::eval_join_key(spec.key_pairs.as_slice(), KeySide::Probe, active_rows)?;
                if let KeyOutcome::Ready(key) = key_out
                    && let Some(&bucket_id) = key_to_bucket.get(&key)
                    && let Some(candidates) = bucket_rows.get(bucket_id.0)
                {
                    let inner_idx = BindingIndex(usize::from(spec.inner_binding));
                    self.push_merged_slots(inner_idx);
                    self.frames
                        .push(EvalPredFrame::AntijoinBuckets(AntijoinBucketFrame {
                            id,
                            spec,
                            table,
                            bucket_id,
                            candidates: candidates.as_slice(),
                            pos: CursorPos(0_usize),
                            phase: AntijoinCheckPhase::NextCandidate,
                        }));
                } else {
                    self.verdict = apply_polarity(spec.polarity, PredVerdict::Rejected);
                }
            }
        }
        Ok(())
    }

    /// Push the appropriate bucketed group-count candidate frame onto `self`.
    fn push_group_count_bucket(
        &mut self,
        id: SubqueryId,
        spec: &'p CompiledGroupCount,
        table: &'a RelationSet,
        bucket_id: BucketId,
        candidates: &'p [BucketRowEntry],
        rhs_num: ScalarInt,
    ) {
        let inner_idx = BindingIndex(usize::from(spec.inner_binding));
        self.push_merged_slots(inner_idx);
        match spec.distinct {
            CompareDistinct::AllRows => {
                self.frames
                    .push(EvalPredFrame::GroupCountAllBuckets(GroupCountAllFrame {
                        id,
                        spec,
                        table,
                        bucket_id,
                        candidates,
                        pos: CursorPos(0_usize),
                        total: ScalarInt(0_i64),
                        rhs_num,
                        pending_mult: PendingMultiplicity::Empty,
                    }));
            }
            CompareDistinct::Column(col) => {
                self.frames.push(EvalPredFrame::GroupCountDistinctBuckets(
                    GroupCountDistinctFrame {
                        id,
                        spec,
                        table,
                        bucket_id,
                        candidates,
                        pos: CursorPos(0_usize),
                        col_idx: ColumnIndex(usize::from(col)),
                        seen: FxHashSet::with_hasher(FxBuildHasher),
                        rhs_num,
                        pending_row: PendingCandidateRow::Empty,
                    },
                ));
            }
        }
    }

    /// Initiate a group-count probe on `self`.
    fn probe_group_count(
        &mut self,
        id: SubqueryId,
        spec: &'p CompiledGroupCount,
        built: &'p BuiltGroupCount<'a>,
    ) -> Result<(), CompareExecError> {
        let active_rows = match self.slot_stack.last() {
            Some(top) => top.as_slice(),
            None => self.base_rows,
        };
        let EvalOutcome::Value(EvalValue::Num(rhs_num)) =
            eval_step::eval_expr(&spec.rhs, active_rows)?
        else {
            self.verdict = PredVerdict::Rejected;
            return Ok(());
        };
        match built {
            BuiltGroupCount::Uncorrelated { count } => {
                self.verdict = match eval::apply_ordering(spec.comparison, count.cmp(&rhs_num)) {
                    Flag::Raised => PredVerdict::Matched,
                    Flag::Lowered => PredVerdict::Rejected,
                };
            }
            BuiltGroupCount::DirectCounts { counts } => {
                self.budget.key_probes =
                    ProbeCount(self.budget.key_probes.0.saturating_add(1_usize));
                let actual = match eval::eval_join_key(
                    spec.key_pairs.as_slice(),
                    KeySide::Probe,
                    active_rows,
                )? {
                    KeyOutcome::Ready(key) => match counts.get(&key) {
                        Some(&count) => count,
                        None => ScalarInt(0_i64),
                    },
                    KeyOutcome::Absent => ScalarInt(0_i64),
                };
                self.verdict = match eval::apply_ordering(spec.comparison, actual.cmp(&rhs_num)) {
                    Flag::Raised => PredVerdict::Matched,
                    Flag::Lowered => PredVerdict::Rejected,
                };
            }
            BuiltGroupCount::Buckets {
                table,
                key_to_bucket,
                bucket_rows,
            } => {
                let key_out =
                    eval::eval_join_key(spec.key_pairs.as_slice(), KeySide::Probe, active_rows)?;
                if let KeyOutcome::Ready(key) = key_out
                    && let Some(&bucket_id) = key_to_bucket.get(&key)
                    && let Some(candidates) = bucket_rows.get(bucket_id.0)
                {
                    self.push_group_count_bucket(
                        id,
                        spec,
                        table,
                        bucket_id,
                        candidates.as_slice(),
                        rhs_num,
                    );
                } else {
                    self.verdict =
                        match eval::apply_ordering(spec.comparison, ScalarInt(0_i64).cmp(&rhs_num))
                        {
                            Flag::Raised => PredVerdict::Matched,
                            Flag::Lowered => PredVerdict::Rejected,
                        };
                }
            }
        }
        Ok(())
    }

    /// Step one candidate of an `AntijoinBucketFrame`.
    fn step_antijoin_bucket(
        &mut self,
        mut frame: AntijoinBucketFrame<'a, 'p>,
    ) -> Result<(), CompareExecError> {
        if frame.phase == AntijoinCheckPhase::AwaitingResidual
            && self.verdict == PredVerdict::Matched
        {
            drop(self.slot_stack.pop());
            self.verdict = apply_polarity(frame.spec.polarity, PredVerdict::Matched);
            return Ok(());
        }
        let Some(&cand_idx) = frame.candidates.get(frame.pos.0) else {
            drop(self.slot_stack.pop());
            self.verdict = apply_polarity(frame.spec.polarity, PredVerdict::Rejected);
            return Ok(());
        };
        frame.pos = CursorPos(frame.pos.0 + 1_usize);
        if frame.candidates.len() > 1_usize {
            ctx::charge_probe(self.budget)?;
            ctx::charge_key_bucket(self.budget, frame.id, frame.bucket_id)?;
        } else {
            self.budget.key_probes = ProbeCount(self.budget.key_probes.0.saturating_add(1_usize));
        }
        let Some(cand_row) = frame.table.rows.get(cand_idx.0) else {
            frame.phase = AntijoinCheckPhase::NextCandidate;
            self.frames.push(EvalPredFrame::AntijoinBuckets(frame));
            return Ok(());
        };
        let inner_idx = usize::from(frame.spec.inner_binding);
        if let Some(top) = self.slot_stack.last_mut()
            && let Some(slot) = top.get_mut(inner_idx)
        {
            *slot = BoundRow::Row(cand_row);
        }
        let residual = frame.spec.residual.as_slice();
        frame.phase = AntijoinCheckPhase::AwaitingResidual;
        self.frames.push(EvalPredFrame::AntijoinBuckets(frame));
        self.verdict = PredVerdict::Matched;
        self.frames.push(EvalPredFrame::ConjSlice {
            preds: residual,
            next_idx: CursorPos(0_usize),
        });
        Ok(())
    }

    /// Step one candidate of a `GroupCountAllFrame`.
    fn step_group_count_all(
        &mut self,
        mut frame: GroupCountAllFrame<'a, 'p>,
    ) -> Result<(), CompareExecError> {
        if let PendingMultiplicity::Ready(mult) = frame.pending_mult
            && self.verdict == PredVerdict::Matched
        {
            frame.total = ScalarInt(frame.total.0.saturating_add(mult.0));
        }
        let Some(&entry) = frame.candidates.get(frame.pos.0) else {
            drop(self.slot_stack.pop());
            self.verdict = match eval::apply_ordering(
                frame.spec.comparison,
                frame.total.cmp(&frame.rhs_num),
            ) {
                Flag::Raised => PredVerdict::Matched,
                Flag::Lowered => PredVerdict::Rejected,
            };
            return Ok(());
        };
        frame.pos = CursorPos(frame.pos.0 + 1_usize);
        if frame.candidates.len() > 1_usize {
            ctx::charge_probe(self.budget)?;
            ctx::charge_key_bucket(self.budget, frame.id, frame.bucket_id)?;
        } else {
            self.budget.key_probes = ProbeCount(self.budget.key_probes.0.saturating_add(1_usize));
        }
        let Some(cand_row) = frame.table.rows.get(entry.row_index.0) else {
            frame.pending_mult = PendingMultiplicity::Empty;
            self.frames.push(EvalPredFrame::GroupCountAllBuckets(frame));
            return Ok(());
        };
        let inner_idx = usize::from(frame.spec.inner_binding);
        if let Some(top) = self.slot_stack.last_mut()
            && let Some(slot) = top.get_mut(inner_idx)
        {
            *slot = BoundRow::Row(cand_row);
        }
        let residual = frame.spec.residual.as_slice();
        frame.pending_mult = PendingMultiplicity::Ready(entry.multiplicity);
        self.frames.push(EvalPredFrame::GroupCountAllBuckets(frame));
        self.verdict = PredVerdict::Matched;
        self.frames.push(EvalPredFrame::ConjSlice {
            preds: residual,
            next_idx: CursorPos(0_usize),
        });
        Ok(())
    }

    /// Step one candidate of a `GroupCountDistinctFrame`.
    fn step_group_count_distinct(
        &mut self,
        mut frame: GroupCountDistinctFrame<'a, 'p>,
    ) -> Result<(), CompareExecError> {
        if let PendingCandidateRow::Ready(prev_row) = frame.pending_row
            && self.verdict == PredVerdict::Matched
        {
            let Some(cell) = prev_row.cells.get(frame.col_idx.0) else {
                return Err(CompareExecError::ColumnOutOfBounds);
            };
            if let KeyCellOutcome::Cell(key_cell) = ops::cell_to_key_cell(cell) {
                frame.seen.extend([key_cell]);
            }
        }
        let Some(&entry) = frame.candidates.get(frame.pos.0) else {
            drop(self.slot_stack.pop());
            let count = match i64::try_from(frame.seen.len()) {
                Ok(num) => ScalarInt(num),
                Err(_) => return Err(CompareExecError::JoinExplosion),
            };
            self.verdict =
                match eval::apply_ordering(frame.spec.comparison, count.cmp(&frame.rhs_num)) {
                    Flag::Raised => PredVerdict::Matched,
                    Flag::Lowered => PredVerdict::Rejected,
                };
            return Ok(());
        };
        frame.pos = CursorPos(frame.pos.0 + 1_usize);
        if frame.candidates.len() > 1_usize {
            ctx::charge_probe(self.budget)?;
            ctx::charge_key_bucket(self.budget, frame.id, frame.bucket_id)?;
        } else {
            self.budget.key_probes = ProbeCount(self.budget.key_probes.0.saturating_add(1_usize));
        }
        let Some(cand_row) = frame.table.rows.get(entry.row_index.0) else {
            frame.pending_row = PendingCandidateRow::Empty;
            self.frames
                .push(EvalPredFrame::GroupCountDistinctBuckets(frame));
            return Ok(());
        };
        let inner_idx = usize::from(frame.spec.inner_binding);
        if let Some(top) = self.slot_stack.last_mut()
            && let Some(slot) = top.get_mut(inner_idx)
        {
            *slot = BoundRow::Row(cand_row);
        }
        let residual = frame.spec.residual.as_slice();
        frame.pending_row = PendingCandidateRow::Ready(cand_row);
        self.frames
            .push(EvalPredFrame::GroupCountDistinctBuckets(frame));
        self.verdict = PredVerdict::Matched;
        self.frames.push(EvalPredFrame::ConjSlice {
            preds: residual,
            next_idx: CursorPos(0_usize),
        });
        Ok(())
    }
}

/// Dispatch one popped `EvalPredFrame` on `state` without any inner loop.
pub(super) fn step_pred_frame<'a, 'p>(
    frame: EvalPredFrame<'a, 'p>,
    state: &mut EvalPredState<'a, '_, '_, 'p>,
) -> Result<(), CompareExecError> {
    match frame {
        EvalPredFrame::Eval(node) => {
            let active_rows = match state.slot_stack.last() {
                Some(top) => top.as_slice(),
                None => state.base_rows,
            };
            match node {
                CompiledComparePred::True => state.verdict = PredVerdict::Matched,
                CompiledComparePred::Compare(comp) => {
                    state.verdict = match eval::eval_comparison(comp.as_ref(), active_rows)? {
                        Flag::Raised => PredVerdict::Matched,
                        Flag::Lowered => PredVerdict::Rejected,
                    };
                }
                CompiledComparePred::Subquery(id) => {
                    state.frames.push(EvalPredFrame::ProbeSubquery(*id));
                }
                CompiledComparePred::Cycle(id) => {
                    state.verdict = match cycle::eval_cycle(*id, active_rows, state.indexes)? {
                        Flag::Raised => PredVerdict::Matched,
                        Flag::Lowered => PredVerdict::Rejected,
                    };
                }
                CompiledComparePred::And(lhs, rhs) => {
                    state.frames.push(EvalPredFrame::AndRhs(rhs));
                    state.frames.push(EvalPredFrame::Eval(lhs));
                }
                CompiledComparePred::Or(lhs, rhs) => {
                    state.frames.push(EvalPredFrame::OrRhs(rhs));
                    state.frames.push(EvalPredFrame::Eval(lhs));
                }
            }
        }
        EvalPredFrame::AndRhs(rhs) => {
            if state.verdict == PredVerdict::Matched {
                state.frames.push(EvalPredFrame::Eval(rhs));
            }
        }
        EvalPredFrame::OrRhs(rhs) => {
            if state.verdict == PredVerdict::Rejected {
                state.frames.push(EvalPredFrame::Eval(rhs));
            }
        }
        EvalPredFrame::ConjSlice { preds, next_idx } => {
            if state.verdict == PredVerdict::Matched
                && let Some(pred) = preds.get(next_idx.0)
            {
                state.frames.push(EvalPredFrame::ConjSlice {
                    preds,
                    next_idx: CursorPos(next_idx.0 + 1_usize),
                });
                state.frames.push(EvalPredFrame::Eval(pred));
            }
        }
        EvalPredFrame::ProbeSubquery(id) => {
            let indexes = state.indexes;
            let (Some(spec), Some(built)) = (
                indexes.subquery_specs.get(id.0),
                indexes.subqueries.get(id.0),
            ) else {
                return Err(CompareExecError::MissingSccIndex);
            };
            match (spec, built) {
                (CompiledSubquery::Antijoin(anti), BuiltSubquery::Antijoin(idx)) => {
                    state.probe_antijoin(id, anti, idx)?;
                }
                (CompiledSubquery::GroupCount(gc), BuiltSubquery::GroupCount(idx)) => {
                    state.probe_group_count(id, gc, idx)?;
                }
                _ => return Err(CompareExecError::MissingSccIndex),
            }
        }
        EvalPredFrame::AntijoinBuckets(bucket) => state.step_antijoin_bucket(bucket)?,
        EvalPredFrame::GroupCountAllBuckets(bucket) => state.step_group_count_all(bucket)?,
        EvalPredFrame::GroupCountDistinctBuckets(bucket) => {
            state.step_group_count_distinct(bucket)?;
        }
    }
    Ok(())
}
