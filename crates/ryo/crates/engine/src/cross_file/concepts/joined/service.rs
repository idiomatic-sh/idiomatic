//! `PlanInputs`, `Resources`, `RenderRows` implementations and joined population construction.

use super::types::{
    BlockKey, FrontierSlotKey, JoinedHandovers, OwnedCutFrontier, PhaseInputs, PhaseRender,
    PhaseResources,
};
use crate::cross_file::concepts::population::types::CollectedPopulation;
use crate::cross_file::constants::{
    MSG_ALL_EXCLUDED_INVENTORY, MSG_INCOMPLETE_FRONTIER, MSG_MISSING_FRONTIER,
    MSG_SOURCE_FRONTIER_OPEN, NULL_WORD,
};
use crate::scan::concepts::crossing_origins::types::CarriedInput;
use crate::scan::concepts::outcomes::types::BindingPlace;
use crate::scan::constants::FILE_COLUMN_NAME;
use crate::scan::errors::{FileRefusal, ProjectRefusal};
use crate::scan::types::RequestPlace;
use rustc_hash::FxHashMap;
use ryo_language::FilePath;
use ryo_operators::{
    BoundObservationPlace, CapturePath, Demand, FactRows, FieldWords, FileBuffers, FrontierPlace,
    HeldRows, HostedNumber, InputNumber, NativeExtent, OpenFileBytes, OperatorFault, PlanInputs,
    RelationInput, RenderOutcome, RenderReason, RenderRequest, RenderRows, Resources, RunPhase,
    TextCarriage,
};
use ryo_plan::Cut;
use ryo_relations::{Catalog, FileId, Relation};
use ryo_symbols::{Dictionary, Intern as _, Lookup as _, TextBytes, TextId};
use ryo_table::{
    CellKind, CellWord, ColumnName, Half, RowCount, Shape, ShapeColumn, StoredRead as _,
    TableWrite as _, Tables,
};
use ryo_tree::FileTree;
use std::collections::BTreeSet;
use std::path::Path;
use std::sync::Arc;

/// Empty byte slice returned for out-of-range file ordinals in `Resources::path`.
const EMPTY_BYTES: &[u8] = &[];

impl<S> PlanInputs<S> for PhaseInputs<'_, S>
where
    S: Tables,
{
    type Tree = FileTree;

    fn facts(&self, relation: RelationInput) -> FactRows<S::Table> {
        match self.facts.get(&relation) {
            Some(table) => FactRows::Lent(table.clone()),
            None => FactRows::Refused(OperatorFault::MissingInput),
        }
    }

    fn fill(
        &mut self,
        _relation: RelationInput,
        _demand: &Demand,
        _buffers: &mut FileBuffers<S>,
        _symbols: &mut Dictionary,
    ) -> Result<(), OperatorFault> {
        Ok(())
    }

    fn frontier(&self, place: FrontierPlace) -> HeldRows<S::Table> {
        match self.frontier_table(place) {
            Some(table) => HeldRows::Held(table.clone()),
            None => HeldRows::Withheld(
                u32::try_from(usize::from(place.input))
                    .unwrap_or(u32::MAX)
                    .into(),
            ),
        }
    }

    fn hosted(&self, number: HostedNumber) -> HeldRows<S::Table> {
        match self.hosted.get(&number) {
            Some(table) => HeldRows::Held(table.clone()),
            None => HeldRows::Withheld(u32::from(number).into()),
        }
    }

    fn supplied(&self, number: InputNumber) -> HeldRows<S::Table> {
        HeldRows::Withheld(
            u32::try_from(usize::from(number))
                .unwrap_or(u32::MAX)
                .into(),
        )
    }

    fn observation(&self, _place: BoundObservationPlace) -> HeldRows<S::Table> {
        HeldRows::Withheld(0_u32.into())
    }

    fn tree(&self) -> &Self::Tree {
        self.empty_tree
    }

    fn phase(&self) -> RunPhase<'_> {
        RunPhase::AfterLastFile(self.admitted_subjects())
    }

    fn kind_words(&self) -> &[CellWord] {
        &[]
    }

    fn field_words(&self) -> FieldWords<'_> {
        FieldWords::Fixed(&[])
    }

    fn native_extent(&self, _relation: RelationInput) -> NativeExtent {
        NativeExtent::Filled
    }

    fn text_kinds(&self) -> &[TextCarriage] {
        &[]
    }
}

impl RenderRows for PhaseRender {
    fn render<'a>(
        &mut self,
        requests: impl Iterator<Item = RenderRequest<'a>>,
        mut each: impl FnMut(RenderOutcome) -> Result<(), OperatorFault>,
    ) -> Result<(), OperatorFault> {
        for _request in requests {
            each(RenderOutcome::Unsupported(RenderReason::from(0_u8)))?;
        }
        Ok(())
    }
}

