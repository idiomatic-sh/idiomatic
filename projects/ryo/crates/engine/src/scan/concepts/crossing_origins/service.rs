//! Crossing projection deduplication registry and per-file carried block batching.
use super::interface::{CrossingOriginsServicePort, CrossingTablesServicePort};
use super::types::CrossingNodePositions;
use super::types::{
    BatchPopulation, BoundSignature, CarryBatch, CarryRestriction, CarryTableOwnership,
    CrossingFilterOutcome, CrossingKeyFilter, CrossingKeySignature, CrossingLookup, CrossingOutput,
    CrossingRegistry, CrossingSlot, DemandSignature, FilteredCrossing, KeySignature, KeyWordTest,
    NodeColumnLookup, NodeColumnRole, SharedCarry, StageCarry, StagedCarry,
};
use crate::scan::constants::{NODE_COL_CHILD_BYTES, NODE_COL_ID_BYTES};
use crate::scan::types::{CarriedBlock, CarriedInput, ScanPoint};
use core::fmt::Debug;
use core::marker::PhantomData;
use instrumentation::Instruments;
use rustc_hash::{FxHashMap, FxHashSet};
use ryo_operators::worker_write::interface::WorkerWriteServicePort;
use ryo_plan::lower::types::BindingNumber;
use ryo_plan::partition::types::{Crossing, CrossingBound, CrossingKey, NodeDemand, RuleCut};
use ryo_programs::bind::types::{BoundCutView, BoundKey, BoundNodeView, BoundPrograms};
use ryo_relations::catalog::types::NodeExtent;
use ryo_symbols::lookup::types::TextBytes;
use ryo_table::stored_read::interface::StoredReadServicePort as _;
use ryo_table::table::schema::{ColumnNumber, Shape};
use ryo_table::table::types::TableOrdinal;
use ryo_table::table::types::{CellKind, CellWord, Count, Position, RowCount, RowNumber};
use ryo_table::table_write::interface::TableWriteServicePort as _;
use ryo_table::worker_tables::interface::WorkerTablesServicePort as Tables;
use ryo_tree::tree_read::types::{Element, FileColumns, FileSummary};

impl<T> Default for CarryBatch<T> {
    fn default() -> Self {
        Self {
            staged: Vec::new(),
            shared: FxHashMap::default(),
        }
    }
}

/// Canonicalizes a slice of crossing literal keys for structural deduplication.
fn canonicalize_keys(keys: &[CrossingKey]) -> Box<[KeySignature]> {
    keys.iter()
        .map(|key| KeySignature {
            column: key.column,
            text: key.text.clone(),
        })
        .collect()
}

/// Canonicalizes a [`NodeDemand`] tree by resolving per-rule step numbers to merged `PlanNodeId`s.
fn canonicalize_demand(
    bound: &BoundPrograms,
    binding: BindingNumber,
    demand: &NodeDemand,
) -> Option<DemandSignature> {
    Some(match demand {
        NodeDemand::Column { step, column, keys } => {
            let Ok(node) = BoundNodeView::from((bound, binding, *step)).0 else {
                return None;
            };
            DemandSignature::Column {
                node,
                column: *column,
                keys: canonicalize_keys(keys),
            }
        }
        NodeDemand::Children(inner, extent) => DemandSignature::Children(
            Box::new(canonicalize_demand(bound, binding, inner)?),
            *extent,
        ),
        NodeDemand::Below(inner, extent) => DemandSignature::Below(
            Box::new(canonicalize_demand(bound, binding, inner)?),
            *extent,
        ),
        NodeDemand::Above(inner, extent) => DemandSignature::Above(
            Box::new(canonicalize_demand(bound, binding, inner)?),
            *extent,
        ),
        NodeDemand::Union(parts) => DemandSignature::Union(
            parts
                .iter()
                .map(|part| canonicalize_demand(bound, binding, part))
                .collect::<Option<_>>()?,
        ),
    })
}

