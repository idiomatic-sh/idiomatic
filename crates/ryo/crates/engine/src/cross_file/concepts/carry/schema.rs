//! Worker-to-destination table packing (`WorkerTransfer`), per-source mapping, and join helpers.

use super::interface::CarryNumbers;
use super::types::Handover;
use crate::cross_file::concepts::joined::types::{JoinedHandovers, WorkerOrdinal};
use crate::scan::concepts::answers::types::AbsentWord;
use crate::scan::concepts::crossing_origins::types::CarrySource;
use crate::scan::types::FileLanguage;
use rustc_hash::FxHashMap;
use ryo_language::{FilePath, SourcePath};
use ryo_relations::FileId;
use ryo_symbols::{Dictionary, FrozenDictionary, Intern as _, Lookup as _, TextBytes, TextId};
use ryo_table::{
    CellKind, CellWord, ColumnNumber, ColumnRead as _, Count, Half, PackTables, PackedColumn,
    RowNumber, StoredRead as _, TableColumns as _, TableError, Tables,
};

/// One source table offered to [`WorkerTransfer::carry`].
pub(crate) struct CarryBlock<'t, B, T> {
    /// Block identifier passed through to the publish callback.
    pub block: B,
    /// Source table handle to pack.
    pub table: &'t T,
    /// Retained column ordinals; unmentioned columns collapse to NULL constants.
    pub retained: &'t [ColumnNumber],
}

/// Whether one worker-local word or path slot has been mapped into the joined dictionary.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum MapMark {
    /// Not yet mapped by any boundary slice.
    Pending,
    /// Already mapped into coordinator numbering.
    Mapped,
}

/// The packing capability and numbering for this source and destination.
pub(crate) struct WorkerTransfer<'a, S, N> {
    /// Packing store or worker buffers.
    store: &'a mut S,
    /// Per-source file and symbol mapper.
    numbers: &'a mut N,
}

impl<'a, S, N> WorkerTransfer<'a, S, N>
where
    S: PackTables,
    N: CarryNumbers,
{
    /// Bind the worker resources once for the tables produced by this source.
    pub(crate) const fn new(store: &'a mut S, numbers: &'a mut N) -> Self {
        Self { store, numbers }
    }

    /// Publish each packed block before requesting another table from this source.
    ///
    /// # Errors
    ///
    /// Returns the first packing error. Earlier blocks remain published.
    pub(crate) fn carry<'t, B>(
        &mut self,
        home: CellWord,
        blocks: impl IntoIterator<Item = CarryBlock<'t, B, S::Table>>,
        mut publish: impl FnMut(B, S::Packed),
    ) -> Result<(), TableError>
    where
        S::Table: 't,
    {
        for item in blocks {
            publish(item.block, self.pack(item.table, home, item.retained)?);
        }
        Ok(())
    }

    /// Translate only retained identifiers, then give the columns to their representation owner.
    ///
    /// # Errors
    ///
    /// Returns [`TableError`] on unknown source files, invalid nodes, unknown words, missing
    /// public absent identity, or packing mismatches.
    pub(crate) fn pack(
        &mut self,
        table: &S::Table,
        home: CellWord,
        retained: &[ColumnNumber],
    ) -> Result<S::Packed, TableError> {
        let origin = self.numbers.file(home)?;
        let reader = self.store.columns(table);
        let width = usize::from(reader.width());
        let rows = usize::from(reader.rows());
        let absent = CellWord::from(u64::MAX);
        if rows == 0_usize {
            let columns = std::iter::repeat_n(absent, width).map(PackedColumn::Constant);
            return self.store.pack(table, CellWord::from(0_u64), columns);
        }
        let mut columns = Vec::with_capacity(width);
        columns.resize_with(width, || PackedColumn::Constant(absent));
        for &requested in retained {
            if let Ok(index) = usize::try_from(u32::from(requested))
                && let Some(slot) = columns.get_mut(index)
            {
                *slot = PackedColumn::Original;
            }
        }
        for (ordinal, slot) in (0_u32..=u32::MAX).zip(&mut columns) {
            if !matches!(slot, PackedColumn::Original) {
                continue;
            }
            let column = ColumnNumber::from(ordinal);
            let kind = reader.kind(column);
            if matches!(kind, CellKind::Span | CellKind::Number | CellKind::Flag) {
                continue;
            }
            let last = u32::try_from(rows - 1_usize).map_err(|_err| TableError::TooManyRows)?;
            let cursor = reader.column(column);
            let ordinals = (0_u32..=last).map(RowNumber::from);
            if kind == CellKind::File && ordinals.clone().all(|row| cursor.at(row) == home) {
                *slot = PackedColumn::Constant(origin);
                continue;
            }
            let mut translated = Vec::with_capacity(rows);
            for row in ordinals {
                let word = cursor.at(row);
                let mapped = match kind {
                    _ if word == absent => word,
                    CellKind::File if word == home => origin,
                    CellKind::File => self.numbers.file(word)?,
                    CellKind::Symbol => self.numbers.word(word)?,
                    CellKind::Node => {
                        let node = u32::try_from(u64::from(word))
                            .map_err(|_err| TableError::UnboundNode { node: word })?;
                        CellWord::from((u64::from(origin) << 32_u32) | u64::from(node))
                    }
                    CellKind::Span | CellKind::Number | CellKind::Flag => word,
                };
                translated.push(mapped);
            }
            *slot = PackedColumn::Translated(translated);
        }
        self.store.pack(table, origin, columns)
    }
}

