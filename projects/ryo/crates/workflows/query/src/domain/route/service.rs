//! Pure overlay merging, deterministic shard weighting and bin packing, and `HostTables` fills.

use super::types::{
    BindingCount, ByteLength, FileIndex, MergedOverlay, OverlayEntry, RequestHosts, RouteFile,
    Shard, ShardBudget, ShardWeight,
};
use crate::domain::admit::types::{HostCell, HostRelation};
use ryo_engine::{FileRefusal, HostTables};
use ryo_language::{FilePath, ToolMessage};
use ryo_operators::HostedNumber;
use ryo_relations::{NO_FILE, NO_SYMBOL, cells::types::FileId, description::types::HostKind};
use ryo_symbols::{Dictionary, Intern as _, TextBytes};
use ryo_table::{CellKind, CellWord, ColumnName, Shape, ShapeColumn, TableFill};
use std::collections::{BTreeMap, BTreeSet};

/// Computes the scheduling weight of one file version:
/// `max(length, 1).saturating_mul(max(distinct_bindings, 1))`.
#[must_use = "use the computed file weight to order and balance worker shards"]
pub fn file_weight(length: ByteLength, distinct_bindings: BindingCount) -> ShardWeight {
    let clamped_len = length.0.max(1_u64);
    let clamped_bindings = u64::try_from(distinct_bindings.0.max(1_usize)).unwrap_or(u64::MAX);
    ShardWeight::from(clamped_len.saturating_mul(clamped_bindings))
}

/// Merges base inventory paths with `given_sources` followed by `beside` overlays.
///
/// Existing paths stay in place; overlay-only paths are appended in first-seen order; when
/// multiple overlays target the same path, the last entry wins.
#[must_use = "use the merged overlay paths and effective entries for file routing"]
pub fn merge_overlays(
    base_paths: &[FilePath],
    given_sources: &[OverlayEntry],
    beside: &[OverlayEntry],
) -> MergedOverlay {
    let mut paths: Vec<FilePath> = base_paths.to_vec();
    let mut seen: BTreeSet<FilePath> = base_paths.iter().cloned().collect();
    let mut effective: BTreeMap<FilePath, OverlayEntry> = BTreeMap::new();

    for entry in given_sources.iter().chain(beside.iter()) {
        if seen.insert(entry.overlay_path.clone()) {
            paths.push(entry.overlay_path.clone());
        }
        let _prev = effective.insert(entry.overlay_path.clone(), entry.clone());
    }

    MergedOverlay { paths, effective }
}

/// Packs `files` into at most `budget.max(1)` non-empty shards using descending weight order
/// (with original `index` as tie-breaker) and least-loaded bin assignment.
#[must_use = "dispatch the packed shards across the scheduler"]
pub fn pack_shards(files: &[RouteFile], budget: ShardBudget) -> Vec<Shard> {
    if files.is_empty() {
        return Vec::new();
    }
    let bucket_count = budget.0.max(1_usize).min(files.len());
    let mut weighted: Vec<(ShardWeight, FileIndex)> = files
        .iter()
        .map(|file| (file_weight(file.length, file.distinct_bindings), file.index))
        .collect();
    weighted.sort_by(|left, right| right.0.cmp(&left.0).then_with(|| left.1.cmp(&right.1)));

    let mut shards: Vec<Shard> = vec![Shard::default(); bucket_count];
    for (weight, file_index) in weighted {
        let mut target_idx = 0_usize;
        let mut min_weight = ShardWeight::from(u64::MAX);
        for (idx, shard) in shards.iter().enumerate() {
            if shard.total_weight < min_weight {
                min_weight = shard.total_weight;
                target_idx = idx;
            }
        }
        if let Some(shard) = shards.get_mut(target_idx) {
            shard.files.push(file_index);
            shard.total_weight = ShardWeight::from(shard.total_weight.0.saturating_add(weight.0));
        }
    }

    shards.retain(|shard| !shard.files.is_empty());
    shards
}

