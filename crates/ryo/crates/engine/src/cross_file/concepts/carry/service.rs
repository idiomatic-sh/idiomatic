//! `CrossFileSink` implementation on `FileHandover`, shard `receive` finalization, and
//! deterministic file-order handover joining with `Tables::renumber`.

use super::schema::{
    BoundarySlice, CarryBlock, MapMark, SourceNumbers, WorkerTransfer, map_ordered_slices,
    map_remaining_entries, seed_joined_words,
};
use super::types::{
    CarriedEntry, FileHandover, FinalizeState, FrontierRecord, Handover, HandoverState,
};
use crate::cross_file::concepts::joined::types::{
    BlockCount, BlockKey, FrontierSlotKey, JoinedHandovers, LanguageNotes, OwnedCutFrontier,
    WorkerOrdinal,
};
use crate::cross_file::constants::{CROSS_FILE_CARRY_JOIN, CROSS_FILE_RECEIVE, ROWS_IN};
use crate::cross_file::types::Handovers;
use crate::scan::concepts::crossing_origins::types::{CarrySource, CarryTable, CutFrontier};
use crate::scan::concepts::outcomes::types::BindingPlace;
use crate::scan::interface::CrossFileSink;
use crate::scan::types::RequestPlace;
use instrumentation::{CountAmount, Instruments, MeasurementCount};
use rustc_hash::FxHashMap;
use ryo_language::{Bytes, FilePath, LanguageNumber, ManifestText};
use ryo_operators::FileBuffers;
use ryo_relations::FileId;
use ryo_symbols::{Lookup as _, TextId};
use ryo_table::{CellWord, Count, FileRenumbering, Half, TableError, Tables, WordRenumbering};

impl<S> CrossFileSink<S> for FileHandover<'_, S>
where
    S: Tables,
{
    fn carry<'t>(
        &mut self,
        source: CarrySource<'_>,
        buffers: &mut FileBuffers<S>,
        file: FileId,
        tables: impl IntoIterator<Item = CarryTable<'t, S::Table>>,
    ) -> Result<(), TableError>
    where
        S::Table: 't,
    {
        let state = self.state_mut();
        state.file = Some(file);
        let idx = usize::try_from(u32::from(file)).unwrap_or(usize::MAX);
        if state.home_path.is_none()
            && let Some(&path) = source.paths.get(idx)
        {
            state.home_path = Some(FilePath::from(path.as_ref().to_owned()));
        }
        let home = CellWord::from(u64::from(u32::from(file)));
        let mut mapper = SourceNumbers::new(source, state.handover);
        let mut transfer = WorkerTransfer::new(buffers, &mut mapper);
        let iter = tables.into_iter().map(|entry| CarryBlock {
            block: entry.block,
            table: entry.table,
            retained: entry.retained,
        });
        let blocks = &mut state.blocks;
        let positions = &mut state.block_positions;
        transfer.carry(home, iter, |block, packed| {
            if let Some(&pos) = positions.get(&block) {
                if let Some(slot) = blocks.get_mut(usize::from(pos)) {
                    *slot = CarriedEntry { block, packed };
                }
            } else {
                let pos = Count::from(blocks.len());
                blocks.push(CarriedEntry { block, packed });
                let _prev = positions.insert(block, pos);
            }
        })
    }

    fn frontier(
        &mut self,
        file: FileId,
        binding: BindingPlace,
        request: RequestPlace,
        part: CutFrontier<'_>,
    ) {
        let state = self.state_mut();
        state.file = Some(file);
        let owned = match part {
            CutFrontier::Rows { inputs, partial } => OwnedCutFrontier::Rows {
                inputs: Box::from(inputs),
                partial: Box::from(partial),
            },
            CutFrontier::Empty { partial } => OwnedCutFrontier::Empty {
                partial: Box::from(partial),
            },
            CutFrontier::SyntaxRejected => OwnedCutFrontier::SyntaxRejected,
            CutFrontier::Refused(refusal) => OwnedCutFrontier::Refused(refusal.clone()),
        };
        state.frontiers.push(FrontierRecord {
            file,
            binding,
            request,
            part: owned,
        });
    }

    fn notes(&mut self, file: FileId, language: LanguageNumber, notes: Bytes) {
        let state = self.state_mut();
        state.file = Some(file);
        state.notes = Some(LanguageNotes {
            language,
            bytes: notes,
        });
    }

    fn manifest(&mut self, file: FileId, text: ManifestText) {
        let state = self.state_mut();
        state.file = Some(file);
        state.manifest = Some(text);
    }
}