impl Resources for PhaseResources<'_> {
    type Render<'a>
        = PhaseRender
    where
        Self: 'a;

    fn path(&self, file: CellWord) -> TextBytes<'_> {
        let idx = usize::try_from(u64::from(file)).unwrap_or(usize::MAX);
        match self.paths.get(idx) {
            Some(path) => TextBytes::from(path.as_ref().as_bytes()),
            None => TextBytes::from(EMPTY_BYTES),
        }
    }

    fn capture_path(&self, file: CellWord) -> Result<CapturePath, OperatorFault> {
        let idx = usize::try_from(u64::from(file)).unwrap_or(usize::MAX);
        let Some(path) = self.paths.get(idx) else {
            return Err(OperatorFault::UnboundCaptureFile);
        };
        let owned: Arc<Path> = Arc::from(Path::new(path.as_ref()));
        Ok(ryo_operators::run::service::capture_path(owned))
    }

    fn absent_word(&self) -> TextId {
        self.absent
    }

    fn renderer(&mut self) -> Self::Render<'_> {
        PhaseRender
    }

    fn source(&self) -> OpenFileBytes<'_> {
        OpenFileBytes::from(EMPTY_BYTES)
    }

    fn symbols(&mut self) -> &mut Dictionary {
        self.symbols
    }
}

/// Joins each crossing's packed pieces in `files` order into store-backed populations using
/// `FileBuffers::population` without copying carried cells.
///
/// # Errors
///
/// Returns [`FileRefusal::Project`] when a frontier is missing/incomplete or [`FileRefusal::Table`]
/// on provider/step shape mismatch or row-count overflow.
pub(crate) fn build_joined_frontiers<S>(
    cut: &Cut,
    files: &[FileId],
    binding: BindingPlace,
    request: RequestPlace,
    joined: &JoinedHandovers<S>,
    buffers: &mut FileBuffers<S>,
) -> Result<FxHashMap<InputNumber, S::Table>, FileRefusal>
where
    S: Tables,
{
    let crossing_count = cut.crossing.len();
    let mut per_crossing: Vec<Vec<Arc<S::Packed>>> = vec![Vec::new(); crossing_count];

    for &file in files {
        let key = FrontierSlotKey {
            file,
            binding,
            request,
        };
        let Some(frontier) = joined.get_frontier(&key) else {
            return Err(FileRefusal::Project(ProjectRefusal::from(
                MSG_MISSING_FRONTIER.to_owned(),
            )));
        };
        match frontier.as_ref() {
            OwnedCutFrontier::Rows { inputs, .. } => {
                if inputs.len() != crossing_count {
                    return Err(FileRefusal::Project(ProjectRefusal::from(
                        MSG_INCOMPLETE_FRONTIER.to_owned(),
                    )));
                }
                for (cross_idx, &carried) in inputs.iter().enumerate() {
                    match carried {
                        CarriedInput::Block(block_id) => {
                            let block_key = BlockKey {
                                file,
                                block: block_id,
                            };
                            let Some(packed) = joined.get_block(block_key) else {
                                return Err(FileRefusal::Project(ProjectRefusal::from(
                                    MSG_SOURCE_FRONTIER_OPEN.to_owned(),
                                )));
                            };
                            if let Some(bucket) = per_crossing.get_mut(cross_idx) {
                                bucket.push(packed);
                            }
                        }
                        CarriedInput::Empty => {}
                    }
                }
            }
            OwnedCutFrontier::Empty { .. } | OwnedCutFrontier::SyntaxRejected => {}
            OwnedCutFrontier::Refused(refusal) => return Err(refusal.clone()),
        }
    }

    let mut out = FxHashMap::default();
    for (cross_idx, (crossing, pieces)) in cut.crossing.iter().zip(per_crossing.iter()).enumerate()
    {
        let prepared = ryo_operators::run::service::prepare(buffers, &crossing.shape);
        let piece_refs: Vec<&S::Packed> = pieces.iter().map(Arc::as_ref).collect();
        let table = ryo_operators::run::service::population(buffers, &prepared, &piece_refs)
            .map_err(FileRefusal::Table)?;
        let _prev = out.insert(InputNumber::from(cross_idx), table);
    }
    Ok(out)
}

/// Whether the request declared a non-empty project inventory.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum InventoryPresence {
    /// Request inventory is empty.
    Empty,
    /// Request inventory lists at least one file.
    NonEmpty,
}

