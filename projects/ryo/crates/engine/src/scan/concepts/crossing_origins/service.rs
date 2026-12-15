//! Crossing projection deduplication registry and per-file carried block batching.

use super::types::{
    BatchPopulation, BoundSignature, CarriedBlock, CarriedInput, CarryBatch, CarryRestriction,
    CarryTable, CarryTableOwnership, CrossingKeySignature, CrossingOutput, CrossingRegistry,
    CrossingSlot, DemandSignature, KeySignature, KeyWordTest, NodeColumnRole, NodeKeyFilter,
    StageCarry, StagedCarry,
};
use crate::scan::constants::{NODE_COL_CHILD_BYTES, NODE_COL_ID_BYTES};
use rustc_hash::FxHashSet;
use ryo_plan::{
    lower::types::BindingNumber,
    partition::types::{Crossing, CrossingBound, CrossingKey, NodeDemand, RuleCut},
};
use ryo_programs::{BoundKey, BoundPrograms};
use ryo_relations::catalog::types::NodeExtent;
use ryo_table::{table::{types::{CellKind, CellWord, Count, Position, RowCount, RowNumber}, schema::{ColumnNumber, Shape}}, stored_read::interface::StoredReadServicePort as _, table_write::interface::TableWriteServicePort as _, worker_tables::interface::WorkerTablesServicePort as Tables};
use ryo_tree::{tree_read::types::FileColumns, tree_read::interface::TreeReadServicePort as _};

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
) -> DemandSignature {
    match demand {
        NodeDemand::Column { step, column, keys } => DemandSignature::Column {
            node: ryo_programs::node(bound, binding, *step),
            column: *column,
            keys: canonicalize_keys(keys),
        },
        NodeDemand::Children(inner, extent) => DemandSignature::Children(
            Box::new(canonicalize_demand(bound, binding, inner)),
            *extent,
        ),
        NodeDemand::Below(inner, extent) => DemandSignature::Below(
            Box::new(canonicalize_demand(bound, binding, inner)),
            *extent,
        ),
        NodeDemand::Above(inner, extent) => DemandSignature::Above(
            Box::new(canonicalize_demand(bound, binding, inner)),
            *extent,
        ),
        NodeDemand::Union(parts) => DemandSignature::Union(
            parts
                .iter()
                .map(|part| canonicalize_demand(bound, binding, part))
                .collect(),
        ),
    }
}

/// Canonicalizes a [`CrossingBound`] by resolving per-rule step numbers to merged `PlanNodeId`s.
fn canonicalize_bound(
    bound: &BoundPrograms,
    binding: BindingNumber,
    crossing_bound: &CrossingBound,
) -> BoundSignature {
    match crossing_bound {
        CrossingBound::All => BoundSignature::All,
        CrossingBound::KeyedBy { column, nodes } => BoundSignature::KeyedBy {
            column: *column,
            nodes: canonicalize_demand(bound, binding, nodes),
        },
        CrossingBound::Reachable(nodes) => {
            BoundSignature::Reachable(canonicalize_demand(bound, binding, nodes))
        }
        CrossingBound::BelowAncestorDomain(step) => {
            BoundSignature::BelowAncestorDomain(ryo_programs::node(bound, binding, *step))
        }
    }
}

impl CrossingRegistry {
    /// Registers every eligible crossing of `binding` from `bound`.
    pub(crate) fn register_binding(&mut self, bound: &BoundPrograms, binding: BindingNumber) {
        let RuleCut::Split(cut) = ryo_programs::bound_cut(bound, binding) else {
            return;
        };
        for (idx, crossing) in cut.crossing.iter().enumerate() {
            let output = self.identify_crossing(bound, binding, crossing);
            let slot = CrossingSlot {
                binding,
                index: Count::from(idx),
            };
            let _old = self.by_crossing.insert(slot, output);
        }
    }

