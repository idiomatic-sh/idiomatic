//! Pure overlay merging, deterministic shard weighting and bin packing, and `HostTables` fills.
use super::interface::RouteServicePort;
use super::types::FilePathIndex;
use super::types::HostRelations;
use super::types::PackedShards;
use super::types::{
    BindingCount, ByteLength, FileIndex, MergedOverlay, OverlayEntry, RouteFile, RoutePoint, Shard,
    ShardBudget, ShardWeight,
};
use crate::domain::admit::types::{HostCell, HostRelation};
use core::marker::PhantomData;
use instrumentation::Instruments;
use ryo_engine::host_tables::interface::HostTablesServicePort;
use ryo_engine::host_tables::types::HostValue;
use ryo_engine::project_tables::interface::ProjectTablesServicePort;
use ryo_engine::scan::errors::FileRefusal;
use ryo_engine::scan_family::interface::ScanFamilyServicePort;
use ryo_engine::whole_file_openers::interface::WholeFileOpenersServicePort;
use ryo_language::author::types::{FilePath, ToolMessage};
use ryo_operators::prepare::types::HostedNumber;
use ryo_relations::cells::types::FileId;
use ryo_relations::description::types::HostKind;
use ryo_relations::terms::types::Symbol;
use ryo_symbols::lookup::types::TextBytes;
use ryo_table::table::schema::Shape;
use ryo_table::table::types::{CellKind, CellWord, ColumnName, ShapeColumn};
use ryo_table::tables::interface::TablesServicePort;
use ryo_tree::locate::interface::LocateServicePort;
use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

/// Converts a [`HostKind`] to the corresponding engine [`CellKind`].
#[must_use = "use the mapped CellKind when building hosted table shapes"]
const fn host_kind_to_cell_kind(kind: HostKind) -> CellKind {
    match kind {
        HostKind::File => CellKind::File,
        HostKind::Number => CellKind::Number,
        HostKind::Text => CellKind::Symbol,
    }
}

/// Computes the scheduling weight of one file version:
/// `max(length, 1).saturating_mul(max(distinct_bindings, 1))`.
#[must_use = "use the computed file weight to order and balance worker shards"]
fn compute_file_weight(length: ByteLength, distinct_bindings: BindingCount) -> ShardWeight {
    let clamped_len = length.0.max(1_u64);
    let clamped_bindings = u64::try_from(distinct_bindings.0.max(1_usize)).unwrap_or(u64::MAX);
    ShardWeight::from(clamped_len.saturating_mul(clamped_bindings))
}

/// Pure [`HostTablesServicePort`] provider backing one request's validated host relations.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct RequestHostsReader {
    /// Precomputed table shapes matching `relations` in order.
    shapes: Vec<Shape>,
    /// Validated host relations supplying rows.
    relations: Vec<HostRelation>,
    /// Map from repository-relative path to call-local [`FileId`].
    path_index: BTreeMap<FilePath, FileId>,
}

impl From<(Vec<Shape>, Vec<HostRelation>, BTreeMap<FilePath, FileId>)> for RequestHostsReader {
    fn from(
        (shapes, relations, path_index): (
            Vec<Shape>,
            Vec<HostRelation>,
            BTreeMap<FilePath, FileId>,
        ),
    ) -> Self {
        Self {
            shapes,
            relations,
            path_index,
        }
    }
}

impl HostTablesServicePort for RequestHostsReader {
    fn shapes(&self) -> &[Shape] {
        self.shapes.as_slice()
    }

    fn columns(
        &self,
        relation: HostedNumber,
    ) -> Result<impl Iterator<Item = impl ExactSizeIterator<Item = HostValue<'_>>>, FileRefusal>
    {
        let idx = usize::try_from(u32::from(relation)).unwrap_or(usize::MAX);
        let Some(table) = self.relations.get(idx) else {
            return Err(FileRefusal::Answer(ToolMessage::from(format!(
                "missing hosted relation index {idx}"
            ))));
        };

        Ok(table.columns.iter().enumerate().map(move |(col_idx, col)| {
            table.rows.iter().map(move |row| {
                let word = match (row.cells.get(col_idx), col.kind) {
                    (Some(HostCell::File(path)), HostKind::File) => {
                        let file_id = self
                            .path_index
                            .get(path)
                            .copied()
                            .unwrap_or(FileId::NO_FILE);
                        CellWord::from(u64::from(u32::from(file_id)))
                    }
                    (Some(HostCell::Number(number)), HostKind::Number) => {
                        CellWord::from(number.0.cast_unsigned())
                    }
                    (Some(HostCell::Text(text)), HostKind::Text) => {
                        return HostValue::Text(TextBytes::from(text.as_ref().as_bytes()));
                    }
                    (_, HostKind::File) => CellWord::from(u64::from(u32::from(FileId::NO_FILE))),
                    (_, HostKind::Text) => CellWord::from(u64::from(u32::from(Symbol::NO_SYMBOL))),
                    (_, HostKind::Number) => CellWord::from(0_u64),
                };
                HostValue::Word(word)
            })
        }))
    }
}