/// Extracts suffix word spellings past `state.prefix_count` and marks the handover finalized.
fn freeze_suffix<S>(state: &mut HandoverState<S>)
where
    S: Tables,
{
    let total_words = u64::from(state.words.count());
    let mut suffix = Vec::new();
    if total_words > state.prefix_count.0 {
        let count = usize::try_from(total_words - state.prefix_count.0).unwrap_or(0_usize);
        suffix.reserve(count);
        for slot in state.prefix_count.0..total_words {
            if let Ok(raw) = u32::try_from(slot) {
                let bytes: &[u8] = state.words.text(TextId::from(raw)).into();
                suffix.push(Bytes::from(bytes.to_vec()));
            }
        }
    }
    state.finalized_suffix = suffix;
    state.finalized = FinalizeState::Finalized;
}

/// Finalizes one shard's transfer-world suffix once after all file sinks have dropped.
pub(crate) fn finalize_handover<S, I>(handover: &mut Handover<S>, instruments: &I)
where
    S: Tables,
    I: Instruments,
{
    let start = instruments.enter(CROSS_FILE_RECEIVE);
    let state = handover.state_mut();
    freeze_suffix(state);
    let blocks_in: u64 = state
        .records
        .iter()
        .map(|rec| u64::try_from(rec.blocks.len()).unwrap_or(u64::MAX))
        .sum();
    instruments.leave(
        start,
        &[MeasurementCount {
            name: ROWS_IN,
            value: CountAmount::from(blocks_in),
        }],
    );
}

/// Ensures `handover` has a finalized suffix even if a caller omitted an explicit `receive` call.
fn ensure_suffix<S>(handover: &mut Handover<S>)
where
    S: Tables,
{
    let state = handover.state_mut();
    if state.finalized == FinalizeState::Open {
        freeze_suffix(state);
    }
}

/// Renumbers packed blocks and merges frontiers, notes, and manifests from all worker handovers.
fn merge_renumbered_records<S>(
    handed: Handovers<S>,
    store: &mut S,
    file_maps: &[Vec<Half>],
    word_maps: &[Vec<Half>],
    joined: &mut JoinedHandovers<S>,
) -> BlockCount
where
    S: Tables,
{
    let mut joined_blocks = 0_u64;
    for (worker_idx, handover) in handed.0.into_iter().enumerate() {
        let f_slice = file_maps.get(worker_idx).map_or(&[][..], Vec::as_slice);
        let w_slice = word_maps.get(worker_idx).map_or(&[][..], Vec::as_slice);
        let f_renum = FileRenumbering(f_slice);
        let w_renum = WordRenumbering(w_slice);
        for rec in handover.into_state().records {
            for entry in rec.blocks {
                let renumbered = store.renumber(entry.packed, f_renum, w_renum);
                let key = BlockKey {
                    file: rec.file,
                    block: entry.block,
                };
                let _prev = joined.blocks.insert(key, renumbered);
                joined_blocks = joined_blocks.saturating_add(1_u64);
            }
            for frontier in rec.frontiers {
                let key = FrontierSlotKey {
                    file: frontier.file,
                    binding: frontier.binding,
                    request: frontier.request,
                };
                let _prev = joined.frontiers.insert(key, frontier.part);
            }
            if let Some(notes) = rec.notes {
                let _prev = joined.notes.insert(rec.file, notes);
            }
            if let Some(manifest) = rec.manifest {
                let _prev = joined.manifests.insert(rec.file, manifest);
            }
        }
    }
    BlockCount(joined_blocks)
}