    /// Identifies a crossing by its canonical `(node, retained, bound, keys)` structural signature.
    fn identify_crossing(
        &mut self,
        bound: &BoundPrograms,
        binding: BindingNumber,
        crossing: &Crossing,
    ) -> CrossingOutput {
        let node = ryo_programs::node(bound, binding, crossing.step);
        let key = CrossingKeySignature {
            node,
            retained: crossing.columns.0.clone(),
            bound: canonicalize_bound(bound, binding, &crossing.bound),
            keys: canonicalize_keys(&crossing.keys),
        };
        let next_id = u32::try_from(self.outputs.len()).unwrap_or(u32::MAX);
        *self.outputs.entry(key).or_insert(CrossingOutput(next_id))
    }

    /// Returns the shared [`CrossingOutput`] for `slot` if registered.
    #[must_use = "Use the registered CrossingOutput to share carried blocks across unrestricted rules."]
    pub(crate) fn output_of(&self, slot: CrossingSlot) -> Option<CrossingOutput> {
        self.by_crossing.get(&slot).copied()
    }
}

impl<S> CarryBatch<S>
where
    S: Tables,
{
    /// Returns the already-staged unrestricted [`CarriedInput`] for `output`, if any.
    #[must_use = "Reuse an already-staged unrestricted carried block without re-evaluating its crossing."]
    pub(crate) fn shared_input(&self, output: CrossingOutput) -> Option<CarriedInput> {
        self.shared.get(&output).copied()
    }

    /// Records an unrestricted registered crossing that evaluated to zero rows so peer rules
    /// sharing `output` skip redundant gathering on this file.
    pub(crate) fn record_shared_empty(&mut self, output: CrossingOutput) {
        let _old = self.shared.entry(output).or_insert(CarriedInput::Empty);
    }

    /// Records one crossing's table with explicit ownership discipline for post-flush release.
    pub(crate) fn stage_entry(
        &mut self,
        entry: StageCarry<'_, S::Table>,
        next_block: &mut CarriedBlock,
    ) -> CarriedInput {
        if entry.restriction == CarryRestriction::Unrestricted
            && let Some(key) = entry.output
            && let Some(&existing) = self.shared.get(&key)
        {
            return existing;
        }
        let input = if usize::from(entry.row_count) == 0_usize {
            CarriedInput::Empty
        } else {
            let block = *next_block;
            *next_block = CarriedBlock::from(u32::from(block).saturating_add(1_u32));
            self.staged.push(StagedCarry {
                block,
                table: entry.table,
                retained: entry.retained.to_vec().into_boxed_slice(),
                ownership: entry.ownership,
            });
            CarriedInput::Block(block)
        };
        if entry.restriction == CarryRestriction::Unrestricted
            && let Some(key) = entry.output
        {
            let _old = self.shared.insert(key, input);
        }
        input
    }

    /// Releases every newly materialized (`Owned`) carried table back to `buffers`.
    pub(crate) fn release_owned(self, buffers: &mut ryo_operators::FileBuffers<S>) {
        for item in self.staged {
            if item.ownership == CarryTableOwnership::Owned {
                ryo_operators::run::service::release(buffers, item.table);
            }
        }
    }

    /// Borrows all staged blocks as [`CarryTable`] descriptors for one `CrossFileSink::carry` call.
    #[must_use = "Pass the CarryTable iterator to CrossFileSink::carry."]
    pub(crate) fn as_carry_tables(
        &self,
    ) -> impl ExactSizeIterator<Item = CarryTable<'_, S::Table>> {
        self.staged.iter().map(|item| CarryTable {
            block: item.block,
            table: &item.table,
            retained: &item.retained,
        })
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

/// Column header bytes for a [`NodeColumnRole`].
fn node_column_role_bytes(role: NodeColumnRole) -> ryo_symbols::lookup::types::TextBytes<'static> {
    match role {
        NodeColumnRole::Id => ryo_symbols::lookup::types::TextBytes::from(NODE_COL_ID_BYTES),
        NodeColumnRole::Child => ryo_symbols::lookup::types::TextBytes::from(NODE_COL_CHILD_BYTES),
    }
}