/// Canonicalizes a [`CrossingBound`] by resolving per-rule step numbers to merged `PlanNodeId`s.
fn canonicalize_bound(
    bound: &BoundPrograms,
    binding: BindingNumber,
    crossing_bound: &CrossingBound,
) -> Option<BoundSignature> {
    Some(match crossing_bound {
        CrossingBound::All => BoundSignature::All,
        CrossingBound::KeyedBy { column, nodes } => BoundSignature::KeyedBy {
            column: *column,
            nodes: canonicalize_demand(bound, binding, nodes)?,
        },
        CrossingBound::Reachable(nodes) => {
            BoundSignature::Reachable(canonicalize_demand(bound, binding, nodes)?)
        }
        CrossingBound::BelowAncestorDomain(step) => {
            let Ok(node) = BoundNodeView::from((bound, binding, *step)).0 else {
                return None;
            };
            BoundSignature::BelowAncestorDomain(node)
        }
    })
}

/// Identifies a crossing by its canonical `(node, retained, bound, keys)` structural signature.
fn identify_crossing(
    registry: &mut CrossingRegistry,
    bound: &BoundPrograms,
    binding: BindingNumber,
    crossing: &Crossing,
) -> Option<CrossingOutput> {
    let Ok(node) = BoundNodeView::from((bound, binding, crossing.step)).0 else {
        return None;
    };
    let key = CrossingKeySignature {
        node,
        retained: crossing.columns.0.clone(),
        bound: canonicalize_bound(bound, binding, &crossing.bound)?,
        keys: canonicalize_keys(&crossing.keys),
    };
    let next_id = registry.outputs.len();
    Some(
        *registry
            .outputs
            .entry(key)
            .or_insert(CrossingOutput(next_id)),
    )
}

/// Registers every eligible crossing of `binding` from `bound`.
fn register_binding(
    registry: &mut CrossingRegistry,
    bound: &BoundPrograms,
    binding: BindingNumber,
) {
    let Ok(RuleCut::Split(cut)) = BoundCutView::from((bound, binding)).0 else {
        return;
    };
    for (idx, crossing) in cut.crossing.iter().enumerate() {
        let Some(output) = identify_crossing(registry, bound, binding, crossing) else {
            continue;
        };
        let slot = CrossingSlot {
            binding,
            index: Count::from(idx),
        };
        let _old = registry.by_crossing.insert(slot, output);
    }
}

/// Column header bytes for a [`NodeColumnRole`].
fn node_column_role_bytes(role: NodeColumnRole) -> TextBytes<'static> {
    match role {
        NodeColumnRole::Id => TextBytes::from(NODE_COL_ID_BYTES),
        NodeColumnRole::Child => TextBytes::from(NODE_COL_CHILD_BYTES),
    }
}

/// Converts a `Count` column index to [`ColumnNumber`], returning `None` on overflow.
fn column_number_from_index(idx: Count) -> Option<ColumnNumber> {
    match u32::try_from(usize::from(idx)) {
        Ok(val) => Some(ColumnNumber::from(val)),
        Err(_) => None,
    }
}

/// Register the shared crossing outputs of a split binding and coordinate carry batching.
#[derive(Debug)]
pub(super) struct CrossingOriginsService<I> {
    /// Measuring adapter supplied at construction.
    instruments: I,
}

impl<I> CrossingOriginsService<I>
where
    I: Instruments,
{
    /// Bind the recorder when the scan service is built.
    pub(super) const fn new(instruments: I) -> Self {
        Self { instruments }
    }
}

/// Borrowed store reader and write buffer writer for one crossing-table session.
pub(super) struct CrossingTablesWriter<'a, Owner, W, S> {
    /// Phantom marker tying this tables writer to its owning policy type.
    _owner: PhantomData<&'a Owner>,
    /// Store reader for materialized crossing tables.
    reader_store: &'a S,
    /// Write buffer for filtered crossing tables and releases.
    buffers: &'a mut W,
}

impl<'a, Owner, W, S> CrossingTablesWriter<'a, Owner, W, S> {
    /// Binds store reader and write buffers for one crossing-table session.
    pub(super) fn with(reader_store: &'a S, buffers: &'a mut W) -> Self {
        Self {
            _owner: PhantomData,
            reader_store,
            buffers,
        }
    }
}