/// Per-source mapper translating scan-side file and symbol IDs into a worker's [`Handover`].
pub(crate) struct SourceNumbers<'a, S>
where
    S: Tables,
{
    /// Source file paths, dictionary, reserved reasons, and absent identity.
    source: CarrySource<'a>,
    /// Destination worker handover owning transfer-world paths and words.
    handover: &'a mut Handover<S>,
    /// Per-source memoized file ID translations.
    files: FxHashMap<FileId, CellWord>,
    /// Per-source memoized word ID translations (pre-seeded with reserved reasons).
    words: FxHashMap<TextId, CellWord>,
}

impl<'a, S> SourceNumbers<'a, S>
where
    S: Tables,
{
    /// Binds one source mapper for a single `CrossFileSink::carry` call, pre-seeding reserved
    /// reason translations for the source language by declaration position.
    pub(crate) fn new(source: CarrySource<'a>, handover: &'a mut Handover<S>) -> Self {
        let mut words = FxHashMap::default();
        if let FileLanguage::Claimed(lang) = source.language
            && let Some(dst_reasons) = handover.state().reserved_reasons.get(&lang)
        {
            for (&src_id, &dst_id) in source.reserved.iter().zip(dst_reasons.iter()) {
                let _prev = words.insert(src_id, CellWord::from(u64::from(u32::from(dst_id))));
            }
        }
        Self {
            source,
            handover,
            files: FxHashMap::default(),
            words,
        }
    }
}

impl<S> CarryNumbers for SourceNumbers<'_, S>
where
    S: Tables,
{
    fn file(&mut self, file: CellWord) -> Result<CellWord, TableError> {
        let raw =
            u32::try_from(u64::from(file)).map_err(|_err| TableError::UnboundFile { file })?;
        let src_id = FileId::from(raw);
        if let Some(&cached) = self.files.get(&src_id) {
            return Ok(cached);
        }
        let idx = usize::try_from(raw).map_err(|_err| TableError::UnboundFile { file })?;
        let Some(&path) = self.source.paths.get(idx) else {
            return Err(TableError::UnboundFile { file });
        };
        let dst = self.handover.intern_path(path)?;
        let mapped = CellWord::from(u64::from(u32::from(dst)));
        let _prev = self.files.insert(src_id, mapped);
        Ok(mapped)
    }

    fn word(&mut self, word: CellWord) -> Result<CellWord, TableError> {
        let raw =
            u32::try_from(u64::from(word)).map_err(|_err| TableError::UnboundWord { word })?;
        let src_id = TextId::from(raw);
        if self.source.absent == AbsentWord::Known(src_id) {
            return match self.handover.state().absent {
                AbsentWord::Known(dst_absent) => {
                    Ok(CellWord::from(u64::from(u32::from(dst_absent))))
                }
                AbsentWord::Missing => Err(TableError::MissingPublicNull),
            };
        }
        if let Some(&cached) = self.words.get(&src_id) {
            return Ok(cached);
        }
        if u64::from(raw) >= u64::from(self.source.symbols.count()) {
            return Err(TableError::UnboundWord { word });
        }
        let spelling = self.source.symbols.text(src_id);
        let dst_id = self.handover.state_mut().words.intern(spelling);
        let mapped = CellWord::from(u64::from(u32::from(dst_id)));
        let _prev = self.words.insert(src_id, mapped);
        Ok(mapped)
    }
}

/// Deterministic sort key for one file record across all worker handovers.
pub(crate) struct BoundarySlice {
    /// Lexical file path when known, or empty path for fallback tie-breaking.
    pub path: FilePath,
    /// Original file identifier.
    pub file: FileId,
    /// Worker shard index in `Handovers`.
    pub worker: WorkerOrdinal,
    /// Range start of worker-local path ordinals introduced by this file.
    pub path_start: Count,
    /// Exclusive end of worker-local path ordinals.
    pub path_end: Count,
    /// Range start of worker-local suffix word ordinals introduced by this file.
    pub word_start: Count,
    /// Exclusive end of worker-local suffix word ordinals.
    pub word_end: Count,
}