/// Converts a `Count` column index to [`ColumnNumber`], returning `None` on overflow.
fn column_number_from_index(idx: Count) -> Option<ColumnNumber> {
    match u32::try_from(usize::from(idx)) {
        Ok(val) => Some(ColumnNumber::from(val)),
        Err(_) => None,
    }
}

/// Finds a `CellKind::Node` column matching `role` in `shape`.
#[must_use = "Use the column ordinal to filter bounded crossings."]
pub(crate) fn find_node_column(shape: &Shape, role: NodeColumnRole) -> Option<ColumnNumber> {
    let expected: &[u8] = node_column_role_bytes(role).into();
    ryo_table::table::schema::Shape::as_ref(shape)
        .iter()
        .enumerate()
        .find_map(|(idx, col)| {
            (col.kind == CellKind::Node && col.name.as_ref().as_bytes() == expected)
                .then(|| column_number_from_index(Count::from(idx)))
                .flatten()
        })
}

/// Exclusive upper bound on tree node positions visible under `extent`.
#[must_use = "Use the returned upper bound to filter tree traversal positions."]
pub(crate) fn extent_limit<I>(tree: &FileColumns, extent: NodeExtent) -> Position
where
    I: instrumentation::Instruments,
{
    match extent {
        NodeExtent::Own => ryo_tree::tree_read::types::FileSummary::from(tree).own_end,
        NodeExtent::Embedded => {
            Position::from(u32::try_from(usize::from(ryo_tree::tree_read::types::FileSummary::from(tree).elements)).unwrap_or(u32::MAX))
        }
    }
}

/// Strict descendants of `seeds` strictly below `limit`, returned sorted and distinct.
#[must_use = "Use the sorted descendant positions to restrict bounded crossings."]
pub(crate) fn descendants_of<I>(
    tree: &FileColumns,
    seeds: &[Position],
    limit: Position,
) -> Vec<Position>
where
    I: instrumentation::Instruments,
{
    let limit_raw = u32::from(limit);
    let mut seen: FxHashSet<Position> = FxHashSet::default();
    let mut pending: Vec<Position> = seeds
        .iter()
        .copied()
        .filter(|&pos| u32::from(pos) < limit_raw)
        .collect();
    while let Some(parent) = pending.pop() {
        for child in tree.child_rows(parent) {
            if u32::from(child) < limit_raw && seen.insert(child) {
                pending.push(child);
            }
        }
    }
    let mut out: Vec<Position> = seen.into_iter().collect();
    out.sort_unstable();
    out
}

/// Strict ancestors of `seeds` strictly below `limit`, returned sorted and distinct.
#[must_use = "Use the sorted ancestor positions to restrict bounded crossings."]
pub(crate) fn ancestors_of<I>(
    tree: &FileColumns,
    seeds: &[Position],
    limit: Position,
) -> Vec<Position>
where
    I: instrumentation::Instruments,
{
    let limit_raw = u32::from(limit);
    let mut seen: FxHashSet<Position> = FxHashSet::default();
    let mut pending: Vec<Position> = seeds
        .iter()
        .copied()
        .filter(|&pos| u32::from(pos) < limit_raw)
        .collect();
    while let Some(pos) = pending.pop() {
        let parent = ryo_tree::tree_read::types::Element::from((tree, pos)).parent;
        if parent != pos && u32::from(parent) < limit_raw && seen.insert(parent) {
            pending.push(parent);
        }
    }
    let mut out: Vec<Position> = seen.into_iter().collect();
    out.sort_unstable();
    out
}

