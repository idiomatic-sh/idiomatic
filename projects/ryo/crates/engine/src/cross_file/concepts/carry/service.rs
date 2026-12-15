//! Worker-to-destination handover transfer (`Handover`, `FileHandover`, `WorkerTransfer`),
//! `CrossFileSink`, shard `receive` finalization, and deterministic file-order handover joining.

use super::interface::CarryNumbers;
use super::types::{
    CarriedEntry, CarryBlock, FileHandover, FileHandoverRecord, FinalizeState, FrontierRecord,
    Handover, IntakeState, PackedSuffix, SourceNumbers, SuffixEnd, TransferVocabulary, WordSlot,
    WorkerTransfer,
};
use crate::cross_file::concepts::joined::service::checked_file_id;
use crate::cross_file::concepts::joined::types::{
    BlockCount, BlockKey, DispatchedRequest, FrontierSlotKey, JoinedHandovers, LanguageNotes,
    OwnedCutFrontier,
};
use crate::cross_file::types::{CrossFileCount, CrossFilePoint, Handovers};
use crate::scan::concepts::answers::types::AbsentWord;
use crate::scan::concepts::crossing_origins::types::{CarrySource, CarryTable, CutFrontier};
use crate::scan::concepts::outcomes::types::BindingPlace;
use crate::scan::interface::CrossFileSink;
use crate::scan::types::{FileLanguage, RequestPlace};
use instrumentation::{CountAmount, Instruments, MeasurementCount};
use rustc_hash::FxHashMap;
use ryo_language::{Bytes, FilePath, LanguageNumber, ManifestText, SourcePath};
use ryo_operators::FileBuffers;
use ryo_relations::cells::types::FileId;
use ryo_symbols::{
    intern::types::Dictionary,
    lookup::types::{FrozenDictionary, TextBytes, TextId, TextLookup},
};
use ryo_table::{
    column_read::interface::ColumnReadServicePort as _,
    pack_tables::interface::PackTablesServicePort as PackTables,
    stored_read::interface::StoredReadServicePort as _,
    table::{
        errors::TableError,
        schema::ColumnNumber,
        types::{
            CellKind, CellWord, Count, FileRenumbering, Half, PackedColumn, RowNumber,
            WordRenumbering,
        },
    },
    table_columns::interface::TableColumnsServicePort as _,
    worker_tables::interface::WorkerTablesServicePort as Tables,
};

impl<S: Tables> Handover<S> {
    /// Opens one worker's hand-over seeded with declared words and reserved unknown reasons.
    #[must_use = "Pass FileHandover from Handover::file to ScanServicePort::scan and finalize with CrossFileServicePort::receive."]
    pub(crate) fn new(
        prefix: &FrozenDictionary,
        absent: AbsentWord,
        vocabularies: &[TransferVocabulary<'_>],
        dictionaries: &impl ryo_symbols::intern::interface::InternServicePort,
    ) -> Self {
        let mut words = dictionaries.seeded(prefix);
        let mut reserved_reasons: FxHashMap<LanguageNumber, Vec<TextId>> = FxHashMap::default();
        for vocab in vocabularies {
            let mut ids = Vec::with_capacity(vocab.reasons.len());
            for reason in vocab.reasons {
                let spelling: &'static str = reason.text.into();
                ids.push(dictionaries.reserve(&mut words, TextBytes::from(spelling.as_bytes())));
            }
            let _prev = reserved_reasons.insert(vocab.language, ids);
        }
        let prefix_count = WordSlot(u64::from(ryo_symbols::lookup::types::TextCount::from(
            &words,
        )));
        Self {
            prefix: prefix.clone(),
            words,
            prefix_count,
            absent,
            reserved_reasons,
            paths: Vec::new(),
            path_ids: FxHashMap::default(),
            records: Vec::new(),
            dispatched_requests: Vec::new(),
            reserved_prefix: PackedSuffix::default(),
            finalized_suffix: PackedSuffix::default(),
            finalized: FinalizeState::Open,
        }
    }

    /// Interns `path` in this worker's transfer world on first encounter and returns its ordinal.
    pub(crate) fn intern_path(&mut self, path: SourcePath<'_>) -> Result<FileId, TableError> {
        let owned = FilePath::from(path.as_ref().to_owned());
        if let Some(&existing) = self.path_ids.get(&owned) {
            return Ok(existing);
        }
        let id = checked_file_id(Count::from(self.paths.len()))?;
        self.paths.push(owned.clone());
        let _prev = self.path_ids.insert(owned, id);
        Ok(id)
    }

    /// Returns the number of committed non-silent file records in this handover.
    #[cfg(test)]
    pub(crate) fn record_count(&self) -> Count {
        Count::from(self.records.len())
    }
}

impl<S: Tables, I> Drop for FileHandover<'_, S, I> {
    fn drop(&mut self) {
        if self.intake == IntakeState::Finalized {
            return;
        }
        let has_data = !self.blocks.is_empty()
            || !self.frontiers.is_empty()
            || self.notes.is_some()
            || self.manifest.is_some();
        if !has_data {
            return;
        }
        let Some(file) = self.file else {
            return;
        };
        self.handover.records.push(FileHandoverRecord {
            file,
            blocks: std::mem::take(&mut self.blocks).into_boxed_slice(),
            frontiers: std::mem::take(&mut self.frontiers).into_boxed_slice(),
            notes: self.notes.take(),
            manifest: self.manifest.take(),
        });
    }
}