/// Converts a [`HostKind`] to the corresponding engine [`CellKind`].
#[must_use = "use the mapped CellKind when building hosted table shapes"]
const fn host_kind_to_cell_kind(kind: HostKind) -> CellKind {
    match kind {
        HostKind::File => CellKind::File,
        HostKind::Number => CellKind::Number,
        HostKind::Text => CellKind::Symbol,
    }
}

/// Builds a [`RequestHosts`] value with precomputed shapes from validated relations and file IDs.
#[must_use = "pass the constructed RequestHosts into ScanInputs"]
pub fn build_request_hosts(
    relations: Vec<HostRelation>,
    path_index: BTreeMap<FilePath, FileId>,
) -> RequestHosts {
    let shapes = relations
        .iter()
        .map(|relation| {
            let cols: Vec<ShapeColumn> = relation
                .columns
                .iter()
                .map(|col| ShapeColumn {
                    name: ColumnName::from(col.name.as_ref().to_owned()),
                    kind: host_kind_to_cell_kind(col.kind),
                })
                .collect();
            Shape::from(cols)
        })
        .collect();
    RequestHosts {
        shapes,
        relations,
        path_index,
    }
}

impl HostTables for RequestHosts {
    fn shapes(&self) -> &[Shape] {
        self.shapes.as_slice()
    }

    fn fill<W, K>(
        &self,
        relation: HostedNumber,
        words: &mut Dictionary<K>,
        fill: &mut W,
    ) -> Result<(), FileRefusal>
    where
        W: TableFill,
        K: instrumentation::Instruments,
    {
        let idx = usize::try_from(u32::from(relation)).unwrap_or(usize::MAX);
        let Some(table) = self.relations.get(idx) else {
            return Err(FileRefusal::Answer(ToolMessage::from(format!(
                "missing hosted relation index {idx}"
            ))));
        };

        for (col_idx, col) in table.columns.iter().enumerate() {
            let mut column_cells = fill.take();
            column_cells.clear();
            column_cells.reserve(table.rows.len());

            for row in &table.rows {
                let word = match (row.cells.get(col_idx), col.kind) {
                    (Some(HostCell::File(path)), HostKind::File) => {
                        let file_id = self.path_index.get(path).copied().unwrap_or(NO_FILE);
                        CellWord::from(u64::from(u32::from(file_id)))
                    }
                    (Some(HostCell::Number(number)), HostKind::Number) => {
                        CellWord::from(number.0.cast_unsigned())
                    }
                    (Some(HostCell::Text(text)), HostKind::Text) => {
                        let text_id = words.intern(TextBytes::from(text.as_ref().as_bytes()));
                        CellWord::from(u64::from(u32::from(text_id)))
                    }
                    (_, HostKind::File) => CellWord::from(u64::from(u32::from(NO_FILE))),
                    (_, HostKind::Text) => CellWord::from(u64::from(u32::from(NO_SYMBOL))),
                    (_, HostKind::Number) => CellWord::from(0_u64),
                };
                column_cells.push(word);
            }
            fill.column(column_cells);
        }

        Ok(())
    }
}

/// Merge disk and supplied sources before assigning file identifiers.
pub(crate) struct OverlayMerger<I> {
    /// Measurement adapter bound by the use case.
    instruments: I,
}

impl<I> OverlayMerger<I>
where
    I: instrumentation::Instruments,
{
    /// Bind this owner to the caller's measurement adapter.
    pub(crate) const fn new(instruments: I) -> Self {
        Self { instruments }
    }

    /// Merge disk and supplied sources before assigning file identifiers.
    pub(crate) fn merge_overlays(
        &self,
        base_paths: &[FilePath],
        given_sources: &[OverlayEntry],
        beside: &[OverlayEntry],
    ) -> MergedOverlay {
        self.instruments.measure(
            crate::domain::route::types::RoutePoint::Merge.into(),
            || merge_overlays(base_paths, given_sources, beside),
        )
    }
}