impl<'a, Owner, W, S> From<(&'a Owner, &'a S, &'a mut W)>
    for CrossingTablesWriter<'a, Owner, W, S>
{
    fn from((_owner, reader_store, buffers): (&'a Owner, &'a S, &'a mut W)) -> Self {
        Self::with(reader_store, buffers)
    }
}

impl<I, W, S> CrossingTablesServicePort<S>
    for CrossingTablesWriter<'_, CrossingOriginsService<I>, W, S>
where
    I: Instruments,
    S: Tables,
    W: WorkerWriteServicePort<Store = S>,
{
    fn table_row_count(&self, table: &S::Table) -> RowCount {
        let reader = self.reader_store.read(table);
        reader.rows()
    }

    fn extract_filtered_node_ids(
        &self,
        table: &S::Table,
        rows: RowCount,
        column: ColumnNumber,
        key_words: &[KeyWordTest],
        limit: Position,
    ) -> CrossingNodePositions {
        let limit_raw = u32::from(limit);
        let reader = self.reader_store.read(table);
        let mut out = Vec::new();
        for row_idx in 0_usize..usize::from(rows) {
            let Ok(row_u32) = u32::try_from(row_idx) else {
                break;
            };
            let row = RowNumber::from(row_u32);
            if key_words
                .iter()
                .all(|test| reader.cell(row, test.column) == test.word)
                && let Ok(node_u32) = u32::try_from(u64::from(reader.cell(row, column)))
                && node_u32 < limit_raw
            {
                out.push(Position::from(node_u32));
            }
        }
        CrossingNodePositions(out)
    }

    fn filter_crossing_table(
        &mut self,
        shape: &Shape,
        table: S::Table,
        total_rows: RowCount,
        key_filter: CrossingKeyFilter<'_>,
        bound_keys: &[BoundKey],
    ) -> CrossingFilterOutcome<S::Table> {
        if matches!(key_filter, CrossingKeyFilter::None) && bound_keys.is_empty() {
            return CrossingFilterOutcome::Matched(FilteredCrossing {
                table,
                rows: total_rows,
                ownership: CarryTableOwnership::Borrowed,
            });
        }
        let total = usize::from(total_rows);
        let reader = self.reader_store.read(&table);
        let mut matching = Vec::new();
        for row_idx in 0_usize..total {
            let Ok(row_u32) = u32::try_from(row_idx) else {
                break;
            };
            let row = RowNumber::from(row_u32);
            let node_ok = match key_filter {
                CrossingKeyFilter::Nodes(filter) => {
                    u32::try_from(u64::from(reader.cell(row, filter.column)))
                        .is_ok_and(|id| filter.allowed.binary_search(&Position::from(id)).is_ok())
                }
                CrossingKeyFilter::None => true,
            };
            if !node_ok {
                continue;
            }
            let keys_ok = bound_keys.is_empty()
                || bound_keys.iter().any(|key| {
                    reader.cell(row, key.column) == CellWord::from(u64::from(u32::from(key.word)))
                });
            if keys_ok {
                matching.push(row);
            }
        }
        if matching.is_empty() {
            return CrossingFilterOutcome::Empty;
        }
        if matching.len() == total {
            return CrossingFilterOutcome::Matched(FilteredCrossing {
                table,
                rows: total_rows,
                ownership: CarryTableOwnership::Borrowed,
            });
        }
        let width = Shape::as_ref(shape).len();
        let all_cols: Vec<ColumnNumber> = (0_usize..width)
            .filter_map(|idx| column_number_from_index(Count::from(idx)))
            .collect();
        let prepared = self.buffers.prepare(shape);
        let mut writer = self
            .buffers
            .write(&prepared, RowCount::from(matching.len()));
        writer.gather(
            all_cols
                .iter()
                .map(|&col| matching.iter().map(move |&row| reader.cell(row, col))),
            RowCount::from(matching.len()),
        );
        let filtered_table = writer.finish();
        CrossingFilterOutcome::Matched(FilteredCrossing {
            table: filtered_table,
            rows: RowCount::from(matching.len()),
            ownership: CarryTableOwnership::Owned,
        })
    }

    fn release_owned(&mut self, batch: CarryBatch<S::Table>) {
        for item in batch.staged {
            if item.ownership == CarryTableOwnership::Owned {
                self.buffers.release(item.table);
            }
        }
    }
}

impl<I> CrossingOriginsServicePort for CrossingOriginsService<I>
where
    I: Instruments,
{
    fn register(
        &self,
        registry: &mut CrossingRegistry,
        bound: &BoundPrograms,
        binding: BindingNumber,
    ) {
        self.instruments
            .measure(ScanPoint::ShareCrossings.into(), || {
                register_binding(registry, bound, binding);
            });
    }

    fn output_of(&self, registry: &CrossingRegistry, slot: CrossingSlot) -> CrossingLookup {
        match registry.by_crossing.get(&slot).copied() {
            Some(output) => CrossingLookup::Registered(output),
            None => CrossingLookup::Unregistered,
        }
    }

    fn shared_input<T>(&self, batch: &CarryBatch<T>, output: CrossingOutput) -> SharedCarry {
        match batch.shared.get(&output).copied() {
            Some(input) => SharedCarry::Recorded(input),
            None => SharedCarry::Unrecorded,
        }
    }

    fn record_shared_empty<T>(&self, batch: &mut CarryBatch<T>, output: CrossingOutput) {
        let _old = batch.shared.entry(output).or_insert(CarriedInput::Empty);
    }

    fn stage_entry<T>(
        &self,
        batch: &mut CarryBatch<T>,
        entry: StageCarry<'_, T>,
        next_block: &mut CarriedBlock,
    ) -> CarriedInput {
        if entry.restriction == CarryRestriction::Unrestricted
            && let CrossingLookup::Registered(key) = entry.output
            && let Some(&existing) = batch.shared.get(&key)
        {
            return existing;
        }
        let input = if usize::from(entry.row_count) == 0_usize {
            CarriedInput::Empty
        } else {
            let block = *next_block;
            *next_block = CarriedBlock::from(u32::from(block).saturating_add(1_u32));
            batch.staged.push(StagedCarry {
                block,
                table: entry.table,
                retained: entry.retained.to_vec().into_boxed_slice(),
                ownership: entry.ownership,
            });
            CarriedInput::Block(block)
        };
        if entry.restriction == CarryRestriction::Unrestricted
            && let CrossingLookup::Registered(key) = entry.output
        {
            let _old = batch.shared.insert(key, input);
        }
        input
    }

    fn population<T>(&self, batch: &CarryBatch<T>) -> BatchPopulation {
        if batch.staged.is_empty() {
            BatchPopulation::Empty
        } else {
            BatchPopulation::NonEmpty
        }
    }

    fn find_node_column(&self, shape: &Shape, role: NodeColumnRole) -> NodeColumnLookup {
        let expected: &[u8] = node_column_role_bytes(role).into();
        let found = Shape::as_ref(shape)
            .iter()
            .enumerate()
            .find_map(|(idx, col)| {
                (col.kind == CellKind::Node && col.name.as_ref().as_bytes() == expected)
                    .then(|| column_number_from_index(Count::from(idx)))
                    .flatten()
            });
        match found {
            Some(col) => NodeColumnLookup::Found(col),
            None => NodeColumnLookup::Missing,
        }
    }

    fn extent_limit(&self, tree: &FileColumns, extent: NodeExtent) -> Position {
        match extent {
            NodeExtent::Own => FileSummary::from(tree).own_end,
            NodeExtent::Embedded => Position::from(
                TableOrdinal::from_index(usize::from(FileSummary::from(tree).elements)).0,
            ),
        }
    }

    fn ancestors_of(
        &self,
        tree: &FileColumns,
        seeds: &[Position],
        limit: Position,
    ) -> CrossingNodePositions {
        let limit_raw = u32::from(limit);
        let mut seen: FxHashSet<Position> = FxHashSet::default();
        let mut pending: Vec<Position> = seeds
            .iter()
            .copied()
            .filter(|&pos| u32::from(pos) < limit_raw)
            .collect();
        while let Some(pos) = pending.pop() {
            let parent = Element::from((tree, pos)).parent;
            if parent != pos && u32::from(parent) < limit_raw && seen.insert(parent) {
                pending.push(parent);
            }
        }
        let mut out: Vec<Position> = seen.into_iter().collect();
        out.sort_unstable();
        CrossingNodePositions(out)
    }

    type Tables<'a, W, S>
        = CrossingTablesWriter<'a, Self, W, S>
    where
        Self: 'a,
        W: WorkerWriteServicePort<Store = S> + 'a,
        S: Tables + 'a;
}