impl<'a, S, N> WorkerTransfer<'a, S, N>
where
    S: ryo_operators::worker_write::interface::WorkerWriteServicePort,
    N: CarryNumbers,
{
    /// Bind the worker resources once for the tables produced by this source.
    pub(crate) const fn new(store: S, numbers: &'a mut N) -> Self {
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
        blocks: impl IntoIterator<Item = CarryBlock<'t, B, <S::Store as PackTables>::Table>>,
        mut publish: impl FnMut(B, <S::Store as PackTables>::Packed),
    ) -> Result<(), TableError>
    where
        <S::Store as PackTables>::Table: 't,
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
        table: &<S::Store as PackTables>::Table,
        home: CellWord,
        retained: &[ColumnNumber],
    ) -> Result<<S::Store as PackTables>::Packed, TableError> {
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

/// Binds one source mapper for a single `CrossFileSink::carry` call, pre-seeding reserved
/// reason translations for the source language by declaration position and refusing length
/// mismatches instead of silently truncating.
///
/// # Errors
///
/// Returns [`TableError::UnboundWord`] when `source.reserved` and the destination handover's
/// reserved vocabulary for `source.language` differ in length.
fn source_numbers<'a, S, I>(
    dictionaries: &'a I,
    source: CarrySource<'a>,
    handover: &'a mut Handover<S>,
) -> Result<SourceNumbers<'a, S, I>, TableError>
where
    S: Tables,
{
    let mut words = FxHashMap::default();
    let dst_reasons: &[TextId] = match source.language {
        FileLanguage::Claimed(lang) => handover
            .reserved_reasons
            .get(&lang)
            .map_or(&[][..], Vec::as_slice),
        FileLanguage::Unclaimed => &[],
    };
    if source.reserved.len() != dst_reasons.len() {
        let offending = source
            .reserved
            .get(dst_reasons.len())
            .map_or(CellWord::from(u64::MAX), |&id| {
                CellWord::from(u64::from(u32::from(id)))
            });
        return Err(TableError::UnboundWord { word: offending });
    }
    for (idx, &src_id) in source.reserved.iter().enumerate() {
        if let Some(&dst_id) = dst_reasons.get(idx) {
            let _prev = words.insert(src_id, CellWord::from(u64::from(u32::from(dst_id))));
        }
    }
    Ok(SourceNumbers {
        dictionaries,
        source,
        handover,
        files: FxHashMap::default(),
        words,
    })
}

impl<S: Tables, I: ryo_symbols::intern::interface::InternServicePort> CarryNumbers
    for SourceNumbers<'_, S, I>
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
            return match self.handover.absent {
                AbsentWord::Known(dst_absent) => {
                    Ok(CellWord::from(u64::from(u32::from(dst_absent))))
                }
                AbsentWord::Missing => Err(TableError::MissingPublicNull),
            };
        }
        if let Some(&cached) = self.words.get(&src_id) {
            return Ok(cached);
        }
        if u64::from(raw)
            >= u64::from(ryo_symbols::lookup::types::TextCount::from(
                self.source.symbols,
            ))
        {
            return Err(TableError::UnboundWord { word });
        }
        let spelling = TextBytes::from(&self.source.symbols[src_id]);
        let dst_id = self.dictionaries.intern(&mut self.handover.words, spelling);
        let mapped = CellWord::from(u64::from(u32::from(dst_id)));
        let _prev = self.words.insert(src_id, mapped);
        Ok(mapped)
    }
}