/// Whole-file readers with their line and column locator type.
pub(super) struct LocatedOpeners<O, L> {
    /// Reader implementation retained for the session.
    openers: O,
    /// Position resolver used by these readers.
    locate: PhantomData<L>,
}
/// Readers for the project tables exposed to file workers.
pub(super) struct ProjectOpeners<R, P: 'static> {
    /// Readers with language-specific positions.
    readers: R,
    /// Shared-reference project tables require only Sync.
    project: PhantomData<&'static P>,
}
/// Openers selected for one table store implementation.
pub(super) struct StoreOpeners<R, F> {
    /// Reader resources shared across workers.
    project: R,
    /// Table store created for each worker.
    stores: PhantomData<F>,
}
/// Pure file routing and host-table construction service bound to its engine scan family.
pub(super) struct RouteService<R, I> {
    /// All workers share one set of immutable readers.
    readers: Arc<R>,
    /// Recording kit.
    instruments: I,
}
impl<R, I: Clone> Clone for RouteService<R, I> {
    fn clone(&self) -> Self {
        Self {
            readers: Arc::clone(&self.readers),
            instruments: self.instruments.clone(),
        }
    }
}
impl<F, P: 'static, L, O, I: Instruments>
    RouteService<StoreOpeners<ProjectOpeners<LocatedOpeners<O, L>, P>, F>, I>
{
    /// Bind the language readers and measurement kit to this scan family.
    pub(super) fn new(openers: O, instruments: I) -> Self {
        Self {
            readers: Arc::new(StoreOpeners {
                project: ProjectOpeners {
                    readers: LocatedOpeners {
                        openers,
                        locate: PhantomData,
                    },
                    project: PhantomData,
                },
                stores: PhantomData,
            }),
            instruments,
        }
    }
}
impl<F, P, L, O, I> ScanFamilyServicePort
    for RouteService<StoreOpeners<ProjectOpeners<LocatedOpeners<O, L>, P>, F>, I>
where
    F: TablesServicePort + Send + Sync,
    P: ProjectTablesServicePort<I> + 'static,
    L: LocateServicePort + Clone + Send + Sync,
    O: WholeFileOpenersServicePort<Instruments = I> + Send + Sync,
    I: Instruments,
{
    type Host = <Self as RouteServicePort>::Host;
    type Project = P;
    type Stores = F;
    type Locate = L;
    type Openers = O;
    type Instruments = I;

    fn openers(&self) -> &Self::Openers {
        &self.readers.project.readers.openers
    }
}

impl<F, P, L, O, I> RouteServicePort
    for RouteService<StoreOpeners<ProjectOpeners<LocatedOpeners<O, L>, P>, F>, I>
where
    F: TablesServicePort + Send + Sync,
    P: ProjectTablesServicePort<I> + 'static,
    L: LocateServicePort + Clone + Send + Sync,
    O: WholeFileOpenersServicePort<Instruments = I> + Send + Sync,
    I: Instruments,
{
    type Host = RequestHostsReader;
    type ScanFamily = Self;

    fn scan_family(&self) -> Self::ScanFamily {
        self.clone()
    }

    fn file_weight(&self, length: ByteLength, distinct_bindings: BindingCount) -> ShardWeight {
        compute_file_weight(length, distinct_bindings)
    }

    fn merge_overlays(
        &self,
        base_paths: &[FilePath],
        given_sources: &[OverlayEntry],
        beside: &[OverlayEntry],
    ) -> MergedOverlay {
        self.instruments.measure(RoutePoint::Merge.into(), || {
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
        })
    }

    fn pack_shards(&self, files: &[RouteFile], budget: ShardBudget) -> PackedShards {
        if files.is_empty() {
            return PackedShards::default();
        }
        let bucket_count = budget.0.max(1_usize).min(files.len());
        let mut weighted: Vec<(ShardWeight, FileIndex)> = files
            .iter()
            .map(|file| {
                (
                    compute_file_weight(file.length, file.distinct_bindings),
                    file.index,
                )
            })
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
                shard.total_weight =
                    ShardWeight::from(shard.total_weight.0.saturating_add(weight.0));
            }
        }

        shards.retain(|shard| !shard.files.is_empty());
        PackedShards(shards)
    }

    fn build_request_hosts(
        &self,
        relations: HostRelations,
        path_index: FilePathIndex,
    ) -> Self::Host {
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
        Self::Host::from((shapes, relations.0, path_index.0))
    }
}