/// Seeds the joined dictionary with the shared program prefix and reserved vocabulary slots.
pub(crate) fn seed_joined_words<S>(handed: &[Handover<S>]) -> Dictionary
where
    S: Tables,
{
    match handed.first().map(Handover::state) {
        Some(first) => {
            let mut words = ryo_symbols::intern::service::seeded(&first.prefix);
            let frozen_count = u64::from(first.prefix.count());
            for slot in frozen_count..first.prefix_count.0 {
                if let Ok(raw) = u32::try_from(slot) {
                    let bytes = first.words.text(TextId::from(raw));
                    let _id = words.reserve(bytes);
                }
            }
            words
        }
        None => ryo_symbols::intern::service::seeded(&FrozenDictionary::default()),
    }
}

/// Maps worker-local words and paths in deterministic file-sorted order.
pub(crate) fn map_ordered_slices<S>(
    handed: &[Handover<S>],
    slices: &[BoundarySlice],
    joined: &mut JoinedHandovers<S>,
    word_maps: &mut [Vec<Half>],
    file_maps: &mut [Vec<Half>],
    mapped_words: &mut [Vec<MapMark>],
    mapped_paths: &mut [Vec<MapMark>],
) where
    S: Tables,
{
    for slice in slices {
        let worker_idx = slice.worker.0;
        let Some(handover) = handed.get(worker_idx).map(Handover::state) else {
            continue;
        };
        let prefix_usize = usize::try_from(handover.prefix_count.0).unwrap_or(0_usize);
        for local_word in usize::from(slice.word_start)..usize::from(slice.word_end) {
            if let Some(word_bytes) = handover.finalized_suffix.get(local_word)
                && let Some(mark) = mapped_words
                    .get_mut(worker_idx)
                    .and_then(|flags| flags.get_mut(local_word))
                && *mark == MapMark::Pending
            {
                let dst = joined
                    .words
                    .intern(TextBytes::from(<&[u8]>::from(word_bytes.as_slice())));
                if let Some(entry) = word_maps
                    .get_mut(worker_idx)
                    .and_then(|map| map.get_mut(prefix_usize + local_word))
                {
                    *entry = Half::from(u32::from(dst));
                }
                *mark = MapMark::Mapped;
            }
        }
        for local_path in usize::from(slice.path_start)..usize::from(slice.path_end) {
            if let Some(path) = handover.paths.get(local_path)
                && let Some(mark) = mapped_paths
                    .get_mut(worker_idx)
                    .and_then(|flags| flags.get_mut(local_path))
                && *mark == MapMark::Pending
            {
                let dst = joined.intern_path(SourcePath::from(path.as_ref()));
                if let Some(entry) = file_maps
                    .get_mut(worker_idx)
                    .and_then(|map| map.get_mut(local_path))
                {
                    *entry = Half::from(u32::from(dst));
                }
                *mark = MapMark::Mapped;
            }
        }
    }
}

/// Maps any remaining suffix words or paths that were not attached to a boundary slice.
pub(crate) fn map_remaining_entries<S>(
    handed: &[Handover<S>],
    joined: &mut JoinedHandovers<S>,
    word_maps: &mut [Vec<Half>],
    file_maps: &mut [Vec<Half>],
    mapped_words: &[Vec<MapMark>],
    mapped_paths: &[Vec<MapMark>],
) where
    S: Tables,
{
    for (worker_idx, handover) in handed.iter().enumerate() {
        let state = handover.state();
        let prefix_usize = usize::try_from(state.prefix_count.0).unwrap_or(0_usize);
        for (local_word, word_bytes) in state.finalized_suffix.iter().enumerate() {
            let mark = mapped_words
                .get(worker_idx)
                .and_then(|flags| flags.get(local_word))
                .copied()
                .unwrap_or(MapMark::Pending);
            if mark == MapMark::Pending {
                let dst = joined
                    .words
                    .intern(TextBytes::from(<&[u8]>::from(word_bytes.as_slice())));
                if let Some(entry) = word_maps
                    .get_mut(worker_idx)
                    .and_then(|map| map.get_mut(prefix_usize + local_word))
                {
                    *entry = Half::from(u32::from(dst));
                }
            }
        }
        for (local_path, path) in state.paths.iter().enumerate() {
            let mark = mapped_paths
                .get(worker_idx)
                .and_then(|flags| flags.get(local_path))
                .copied()
                .unwrap_or(MapMark::Pending);
            if mark == MapMark::Pending {
                let dst = joined.intern_path(SourcePath::from(path.as_ref()));
                if let Some(entry) = file_maps
                    .get_mut(worker_idx)
                    .and_then(|map| map.get_mut(local_path))
                {
                    *entry = Half::from(u32::from(dst));
                }
            }
        }
    }
}