impl<
    S: Tables,
    I: Instruments,
    D: ryo_symbols::intern::interface::InternServicePort<Instruments = I>,
> CrossFileSink<S, I> for FileHandover<'_, S, D>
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
        if self.intake == IntakeState::Finalized {
            return Err(TableError::UnboundFile {
                file: CellWord::from(u64::from(u32::from(file))),
            });
        }
        self.file = Some(file);
        let home = CellWord::from(u64::from(u32::from(file)));
        let mut mapper = source_numbers(self.dictionaries, source, self.handover)?;
        let mut transfer = WorkerTransfer::new(buffers.writes(), &mut mapper);
        let iter = tables.into_iter().map(|entry| CarryBlock {
            block: entry.block,
            table: entry.table,
            retained: entry.retained,
        });
        let blocks = &mut self.blocks;
        let positions = &mut self.block_positions;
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
        if self.intake == IntakeState::Finalized {
            return;
        }
        if self.last_dispatched_request != Some(request) {
            self.handover
                .dispatched_requests
                .push(DispatchedRequest { file, request });
            self.last_dispatched_request = Some(request);
        }
        let owned = match part {
            CutFrontier::Rows { inputs, partial } => OwnedCutFrontier::Rows {
                inputs: Box::from(inputs),
                partial: Box::from(partial),
            },
            CutFrontier::Empty { partial: [] } => return,
            CutFrontier::Empty { partial } => OwnedCutFrontier::Empty {
                partial: Box::from(partial),
            },
            CutFrontier::SyntaxRejected => OwnedCutFrontier::SyntaxRejected,
            CutFrontier::Refused(refusal) => OwnedCutFrontier::Refused(refusal.clone()),
        };
        self.file = Some(file);
        self.frontiers.push(FrontierRecord {
            file,
            binding,
            request,
            part: owned,
        });
    }

    fn notes(&mut self, file: FileId, language: LanguageNumber, notes: Bytes) {
        if self.intake == IntakeState::Finalized {
            return;
        }
        self.file = Some(file);
        self.notes = Some(LanguageNotes {
            language,
            bytes: notes,
        });
    }

    fn manifest(&mut self, file: FileId, text: ManifestText) {
        if self.intake == IntakeState::Finalized {
            return;
        }
        self.file = Some(file);
        self.manifest = Some(text);
    }
}

impl PackedSuffix {
    /// Captures all word spellings in `start..end` from `words` into one contiguous buffer.
    fn capture_range(words: &Dictionary, start: WordSlot, end: WordSlot) -> Self {
        if end.0 <= start.0 {
            return Self::default();
        }
        let count = usize::try_from(end.0 - start.0).unwrap_or(0_usize);
        let mut total_bytes = 0_usize;
        for slot in start.0..end.0 {
            if let Ok(raw) = u32::try_from(slot) {
                let bytes: &[u8] = &words[TextId::from(raw)];
                total_bytes = total_bytes.saturating_add(bytes.len());
            }
        }
        let mut raw_bytes = Vec::with_capacity(total_bytes);
        let mut ends = Vec::with_capacity(count);
        for slot in start.0..end.0 {
            if let Ok(raw) = u32::try_from(slot) {
                let bytes: &[u8] = &words[TextId::from(raw)];
                raw_bytes.extend_from_slice(bytes);
                ends.push(SuffixEnd(raw_bytes.len()));
            }
        }
        Self {
            bytes: Bytes::from(raw_bytes),
            ends,
        }
    }

    /// Returns the number of packed word spellings.
    fn len(&self) -> Count {
        Count::from(self.ends.len())
    }

    /// Iterates over every packed word spelling as a borrowed `TextBytes` slice in slot order.
    fn iter(&self) -> impl Iterator<Item = TextBytes<'_>> {
        let bytes: &[u8] = self.bytes.as_slice().into();
        let mut prev = 0_usize;
        self.ends.iter().map(move |&SuffixEnd(end)| {
            let start = prev;
            prev = end;
            TextBytes::from(bytes.get(start..end).unwrap_or(&[]))
        })
    }
}

