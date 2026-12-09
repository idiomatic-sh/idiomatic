//! Crossing projection deduplication registry and per-file carried block batching.

use super::types::{CarriedBlock, CarriedInput, CarryTable, CrossingOutput};
use rustc_hash::FxHashMap;
use ryo_operators::PlanNodeId;
use ryo_plan::{BindingNumber, Crossing, CrossingBound, RuleCut};
use ryo_programs::BoundPrograms;
use ryo_table::{ColumnNumber, Count, RowCount, StoredRead as _, Tables};

/// Whether a carried crossing may reuse a registered unrestricted [`CrossingOutput`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum CarryRestriction {
    /// Local coverage is complete: shared output deduplication is permitted.
    Unrestricted,
    /// Local coverage has partial reads: stage an independent block.
    Restricted,
}

/// Whether a per-file [`CarryBatch`] has staged any non-empty blocks.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum BatchPopulation {
    /// No non-empty carried blocks staged.
    Empty,
    /// At least one carried block awaits `CrossFileSink::carry`.
    NonEmpty,
}

/// Key addressing one crossing slot within a prepared target group.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) struct CrossingSlot {
    /// Per-group binding ordinal.
    pub binding: BindingNumber,
    /// Crossing ordinal within `RuleCut::Split`.
    pub index: Count,
}

/// Structural identity of a reusable unrestricted crossing projection.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
struct CrossingKeySignature {
    /// Merged plan node producing the crossing rows.
    node: PlanNodeId,
    /// Ordered retained columns read by cross-file consumers.
    retained: Box<[ColumnNumber]>,
}

/// Assigns deduplicated [`CrossingOutput`] numbers to unrestricted crossings free of demands
/// and tree/key filters within one prepared target.
#[derive(Clone, Debug, Default)]
pub(crate) struct CrossingRegistry {
    /// Map from structural projection key to canonical output number.
    outputs: FxHashMap<CrossingKeySignature, CrossingOutput>,
    /// Per crossing slot registered output when eligible for sharing.
    by_crossing: FxHashMap<CrossingSlot, CrossingOutput>,
}

impl CrossingRegistry {
    /// Registers every eligible crossing of `binding` from `bound`.
    pub(crate) fn register_binding(&mut self, bound: &BoundPrograms, binding: BindingNumber) {
        let RuleCut::Split(cut) = ryo_programs::bound_cut(bound, binding) else {
            return;
        };
        for (idx, crossing) in cut.crossing.iter().enumerate() {
            if let Some(output) = self.identify_crossing(bound, binding, crossing) {
                let slot = CrossingSlot {
                    binding,
                    index: Count::from(idx),
                };
                let _old = self.by_crossing.insert(slot, output);
            }
        }
    }

    /// Identifies a crossing when it has no demand bound and no literal key filters.
    fn identify_crossing(
        &mut self,
        bound: &BoundPrograms,
        binding: BindingNumber,
        crossing: &Crossing,
    ) -> Option<CrossingOutput> {
        if crossing.bound != CrossingBound::All || !crossing.keys.is_empty() {
            return None;
        }
        let node = ryo_programs::node(bound, binding, crossing.step);
        let key = CrossingKeySignature {
            node,
            retained: crossing.columns.0.clone(),
        };
        let next_id = u32::try_from(self.outputs.len()).unwrap_or(u32::MAX);
        let output = *self.outputs.entry(key).or_insert(CrossingOutput(next_id));
        Some(output)
    }

    /// Returns the shared [`CrossingOutput`] for `slot` if registered.
    #[must_use = "Use the registered CrossingOutput to share carried blocks across unrestricted rules."]
    pub(crate) fn output_of(&self, slot: CrossingSlot) -> Option<CrossingOutput> {
        self.by_crossing.get(&slot).copied()
    }
}

/// One queued crossing table awaiting single-call handover through `CrossFileSink::carry`.
pub(crate) struct StagedCarry<T> {
    /// Dense block number assigned for this file.
    pub block: CarriedBlock,
    /// Shared store table handle (cheap clone, zero cell copies).
    pub table: T,
    /// Retained columns for packing.
    pub retained: Box<[ColumnNumber]>,
}

/// Accumulates distinct carried blocks for one visited file before calling `CrossFileSink::carry`.
pub(crate) struct CarryBatch<S>
where
    S: Tables,
{
    /// Ordered blocks to stream to `CrossFileSink::carry`.
    staged: Vec<StagedCarry<S::Table>>,
    /// Already-assigned block numbers for shared unrestricted [`CrossingOutput`]s.
    shared: FxHashMap<CrossingOutput, CarriedInput>,
}

impl<S> Default for CarryBatch<S>
where
    S: Tables,
{
    fn default() -> Self {
        Self {
            staged: Vec::new(),
            shared: FxHashMap::default(),
        }
    }
}

impl<S> CarryBatch<S>
where
    S: Tables,
{
    /// Records one crossing's table, reusing a registered [`CrossingOutput`] when `Unrestricted`
    /// and allocating block numbers from the file-wide monotonic `next_block` counter.
    pub(crate) fn stage(
        &mut self,
        output: Option<CrossingOutput>,
        restriction: CarryRestriction,
        table: S::Table,
        row_count: RowCount,
        retained: &[ColumnNumber],
        next_block: &mut CarriedBlock,
    ) -> CarriedInput {
        if restriction == CarryRestriction::Unrestricted
            && let Some(key) = output
            && let Some(&existing) = self.shared.get(&key)
        {
            return existing;
        }
        let input = if usize::from(row_count) == 0_usize {
            CarriedInput::Empty
        } else {
            let block = *next_block;
            *next_block = CarriedBlock::from(u32::from(block).saturating_add(1_u32));
            self.staged.push(StagedCarry {
                block,
                table,
                retained: retained.to_vec().into_boxed_slice(),
            });
            CarriedInput::Block(block)
        };
        if restriction == CarryRestriction::Unrestricted
            && let Some(key) = output
        {
            let _old = self.shared.insert(key, input);
        }
        input
    }

    /// Borrows all staged blocks as [`CarryTable`] descriptors for one `CrossFileSink::carry` call.
    #[must_use = "Pass the built CarryTable slice to CrossFileSink::carry."]
    pub(crate) fn as_carry_tables(&self) -> Vec<CarryTable<'_, S::Table>> {
        self.staged
            .iter()
            .map(|item| CarryTable {
                block: item.block,
                table: &item.table,
                retained: &item.retained,
            })
            .collect()
    }

    /// Reports whether any non-empty carried block was staged for this file.
    #[must_use = "Inspect whether this file produced any carried blocks."]
    pub(crate) const fn population(&self) -> BatchPopulation {
        if self.staged.is_empty() {
            BatchPopulation::Empty
        } else {
            BatchPopulation::NonEmpty
        }
    }
}

/// Checks a table handle's row count by consulting the store reader.
#[must_use = "Pass row_count to CarryBatch::stage."]
pub(crate) fn table_row_count<S>(
    buffers: &mut ryo_operators::FileBuffers<S>,
    table: &S::Table,
) -> RowCount
where
    S: Tables,
{
    let reader = ryo_operators::run::service::read(buffers, table);
    reader.rows()
}
