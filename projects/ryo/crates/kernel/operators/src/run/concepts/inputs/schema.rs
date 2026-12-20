//! The structure of the domain data and operations on that structure.

use crate::fact_reader::types::FactSource;
use crate::operator_catalog::types::OperatorCall;
use crate::prepare::types::{BoundSource, Demand, PreparedOverview, PreparedProgram, Producer};
use crate::run::types::{
    FrameColoring, FrameSlot, FrameSlotEntry, NodeTable, RunPhase, SlotDirty, TableHandle,
    WorkerStorage,
};
use crate::steps::schema::NodeAddress;
use crate::steps::types::PlanNodeId;
use instrumentation::CountAmount;
use rustc_hash::FxHashSet;
use ryo_table::table::types::RowCount;

impl<T> Default for FrameSlotEntry<T> {
    fn default() -> Self {
        FrameSlotEntry {
            owner: PlanNodeId::from(u32::MAX),
            value: NodeTable::Absent,
            dirty: SlotDirty::Clean,
        }
    }
}

/// Protected and uncolored nodes use the disjoint area beyond the colored slots.
impl From<(&FrameColoring, &FxHashSet<PlanNodeId>, PlanNodeId)> for FrameSlot {
    #[inline]
    fn from(
        (coloring, protected, node): (&FrameColoring, &FxHashSet<PlanNodeId>, PlanNodeId),
    ) -> Self {
        let ordinal = NodeAddress::from(node).0;
        let slot_usize = match coloring {
            FrameColoring::Identity => ordinal,
            FrameColoring::Colored(table) => {
                if !protected.is_empty() && protected.contains(&node) {
                    usize::from(table.slot_count).saturating_add(ordinal)
                } else {
                    match table.node_to_slot.get(ordinal).copied() {
                        Some(FrameSlot(slot)) if slot != u32::MAX => {
                            usize::try_from(slot).unwrap_or(ordinal)
                        }
                        _ => usize::from(table.slot_count).saturating_add(ordinal),
                    }
                }
            }
        };
        FrameSlot(ryo_table::table::types::Count::from(slot_usize).ordinal())
    }
}

/// Crate-internal wrapper for a borrowed [`NodeTable`] resolved from [`WorkerStorage`].
pub(crate) struct StorageTable<'a, T>(pub(crate) &'a NodeTable<TableHandle<T>>);

/// An occupied frame slot shadows the constant memo only for its current owner.
impl<'a, T, P> From<(&'a WorkerStorage<T, P>, PlanNodeId)> for StorageTable<'a, T> {
    #[inline]
    fn from((state, node): (&'a WorkerStorage<T, P>, PlanNodeId)) -> Self {
        let slot_idx =
            usize::try_from(FrameSlot::from((&state.coloring, &state.protected, node)).0)
                .unwrap_or(usize::MAX);
        if let Some(entry) = state.frame.get(slot_idx)
            && entry.owner == node
            && !matches!(entry.value, NodeTable::Absent)
        {
            return Self(&entry.value);
        }
        if state.constants.is_empty() {
            return Self(&NodeTable::Absent);
        }
        Self(state.constants.get(&node).unwrap_or(&NodeTable::Absent))
    }
}

impl From<(CountAmount, RowCount)> for InputCount {
    fn from((total, rows): (CountAmount, RowCount)) -> Self {
        let rows = u64::try_from(usize::from(rows)).unwrap_or(u64::MAX);
        Self(u64::from(total).saturating_add(rows).into())
    }
}
impl<'p, T, P>
    From<(
        &'p PreparedProgram,
        PlanNodeId,
        &WorkerStorage<T, P>,
        &RunPhase<'_>,
    )> for ProducerLoan<'p>
{
    fn from(
        (program, id, buffers, phase): (
            &'p PreparedProgram,
            PlanNodeId,
            &WorkerStorage<T, P>,
            &RunPhase<'_>,
        ),
    ) -> Self {
        let Some(node) = program.as_ref().nodes.get(NodeAddress::from(id).0) else {
            return Self::Node;
        };
        if matches!(phase, RunPhase::File(_))
            && matches!(StorageTable::from((buffers, id)).0, NodeTable::Absent)
            && node.fault.is_none()
            && matches!(node.call, OperatorCall::Base(_))
            && !matches!(node.sources.as_slice(), [BoundSource::Tree { .. }])
            && let [Producer::Relation(relation)] = node.producers.as_slice()
            && let Some(shape) = node.source_shapes.first()
        {
            return Self::Lent(FactSource {
                program,
                relation: *relation,
                shape,
            });
        }
        Self::Node
    }
}

impl<'p> From<FactSource<'p>> for &'p Demand {
    fn from(source: FactSource<'p>) -> Self {
        PreparedOverview::from(source.program)
            .demands
            .iter()
            .find(|entry| entry.input == source.relation)
            .map_or(&Demand::Exists, |entry| &entry.demand)
    }
}

/// Input row count after a saturating addition to the measured total.
pub(crate) struct InputCount(pub(crate) CountAmount);
/// Whether the current phase can lend an unmaterialized provider table directly.
pub(crate) enum ProducerLoan<'a> {
    /// An unmaterialized relation is available for file-local evaluation.
    Lent(FactSource<'a>),
    /// Evaluate the normal node path instead.
    Node,
}