/// Extracts node positions `< limit` from `column` of `table` on rows matching all `key_words`.
#[must_use = "Pass the extracted node positions into bounded crossing resolution."]
pub(crate) fn extract_filtered_node_ids<S>(
    reader_store: &S,
    table: &S::Table,
    rows: RowCount,
    column: ColumnNumber,
    key_words: &[KeyWordTest],
    limit: Position,
) -> Vec<Position>
where
    S: Tables,
{
    let limit_raw = u32::from(limit);
    let reader = reader_store.read(table);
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
    out
}

/// Outcome of filtering one materialized crossing table by node-demand and/or literal keys.
pub(crate) struct FilteredCrossing<T> {
    /// Materialized table ready to stage.
    pub table: T,
    /// Surviving row count (always > 0).
    pub rows: RowCount,
    /// Release ownership discipline for `table`.
    pub ownership: CarryTableOwnership,
}

/// Filters `table` to rows satisfying `key_filter` (sorted node positions) and disjunctive `bound_keys`.
///
/// Returns `None` if zero rows match, borrows `table` unchanged if every row matches, or writes
/// a compact `Owned` filtered table using `TableWrite::gather`.
#[must_use = "Stage the returned FilteredCrossing into CarryBatch."]
pub(crate) fn filter_crossing_table<S>(
    reader_store: &S,
    buffers: &mut ryo_operators::FileBuffers<S>,
    shape: &Shape,
    table: S::Table,
    total_rows: RowCount,
    key_filter: Option<NodeKeyFilter<'_>>,
    bound_keys: &[BoundKey],
) -> Option<FilteredCrossing<S::Table>>
where
    S: Tables,
{
    if key_filter.is_none() && bound_keys.is_empty() {
        return Some(FilteredCrossing {
            table,
            rows: total_rows,
            ownership: CarryTableOwnership::Borrowed,
        });
    }
    let total = usize::from(total_rows);
    let reader = reader_store.read(&table);
    let mut matching = Vec::new();
    for row_idx in 0_usize..total {
        let Ok(row_u32) = u32::try_from(row_idx) else {
            break;
        };
        let row = RowNumber::from(row_u32);
        let node_ok = match key_filter {
            Some(filter) => u32::try_from(u64::from(reader.cell(row, filter.column)))
                .is_ok_and(|id| filter.allowed.binary_search(&Position::from(id)).is_ok()),
            None => true,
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
        return None;
    }
    if matching.len() == total {
        return Some(FilteredCrossing {
            table,
            rows: total_rows,
            ownership: CarryTableOwnership::Borrowed,
        });
    }
    let width = ryo_table::table::schema::Shape::as_ref(shape).len();
    let all_cols: Vec<ColumnNumber> = (0_usize..width)
        .filter_map(|idx| column_number_from_index(Count::from(idx)))
        .collect();
    let prepared = ryo_operators::run::service::prepare(buffers, shape);
    let mut writer =
        ryo_operators::run::service::write(buffers, &prepared, RowCount::from(matching.len()));
    writer.gather(&reader, &matching, &all_cols);
    let filtered_table = writer.finish();
    Some(FilteredCrossing {
        table: filtered_table,
        rows: RowCount::from(matching.len()),
        ownership: CarryTableOwnership::Owned,
    })
}

/// Register the shared crossing outputs of a split binding.
#[derive(Debug)]
pub(crate) struct CrossingRegistrar<I> {
    /// Measuring adapter supplied at construction.
    instruments: I,
}

impl<I> CrossingRegistrar<I>
where
    I: instrumentation::Instruments,
{
    /// Bind the recorder when the scan service is built.
    pub(crate) const fn new(instruments: I) -> Self {
        Self { instruments }
    }

    /// Register the shared crossing outputs of a split binding.
    pub(crate) fn register(
        &self,
        registry: &mut CrossingRegistry,
        bound: &BoundPrograms,
        binding: BindingNumber,
    ) {
        self.instruments
            .measure(crate::scan::types::ScanPoint::ShareCrossings.into(), || {
                registry.register_binding(bound, binding);
            });
    }
}