/// Synthesizes the `filesystem.file` inventory table for a cross-file request, excluding absent
/// files and refusing when all partitions were excluded over a nonempty inventory.
///
/// # Errors
///
/// Returns [`FileRefusal::Project`] when `admitted` is empty while `inventory_state` is `NonEmpty`.
pub(crate) fn build_inventory_table<S>(
    admitted: &[FileId],
    missing: &BTreeSet<FileId>,
    inventory_state: InventoryPresence,
    buffers: &mut FileBuffers<S>,
) -> Result<S::Table, FileRefusal>
where
    S: Tables,
{
    if admitted.is_empty() && inventory_state == InventoryPresence::NonEmpty {
        return Err(FileRefusal::Project(ProjectRefusal::from(
            MSG_ALL_EXCLUDED_INVENTORY.to_owned(),
        )));
    }
    let shape = Shape::from(vec![ShapeColumn {
        name: ColumnName::from(FILE_COLUMN_NAME.to_owned()),
        kind: CellKind::File,
    }]);
    let prepared = ryo_operators::run::service::prepare(buffers, &shape);
    let present: Vec<FileId> = admitted
        .iter()
        .copied()
        .filter(|id| !missing.contains(id))
        .collect();
    let mut writer =
        ryo_operators::run::service::write(buffers, &prepared, RowCount::from(present.len()));
    for file_id in present {
        writer.row(&[CellWord::from(u64::from(u32::from(file_id)))]);
    }
    Ok(writer.finish())
}

/// Re-numbers a packed closed project relation into the active worker's file and word numbering
/// and wraps it as a store-backed `S::Table`.
///
/// # Errors
///
/// Returns [`FileRefusal`] if interning a project path exceeds `u32::MAX`.
pub(crate) fn materialize_project_table<S, Cat>(
    catalog: &Cat,
    relation: Relation,
    collected: &CollectedPopulation<S::Packed>,
    packed: &S::Packed,
    path_lookup: &mut impl FnMut(&FilePath) -> Result<FileId, FileRefusal>,
    words: &mut Dictionary,
    buffers: &mut FileBuffers<S>,
) -> Result<S::Table, FileRefusal>
where
    S: Tables,
    Cat: Catalog,
{
    let shape = crate::scan::concepts::file_relations::schema::catalog_shape(catalog, relation);
    let prepared = ryo_operators::run::service::prepare(buffers, &shape);
    let row_count = usize::from(packed.rows());
    let width = usize::from(packed.width());
    if row_count == 0_usize {
        let writer =
            ryo_operators::run::service::write(buffers, &prepared, RowCount::from(0_usize));
        return Ok(writer.finish());
    }

    let mut file_map = Vec::with_capacity(collected.paths.len());
    for path in &collected.paths {
        file_map.push(Half::from(u32::from(path_lookup(path)?)));
    }
    let word_count = usize::try_from(u64::from(collected.words.count())).unwrap_or(0_usize);
    let mut word_map = Vec::with_capacity(word_count);
    for slot in 0_usize..word_count {
        if let Ok(raw) = u32::try_from(slot) {
            let bytes = collected.words.text(TextId::from(raw));
            let dst = words.intern(bytes);
            word_map.push(Half::from(u32::from(dst)));
        }
    }

    let mut tmp_writer =
        ryo_operators::run::service::write(buffers, &prepared, RowCount::from(row_count));
    let kinds = catalog.kinds(relation);
    for row_idx in 0_usize..row_count {
        let rn = ryo_table::RowNumber::from(u32::try_from(row_idx).unwrap_or(u32::MAX));
        let mut row_cells = Vec::with_capacity(width);
        for (col_idx, &kind) in kinds.iter().enumerate() {
            let cn = ryo_table::ColumnNumber::from(u32::try_from(col_idx).unwrap_or(u32::MAX));
            let raw = packed.cell(rn, cn);
            let mapped = map_collected_cell(kind, raw, &file_map, &word_map);
            row_cells.push(mapped);
        }
        tmp_writer.row(&row_cells);
    }
    Ok(tmp_writer.finish())
}

/// Maps one cell from a `CollectedPopulation` packed block into the worker's file/word numbering.
/// Out-of-range file, symbol, or node-file identifiers map to [`NULL_WORD`].
pub(crate) fn map_collected_cell(
    kind: CellKind,
    raw: CellWord,
    file_map: &[Half],
    word_map: &[Half],
) -> CellWord {
    let val = u64::from(raw);
    if val == NULL_WORD {
        return raw;
    }
    let null_cell = CellWord::from(NULL_WORD);
    match kind {
        CellKind::File => match usize::try_from(val) {
            Ok(idx) => file_map.get(idx).map_or(null_cell, |&half| {
                CellWord::from(u64::from(u32::from(half)))
            }),
            Err(_) => null_cell,
        },
        CellKind::Symbol => match usize::try_from(val) {
            Ok(idx) => word_map.get(idx).map_or(null_cell, |&half| {
                CellWord::from(u64::from(u32::from(half)))
            }),
            Err(_) => null_cell,
        },
        CellKind::Node => {
            let hi = usize::try_from(val >> 32_u32).unwrap_or(usize::MAX);
            let lo = val & u64::from(u32::MAX);
            file_map.get(hi).map_or(null_cell, |&half| {
                CellWord::from((u64::from(u32::from(half)) << 32_u32) | lo)
            })
        }
        CellKind::Span | CellKind::Number | CellKind::Flag => raw,
    }
}