/// Sub-service owning instrumentation for handover suffix finalization and coordinator join.
#[derive(Clone, Debug)]
pub(crate) struct CarryService<I, D> {
    /// Creates coordinator dictionaries using the worker kit.
    dictionaries: D,
    /// Measuring adapter for `cross_file.receive` and `cross_file.carry.join`.
    instruments: I,
}

impl<I: Instruments, D: ryo_symbols::intern::interface::InternServicePort<Instruments = I>>
    CarryService<I, D>
{
    /// Constructs a carry service instrumented with `instruments`.
    pub(crate) const fn new(instruments: I, dictionaries: D) -> Self {
        Self {
            dictionaries,
            instruments,
        }
    }

    /// Opens the intake for the next file, handed to `ScanServicePort::scan` as its `CrossFileSink`.
    ///
    /// If this handover has already been finalized by `CrossFileServicePort::receive`, the returned intake
    /// refuses `carry` calls and commits nothing on drop.
    #[must_use = "Pass FileHandover to ScanServicePort::scan; a silent intake commits nothing on drop."]
    pub(crate) fn file<'a, S>(&'a self, handover: &'a mut Handover<S>) -> FileHandover<'a, S, D>
    where
        S: Tables,
    {
        let intake = match handover.finalized {
            FinalizeState::Open => IntakeState::Open,
            FinalizeState::Finalized => IntakeState::Finalized,
        };
        FileHandover {
            handover,
            dictionaries: &self.dictionaries,
            intake,
            file: None,
            blocks: Vec::new(),
            block_positions: FxHashMap::default(),
            frontiers: Vec::new(),
            notes: None,
            manifest: None,
            last_dispatched_request: None,
        }
    }

    /// Interns all distinct suffix words and paths across every worker handover in deterministic
    /// sorted order so subsequent per-worker consumption needs only read-only canonical lookups.
    fn intern_canonical_vocabulary<S>(
        &self,
        handed: &[Handover<S>],
        joined: &mut JoinedHandovers<S>,
    ) -> Result<(), TableError>
    where
        S: Tables,
    {
        let total_words: usize = handed
            .iter()
            .map(|handover| usize::from(handover.finalized_suffix.len()))
            .sum();
        let total_paths: usize = handed.iter().map(|handover| handover.paths.len()).sum();
        let mut distinct_words: Vec<&[u8]> = Vec::with_capacity(total_words);
        let mut distinct_paths: Vec<&str> = Vec::with_capacity(total_paths);
        for handover in handed {
            distinct_words.extend(handover.finalized_suffix.iter().map(<&[u8]>::from));
            for path in &handover.paths {
                distinct_paths.push(path.as_ref());
            }
        }
        distinct_words.sort_unstable();
        distinct_words.dedup();
        distinct_paths.sort_unstable();
        distinct_paths.dedup();

        for word_bytes in distinct_words {
            let _id = self
                .dictionaries
                .intern(&mut joined.words, TextBytes::from(word_bytes));
        }
        for path in distinct_paths {
            let _id = joined.intern_path(SourcePath::from(path))?;
        }
        Ok(())
    }

    /// Builds one worker's canonical word and file renumbering tables into reusable scratch vectors.
    fn fill_worker_maps<S>(
        &self,
        handover: &Handover<S>,
        joined: &JoinedHandovers<S>,
        wmap: &mut Vec<Half>,
        fmap: &mut Vec<Half>,
    ) -> Result<(), TableError>
    where
        S: Tables,
    {
        let prefix = handover.prefix_count.0;
        let prefix_usize = usize::try_from(prefix).unwrap_or(0_usize);
        wmap.clear();
        wmap.reserve(prefix_usize.saturating_add(usize::from(handover.finalized_suffix.len())));
        for slot in 0_u64..prefix {
            let raw = u32::try_from(slot).map_err(|_err| TableError::TooManyRows)?;
            wmap.push(Half::from(raw));
        }
        for (offset, word_bytes) in handover.finalized_suffix.iter().enumerate() {
            let TextLookup::Found(dst) = self.dictionaries.find(&joined.words, word_bytes) else {
                let slot = prefix.saturating_add(u64::try_from(offset).unwrap_or(u64::MAX));
                return Err(TableError::UnboundWord {
                    word: CellWord::from(slot),
                });
            };
            wmap.push(Half::from(u32::from(dst)));
        }

        fmap.clear();
        fmap.reserve(handover.paths.len());
        for (file_idx, path) in handover.paths.iter().enumerate() {
            let Some(&dst) = joined.path_ids.get(path) else {
                return Err(TableError::UnboundFile {
                    file: CellWord::from(u64::try_from(file_idx).unwrap_or(u64::MAX)),
                });
            };
            fmap.push(Half::from(u32::from(dst)));
        }
        Ok(())
    }

    /// Consumes worker handovers one at a time, dropping each worker's suffix, paths, and packed
    /// blocks immediately as its records are renumbered and folded into `joined`.
    fn consume_renumbered_handovers<S>(
        &self,
        handed: Handovers<S>,
        store: &mut S,
        joined: &mut JoinedHandovers<S>,
    ) -> Result<BlockCount, TableError>
    where
        S: Tables,
    {
        let shared_rejected = std::sync::Arc::new(OwnedCutFrontier::SyntaxRejected);
        let (mut total_blocks, mut total_frontiers, mut total_dispatched) =
            (0_usize, 0_usize, 0_usize);
        for handover in &handed.0 {
            total_dispatched += handover.dispatched_requests.len();
            for rec in &handover.records {
                total_blocks += rec.blocks.len();
                total_frontiers += rec
                    .frontiers
                    .iter()
                    .filter(|frontier| {
                        !matches!(
                            &frontier.part,
                            OwnedCutFrontier::Empty { partial } if partial.is_empty()
                        )
                    })
                    .count();
            }
        }
        let reserve_dispatched = if handed.0.len() > 1_usize {
            total_dispatched
        } else {
            0_usize
        };
        joined.reserve_for_join(
            Count::from(total_blocks),
            Count::from(total_frontiers),
            Count::from(reserve_dispatched),
        );

        let mut wmap: Vec<Half> = Vec::new();
        let mut fmap: Vec<Half> = Vec::new();
        let mut joined_blocks = 0_u64;

        for handover in handed.0 {
            self.fill_worker_maps(&handover, joined, &mut wmap, &mut fmap)?;
            let Handover {
                records,
                dispatched_requests,
                finalized_suffix,
                reserved_prefix,
                paths,
                ..
            } = handover;
            drop(finalized_suffix);
            drop(reserved_prefix);
            drop(paths);
            if joined.dispatched_requests.is_empty() {
                joined.dispatched_requests = dispatched_requests;
            } else {
                joined.dispatched_requests.extend(dispatched_requests);
            }

            let f_renum = FileRenumbering(&fmap);
            let w_renum = WordRenumbering(&wmap);
            for rec in records {
                for entry in rec.blocks {
                    let renumbered = store.renumber(entry.packed, f_renum, w_renum);
                    let key = BlockKey {
                        file: rec.file,
                        block: entry.block,
                    };
                    joined.insert_block(key, renumbered);
                    joined_blocks = joined_blocks.saturating_add(1_u64);
                }
                for frontier in rec.frontiers {
                    let key = FrontierSlotKey {
                        file: frontier.file,
                        binding: frontier.binding,
                        request: frontier.request,
                    };
                    match frontier.part {
                        OwnedCutFrontier::Empty { partial } if partial.is_empty() => {}
                        OwnedCutFrontier::SyntaxRejected => {
                            joined
                                .insert_frontier_arc(key, std::sync::Arc::clone(&shared_rejected));
                        }
                        other @ (OwnedCutFrontier::Rows { .. }
                        | OwnedCutFrontier::Empty { .. }
                        | OwnedCutFrontier::Refused(_)) => joined.insert_frontier(key, other),
                    }
                }
                if let Some(notes) = rec.notes {
                    let _prev = joined.notes.insert(rec.file, notes);
                }
                if let Some(manifest) = rec.manifest {
                    let _prev = joined.manifests.insert(rec.file, manifest);
                }
            }
        }
        joined.dispatched_requests.sort_unstable();
        joined.dispatched_requests.dedup();
        Ok(BlockCount(joined_blocks))
    }

    /// Seeds the joined dictionary with the shared program prefix and reserved vocabulary slots.
    fn seed_joined_words<S>(
        &self,
        handed: &[Handover<S>],
        base_prefix: Option<&FrozenDictionary>,
    ) -> Dictionary
    where
        S: Tables,
    {
        match handed.first() {
            Some(first) => {
                let mut words = self.dictionaries.seeded(&first.prefix);
                for reserved_bytes in first.reserved_prefix.iter() {
                    let _id = self.dictionaries.reserve(&mut words, reserved_bytes);
                }
                words
            }
            None => match base_prefix {
                Some(prefix) => self.dictionaries.seeded(prefix),
                None => self.dictionaries.seeded(&FrozenDictionary::default()),
            },
        }
    }

    /// Extracts reserved prefix and suffix word spellings past `handover.prefix_count`, drops
    /// transfer-time dictionaries and lookup maps immediately, and marks the handover finalized.
    /// Idempotent when `handover` is already finalized.
    fn freeze_suffix<S>(&self, handover: &mut Handover<S>)
    where
        S: Tables,
    {
        if handover.finalized == FinalizeState::Finalized {
            return;
        }
        let frozen_count = WordSlot(u64::from(ryo_symbols::lookup::types::TextCount::from(
            &handover.prefix,
        )));
        let total_words = WordSlot(u64::from(ryo_symbols::lookup::types::TextCount::from(
            &handover.words,
        )));
        handover.reserved_prefix =
            PackedSuffix::capture_range(&handover.words, frozen_count, handover.prefix_count);
        handover.finalized_suffix =
            PackedSuffix::capture_range(&handover.words, handover.prefix_count, total_words);
        // Drop per-worker transfer dictionary, reverse path map, and reserved reason map immediately
        // once finalized so idle worker handovers do not retain hash tables until coordinator join.
        handover.words = self.dictionaries.layer(&FrozenDictionary::default());
        handover.path_ids = FxHashMap::default();
        handover.reserved_reasons = FxHashMap::default();
        handover.paths.shrink_to_fit();
        handover.records.shrink_to_fit();
        handover.finalized = FinalizeState::Finalized;
    }

    /// Ensures `handover` has a finalized suffix even if a caller omitted an explicit `receive` call.
    fn ensure_suffix<S>(&self, handover: &mut Handover<S>)
    where
        S: Tables,
    {
        if handover.finalized == FinalizeState::Open {
            self.freeze_suffix(handover);
        }
    }
    /// Finalizes one shard's transfer-world suffix once after all file sinks have dropped.
    pub(crate) fn finalize_handover<S>(&self, handover: &mut Handover<S>)
    where
        S: Tables,
    {
        let start = self.instruments.enter(CrossFilePoint::Receive.into());
        self.freeze_suffix(handover);
        let blocks_in: u64 = handover
            .records
            .iter()
            .map(|rec| u64::try_from(rec.blocks.len()).unwrap_or(u64::MAX))
            .sum();
        self.instruments.leave(
            start,
            &[MeasurementCount {
                name: CrossFileCount::RowsIn.into(),
                value: CountAmount::from(blocks_in),
            }],
        );
    }

    /// Joins every worker's handover in canonical sorted order and renumbers each packed block once.
    ///
    /// # Errors
    ///
    /// Returns [`TableError::TooManyRows`] if combined distinct paths exceed `u32::MAX`.
    pub(crate) fn join_handovers<S>(
        &self,
        mut handed: Handovers<S>,
        base_prefix: Option<&FrozenDictionary>,
        store: &mut S,
    ) -> Result<JoinedHandovers<S>, TableError>
    where
        S: Tables,
    {
        let start = self.instruments.enter(CrossFilePoint::CarryJoin.into());
        for handover in &mut handed.0 {
            self.ensure_suffix(handover);
        }

        let mut joined =
            JoinedHandovers::with_words(self.seed_joined_words(&handed.0, base_prefix));

        if let Err(err) = self.intern_canonical_vocabulary(&handed.0, &mut joined) {
            self.instruments.leave(start, &[]);
            return Err(err);
        }

        let joined_blocks = match self.consume_renumbered_handovers(handed, store, &mut joined) {
            Ok(blocks) => blocks,
            Err(err) => {
                self.instruments.leave(start, &[]);
                return Err(err);
            }
        };
        self.instruments.leave(
            start,
            &[MeasurementCount {
                name: CrossFileCount::RowsIn.into(),
                value: CountAmount::from(joined_blocks.0),
            }],
        );
        Ok(joined)
    }
}
