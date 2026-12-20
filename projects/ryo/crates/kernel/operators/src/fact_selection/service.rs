//! Acquire one selected relation and account for the first valid loan.
use super::concepts::fill_accounting::interface::FillAccountingServicePort;
use super::interface::FactSelectionServicePort;
use crate::fact_reader::interface::FactReaderServicePort;
use crate::fact_reader::types::FactSource;
use crate::file_resources::interface::FileResourcesServicePort;
use crate::frame_owner::types::FrameLoan;
use crate::operator_catalog::errors::OperatorFault;
use crate::plan_inputs::interface::PlanInputsServicePort;
use crate::relation_fill::interface::RelationFillServicePort as _;
use crate::run::concepts::frame_access::interface::FrameAccessServicePort;
use crate::run::concepts::frame_storage::interface::FrameStorageServicePort as _;
use crate::run::concepts::input_store::interface::InputStoreServicePort as _;
use crate::run::types::{FactRows, FileBuffers, OverflowEpoch};
use crate::write_policy::interface::WritePolicyServicePort;
use instrumentation::{Instruments, MeasurementCount};
use ryo_table::stored_read::interface::StoredReadServicePort as _;
use ryo_table::worker_tables::interface::WorkerTablesServicePort as Tables;
use std::cell::OnceCell;

/// Active file demand binding worker write policy to one mutable file frame.
pub(super) struct FactSession<'a, I, B, P, R> {
    /// Recorder and write policy shared by all acquisitions.
    instruments: &'a I,
    /// Retained storage present only during a demand.
    buffers: &'a mut B,
    /// Provider that selects the concrete fill implementation.
    inputs: &'a mut P,
    /// Current file dictionary.
    resources: &'a mut R,
}

/// Worker policy for the initial acquisition and subsequent loans.
pub(super) struct FactSelectionService<State>(State);
impl<I: WritePolicyServicePort> FactSelectionService<I> {
    /// Retain this worker’s recorder for the lifetime of the policy.
    pub(super) fn new<K>(instruments: K, select: impl FnOnce(K) -> I) -> Self
    where
        K: Instruments,
        I: WritePolicyServicePort<Kit = K>,
    {
        Self(select(instruments))
    }
}
impl<I: WritePolicyServicePort> FactSelectionServicePort for FactSelectionService<I> {
    type Kit = I::Kit;
    type Writes = I;
    fn writes(&self) -> &I {
        &self.0
    }
    fn observer(&self) -> &I::Kit {
        self.0.observer()
    }
    type Session<'a, S, P, R>
        = FactSelectionService<FactSession<'a, I, FileBuffers<S>, P, R>>
    where
        Self: 'a,
        S: Tables + 'a,
        P: PlanInputsServicePort<S> + 'a,
        R: FileResourcesServicePort + 'a;
}

impl<'a, I, S: Tables, P, R, F: FactSelectionServicePort<Writes = I>>
    From<(
        &'a F,
        FrameLoan<&'a mut FileBuffers<S>>,
        &'a mut P,
        &'a mut R,
    )> for FactSelectionService<FactSession<'a, I, FileBuffers<S>, P, R>>
{
    fn from(
        (owner, frame, inputs, resources): (
            &'a F,
            FrameLoan<&'a mut FileBuffers<S>>,
            &'a mut P,
            &'a mut R,
        ),
    ) -> Self {
        Self(FactSession {
            instruments: owner.writes(),
            buffers: frame.0,
            inputs,
            resources,
        })
    }
}
impl<I, S: Tables, P, R> FrameAccessServicePort
    for FactSelectionService<FactSession<'_, I, FileBuffers<S>, P, R>>
{
    type Store = S;
    fn frame_state(&mut self) -> &mut FileBuffers<S> {
        self.0.buffers
    }
}

impl<I, S: Tables, P, R> FillAccountingServicePort
    for &mut FactSelectionService<FactSession<'_, I, FileBuffers<S>, P, R>>
{
    type Store = S;
    fn read_new_fact<'t>(
        self,
        source: FactSource<'_>,
        slot: &'t OnceCell<S::Table>,
        facts: FactRows<S::Table>,
    ) -> Result<S::Reader<'t>, OperatorFault>
    where
        S: 't,
    {
        let state = &mut self.0.buffers.scratch;
        let newly_filled = state.fills.0.insert(source.relation);
        // A successful provider fill survives a refused loan. Only the first
        // validated table can establish emptiness for the stop memo.
        let reader = self
            .0
            .buffers
            .store
            .read_filled_fact(source, slot, facts)
            .inspect_err(|_| {
                if newly_filled {
                    state.pending_loans.push(source.relation);
                }
            })?;
        if !newly_filled {
            let Some(index) = state
                .pending_loans
                .iter()
                .position(|&relation| relation == source.relation)
            else {
                return Ok(reader);
            };
            let _resolved = state.pending_loans.swap_remove(index);
        }
        if usize::from(reader.rows()) == 0 {
            let rel_ord = u32::from(source.relation);
            if rel_ord < u64::BITS {
                state.empty_fills_mask.0 |= 1_u64 << rel_ord;
            } else if let Some(next) = state.empty_fills_overflow.0.checked_add(1) {
                state.empty_fills_overflow = OverflowEpoch(next);
            } else {
                state.empty_fills_overflow = OverflowEpoch(0);
                self.clear_known();
            }
        }
        Ok(reader)
    }
}

impl<I: WritePolicyServicePort, S: Tables, P: PlanInputsServicePort<S>, R: FileResourcesServicePort>
    FactReaderServicePort<S> for FactSelectionService<FactSession<'_, I, FileBuffers<S>, P, R>>
{
    fn read_fact<'t>(
        mut self,
        source: FactSource<'_>,
        slot: &'t OnceCell<S::Table>,
    ) -> Result<S::Reader<'t>, OperatorFault>
    where
        S: 't,
    {
        let relation = source.relation;
        if self.0.buffers.scratch.fills.0.contains(&relation) {
            let facts = self.0.inputs.facts(relation);
            if self.0.buffers.scratch.pending_loans.contains(&relation) {
                return self.read_new_fact(source, slot, facts);
            }
            return self.0.buffers.store.read_filled_fact(source, slot, facts);
        }
        let start = self
            .0
            .instruments
            .observer()
            .enter(crate::run::constants::FILL.into());
        let filled = P::Fill::from((
            &mut *self.0.inputs,
            I::Writer::from((self.0.instruments, &mut self.0.buffers.store)),
            self.0.resources.symbols(),
        ))
        .fill(relation, source.into())
        .and_then(|()| {
            let facts = self.0.inputs.facts(relation);
            self.read_new_fact(source, slot, facts)
        });
        let rows = filled
            .as_ref()
            .map_or(0, |reader| usize::from(reader.rows()));
        self.0.instruments.observer().leave(
            start,
            &[MeasurementCount {
                name: crate::run::constants::ROWS_OUT.into(),
                value: u64::try_from(rows).unwrap_or(u64::MAX).into(),
            }],
        );
        filled
    }
}