/// Joins every worker's handover in deterministic file order and renumbers each packed block once.
pub(crate) fn join_handovers<S, I>(
    mut handed: Handovers<S>,
    store: &mut S,
    instruments: &I,
) -> JoinedHandovers<S>
where
    S: Tables,
    I: Instruments,
{
    let start = instruments.enter(CROSS_FILE_CARRY_JOIN);
    for handover in &mut handed.0 {
        ensure_suffix(handover);
    }

    let mut joined = JoinedHandovers {
        words: seed_joined_words(&handed.0),
        paths: Vec::new(),
        path_ids: FxHashMap::default(),
        blocks: FxHashMap::default(),
        frontiers: FxHashMap::default(),
        notes: FxHashMap::default(),
        manifests: FxHashMap::default(),
    };

    let mut slices = Vec::new();
    let mut file_maps: Vec<Vec<Half>> = Vec::with_capacity(handed.0.len());
    let mut word_maps: Vec<Vec<Half>> = Vec::with_capacity(handed.0.len());

    for (worker_idx, handover) in handed.0.iter().enumerate() {
        let state = handover.state();
        let prefix = state.prefix_count.0;
        let prefix_usize = usize::try_from(prefix).unwrap_or(0_usize);
        let mut wmap = Vec::with_capacity(prefix_usize + state.finalized_suffix.len());
        for slot in 0_u64..prefix {
            wmap.push(Half::from(u32::try_from(slot).unwrap_or(u32::MAX)));
        }
        wmap.resize(
            prefix_usize + state.finalized_suffix.len(),
            Half::from(0_u32),
        );
        file_maps.push(vec![Half::from(0_u32); state.paths.len()]);
        word_maps.push(wmap);

        for rec in &state.records {
            let word_start = Count::from(
                usize::try_from(rec.words_start.0.saturating_sub(prefix)).unwrap_or(0_usize),
            );
            let word_end = Count::from(
                usize::try_from(rec.words_end.0.saturating_sub(prefix)).unwrap_or(0_usize),
            );
            let sort_path = rec
                .home_path
                .clone()
                .unwrap_or_else(|| FilePath::from(String::new()));
            slices.push(BoundarySlice {
                path: sort_path,
                file: rec.file,
                worker: WorkerOrdinal(worker_idx),
                path_start: rec.paths_start,
                path_end: rec.paths_end,
                word_start,
                word_end,
            });
        }
    }

    slices.sort_by(|left, right| left.path.cmp(&right.path).then(left.file.cmp(&right.file)));

    let mut mapped_paths: Vec<Vec<MapMark>> = handed
        .0
        .iter()
        .map(|handover| vec![MapMark::Pending; handover.state().paths.len()])
        .collect();
    let mut mapped_words: Vec<Vec<MapMark>> = handed
        .0
        .iter()
        .map(|handover| vec![MapMark::Pending; handover.state().finalized_suffix.len()])
        .collect();

    map_ordered_slices(
        &handed.0,
        &slices,
        &mut joined,
        &mut word_maps,
        &mut file_maps,
        &mut mapped_words,
        &mut mapped_paths,
    );
    map_remaining_entries(
        &handed.0,
        &mut joined,
        &mut word_maps,
        &mut file_maps,
        &mapped_words,
        &mapped_paths,
    );

    let joined_blocks =
        merge_renumbered_records(handed, store, &file_maps, &word_maps, &mut joined);
    instruments.leave(
        start,
        &[MeasurementCount {
            name: ROWS_IN,
            value: CountAmount::from(joined_blocks.0),
        }],
    );
    joined
}
