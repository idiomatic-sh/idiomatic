//! Worker-to-destination handover transfer (`Handover`, `FileHandoverWriter`, `WorkerTransfer`),
//! `CrossFileSinkServicePort`, shard `receive` finalization, and deterministic file-order handover joining.
use super::interface::CarryServicePort;
use super::interface::JoinServicePort;
use super::schema::SourceNumbers;
use super::types::SeedPrefix;
use super::types::{
    CarriedEntry, FileHandoverRecord, FileHandoverWriter, FinalizeState, FrontierRecord,
    IntakeState, PackedSuffix, SuffixEnd, WordSlot,
};
use crate::cross_file::concepts::carry_writer::interface::CarryWriterServicePort;
use crate::cross_file::concepts::joined::schema::CheckedFileId;
use crate::cross_file::concepts::joined::types::{
    BlockCount, BlockKey, DispatchedRequest, FrontierSlotKey, JoinedHandovers, LanguageNotes,
    OwnedCutFrontier,
};
use crate::cross_file::concepts::packing::interface::{
    CarryNumbersServicePort, PackServicePort, PackingServicePort,
};
use crate::cross_file::concepts::packing::types::CarryBlock;
use crate::cross_file::schema::CrossFileCount;
use crate::cross_file::types::{CrossFilePoint, Handovers};
use crate::cross_file::types::{Handover, TransferVocabulary};
use crate::scan::types::AbsentWord;
use std::sync::PoisonError;

use crate::scan::concepts::crossing_origins::types::{CarrySource, CarryTable, CutFrontier};
use crate::scan::types::BindingPlace;

use crate::scan::interface::CrossFileSinkServicePort;
use crate::scan::types::RequestPlace;
use instrumentation::{CountAmount, Instruments, MeasurementCount};
use rustc_hash::FxHashMap;
use ryo_language::author::types::ByteSlice;
use ryo_language::author::types::Bytes;
use ryo_language::author::types::FilePath;
use ryo_language::author::types::SourcePath;
use ryo_language::connection::concepts::language_port::types::LanguageNumber;
use ryo_language::connection::concepts::manifest::types::ManifestText;
use std::fmt::{Debug, Formatter, Result as FmtResult};

use ryo_operators::worker_write::interface::WorkerWriteServicePort;
use ryo_relations::cells::types::FileId;
use ryo_symbols::intern::interface::InternServicePort;
use ryo_symbols::intern::types::Dictionary;
use ryo_symbols::lookup::types::{FrozenDictionary, TextBytes, TextCount, TextId, TextLookup};

use ryo_table::pack_tables::interface::PackTablesServicePort as PackTables;

use ryo_table::table::errors::TableError;

use ryo_table::table::types::{CellWord, Count, FileRenumbering, Half, WordRenumbering};

use ryo_table::worker_tables::interface::WorkerTablesServicePort as Tables;
use std::sync::Arc;

impl<S: Tables, D: InternServicePort>
    From<(&FrozenDictionary, AbsentWord, &[TransferVocabulary<'_>], &D)> for Handover<S>
{
    fn from(
        (prefix, absent, vocabularies, dictionaries): (
            &FrozenDictionary,
            AbsentWord,
            &[TransferVocabulary<'_>],
            &D,
        ),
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
        let prefix_count = WordSlot(u64::from(TextCount::from(&words)));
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
}
impl<S: Tables> Handover<S> {
    /// Release the transfer vocabulary after freezing both suffixes.
    fn seal(&mut self, empty: Dictionary) {
        let frozen_count = WordSlot(u64::from(TextCount::from(&self.prefix)));
        let total_words = WordSlot(u64::from(TextCount::from(&self.words)));
        self.reserved_prefix =
            PackedSuffix::capture_range(&self.words, frozen_count, self.prefix_count);
        self.finalized_suffix =
            PackedSuffix::capture_range(&self.words, self.prefix_count, total_words);
        // Drop per-worker transfer dictionary, reverse path map, and reserved reason map immediately
        // once finalized so idle worker handovers do not retain hash tables until coordinator join.
        self.words = empty;
        self.path_ids = FxHashMap::default();
        self.reserved_reasons = FxHashMap::default();
        self.paths.shrink_to_fit();
        self.records.shrink_to_fit();
        self.finalized = FinalizeState::Finalized;
    }

    /// Interns `path` in this worker's transfer world on first encounter and returns its ordinal.
    fn intern_path(&mut self, path: SourcePath<'_>) -> Result<FileId, TableError> {
        let owned = FilePath::from(path.as_ref().to_owned());
        if let Some(&existing) = self.path_ids.get(&owned) {
            return Ok(existing);
        }
        let id = CheckedFileId::try_from(Count::from(self.paths.len()))?.0;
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

impl<S: Tables, I, P> Drop for FileHandoverWriter<'_, S, I, P> {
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

impl<S: Tables, I: InternServicePort> CarryNumbersServicePort
    for CarryService<SourceNumbers<'_, S, I>, (), ()>
{
    fn file(&mut self, file: CellWord) -> Result<CellWord, TableError> {
        let raw =
            u32::try_from(u64::from(file)).map_err(|_err| TableError::UnboundFile { file })?;
        let src_id = FileId::from(raw);
        if let Some(&cached) = self.instruments.files.get(&src_id) {
            return Ok(cached);
        }
        let idx = usize::try_from(raw).map_err(|_err| TableError::UnboundFile { file })?;
        let Some(&path) = self.instruments.source.paths.get(idx) else {
            return Err(TableError::UnboundFile { file });
        };
        let dst = self.instruments.handover.intern_path(path)?;
        let mapped = CellWord::from(u64::from(u32::from(dst)));
        let _prev = self.instruments.files.insert(src_id, mapped);
        Ok(mapped)
    }

    fn word(&mut self, word: CellWord) -> Result<CellWord, TableError> {
        let raw =
            u32::try_from(u64::from(word)).map_err(|_err| TableError::UnboundWord { word })?;
        let src_id = TextId::from(raw);
        if self.instruments.source.absent == AbsentWord::Known(src_id) {
            return match self.instruments.handover.absent {
                AbsentWord::Known(dst_absent) => {
                    Ok(CellWord::from(u64::from(u32::from(dst_absent))))
                }
                AbsentWord::Missing => Err(TableError::MissingPublicNull),
            };
        }
        if let Some(&cached) = self.instruments.words.get(&src_id) {
            return Ok(cached);
        }
        if u64::from(raw) >= u64::from(TextCount::from(self.instruments.source.symbols)) {
            return Err(TableError::UnboundWord { word });
        }
        let spelling = TextBytes::from(&self.instruments.source.symbols[src_id]);
        let dst_id = self
            .instruments
            .dictionaries
            .intern(&mut self.instruments.handover.words, spelling);
        let mapped = CellWord::from(u64::from(u32::from(dst_id)));
        let _prev = self.instruments.words.insert(src_id, mapped);
        Ok(mapped)
    }
}

impl<P, W> From<(P, W)> for CarryService<P, W, ()> {
    fn from((instruments, dictionaries): (P, W)) -> Self {
        Self {
            instruments,
            dictionaries,
            packing: (),
        }
    }
}
impl<S: Tables, D: InternServicePort, P: PackingServicePort, W: WorkerWriteServicePort<Store = S>>
    CarryWriterServicePort<S>
    for CarryService<&mut CarryService<FileHandoverWriter<'_, S, D, P>, (), ()>, W, ()>
{
    fn carry<'t>(
        self,
        source: CarrySource<'_>,

        file: FileId,
        tables: impl IntoIterator<Item = CarryTable<'t, S::Table>>,
    ) -> Result<(), TableError>
    where
        S::Table: 't,
    {
        let sink = &mut self.instruments.instruments;
        if sink.intake == IntakeState::Finalized {
            return Err(TableError::UnboundFile {
                file: CellWord::from(u64::from(u32::from(file))),
            });
        }
        sink.file = Some(file);
        let home = CellWord::from(u64::from(u32::from(file)));
        let mut mapper = CarryService::from((
            SourceNumbers::try_from((sink.dictionaries, source, &mut *sink.handover))?,
            (),
        ));
        let mut transfer = P::Session::from((sink.packing, self.dictionaries, &mut mapper));
        let iter = tables.into_iter().map(|entry| CarryBlock {
            block: entry.block,
            table: entry.table,
            retained: entry.retained,
        });
        let blocks = &mut sink.blocks;
        let positions = &mut sink.block_positions;
        for packed_block in transfer.carry(home, iter) {
            let item = packed_block?;
            let block = item.block;
            let packed = item.packed;
            if let Some(&pos) = positions.get(&block) {
                if let Some(slot) = blocks.get_mut(usize::from(pos)) {
                    *slot = CarriedEntry { block, packed };
                }
            } else {
                let pos = Count::from(blocks.len());
                blocks.push(CarriedEntry { block, packed });
                let _prev = positions.insert(block, pos);
            }
        }
        Ok(())
    }
}
impl<S: Tables, I: Instruments, D: InternServicePort<Instruments = I>, P: PackingServicePort>
    CrossFileSinkServicePort<S, I> for CarryService<FileHandoverWriter<'_, S, D, P>, (), ()>
{
    type Writer<'a, W>
        = CarryService<&'a mut Self, W, ()>
    where
        Self: 'a,
        W: WorkerWriteServicePort<Store = S> + 'a;
    fn frontier(
        &mut self,
        file: FileId,
        binding: BindingPlace,
        request: RequestPlace,
        part: CutFrontier<'_>,
    ) {
        if self.instruments.intake == IntakeState::Finalized {
            return;
        }
        if self.instruments.last_dispatched_request != Some(request) {
            self.instruments
                .handover
                .dispatched_requests
                .push(DispatchedRequest { file, request });
            self.instruments.last_dispatched_request = Some(request);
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
        self.instruments.file = Some(file);
        self.instruments.frontiers.push(FrontierRecord {
            file,
            binding,
            request,
            part: owned,
        });
    }

    fn notes(&mut self, file: FileId, language: LanguageNumber, notes: Bytes) {
        if self.instruments.intake == IntakeState::Finalized {
            return;
        }
        self.instruments.file = Some(file);
        self.instruments.notes = Some(LanguageNotes {
            language,
            bytes: notes,
        });
    }

    fn manifest(&mut self, file: FileId, text: ManifestText) {
        if self.instruments.intake == IntakeState::Finalized {
            return;
        }
        self.instruments.file = Some(file);
        self.instruments.manifest = Some(text);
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
        let bytes: &[u8] = ByteSlice::from(&self.bytes).into();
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
pub(super) struct CarryService<I, D, P> {
    /// Creates coordinator dictionaries using the worker kit.
    dictionaries: D,
    /// Selected packer.
    packing: P,
    /// Measuring adapter for `cross_file.receive` and `cross_file.carry.join`.
    instruments: I,
}

impl<I: Instruments, D: InternServicePort<Instruments = I>, P: PackingServicePort>
    CarryService<I, D, P>
{
    /// Constructs a carry service instrumented with `instruments`.
    pub(super) const fn new(instruments: I, dictionaries: D, packing: P) -> Self {
        Self {
            dictionaries,
            packing,
            instruments,
        }
    }
}

impl<I: Instruments, D: InternServicePort<Instruments = I>, P: PackingServicePort>
    CarryServicePort<D> for CarryService<I, D, P>
{
    type Join<'a, S>
        = CarryService<&'a Self, &'a mut S, ()>
    where
        S: Tables + 'a,
        Self: 'a;
    fn file<'a, S>(
        &'a self,
        handover: &'a mut Handover<S>,
    ) -> impl CrossFileSinkServicePort<S, I> + AsRef<IntakeState> + 'a
    where
        S: Tables,
    {
        let intake = match handover.finalized {
            FinalizeState::Open => IntakeState::Open,
            FinalizeState::Finalized => IntakeState::Finalized,
        };
        CarryService::from((
            FileHandoverWriter {
                handover,
                dictionaries: &self.dictionaries,
                packing: &self.packing,
                intake,
                file: None,
                blocks: Vec::new(),
                block_positions: FxHashMap::default(),
                frontiers: Vec::new(),
                notes: None,
                manifest: None,
                last_dispatched_request: None,
            },
            (),
        ))
    }
    fn finalize_handover<S>(&self, handover: &mut Handover<S>)
    where
        S: Tables,
    {
        let start = self.instruments.enter(CrossFilePoint::Receive.into());
        if handover.finalized == FinalizeState::Open {
            handover.seal(self.dictionaries.layer(&FrozenDictionary::default()));
        }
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
}
impl<I: Instruments, D: InternServicePort<Instruments = I>, P: PackingServicePort, S: Tables>
    CarryService<&CarryService<I, D, P>, &mut S, ()>
{
    /// Interns all distinct suffix words and paths across every worker handover in deterministic
    /// sorted order so subsequent per-worker consumption needs only read-only canonical lookups.
    fn intern_canonical_vocabulary(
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
                .instruments
                .dictionaries
                .intern(&mut joined.words, TextBytes::from(word_bytes));
        }
        for path in distinct_paths {
            let _id = joined.intern_path(SourcePath::from(path))?;
        }
        Ok(())
    }

    /// Builds one worker's canonical word and file renumbering tables into reusable scratch vectors.
    fn fill_worker_maps(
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
            let TextLookup::Found(dst) = self
                .instruments
                .dictionaries
                .find(&joined.words, word_bytes)
            else {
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

    /// Seeds the joined dictionary with the shared program prefix and reserved vocabulary slots.
    fn seed_joined_words(&self, handed: &[Handover<S>], base_prefix: SeedPrefix<'_>) -> Dictionary
    where
        S: Tables,
    {
        match handed.first() {
            Some(first) => {
                let mut words = self.instruments.dictionaries.seeded(&first.prefix);
                for reserved_bytes in first.reserved_prefix.iter() {
                    let _id = self
                        .instruments
                        .dictionaries
                        .reserve(&mut words, reserved_bytes);
                }
                words
            }
            None => match base_prefix {
                SeedPrefix::Program(prefix) => self.instruments.dictionaries.seeded(prefix),
                SeedPrefix::Empty => self
                    .instruments
                    .dictionaries
                    .seeded(&FrozenDictionary::default()),
            },
        }
    }

    /// Consumes worker handovers one at a time, dropping each worker's suffix, paths, and packed
    /// blocks immediately as its records are renumbered and folded into `joined`.
    fn consume_renumbered_handovers(
        self,
        handed: Handovers<S>,
        joined: &mut JoinedHandovers<S>,
    ) -> Result<BlockCount, TableError>
    where
        S: Tables,
    {
        let shared_rejected = Arc::new(OwnedCutFrontier::SyntaxRejected);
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
                    let renumbered = self.dictionaries.renumber(entry.packed, f_renum, w_renum);
                    let key = BlockKey {
                        file: rec.file,
                        block: entry.block,
                    };
                    joined.extend([(key, renumbered)]);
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
                            joined.extend([(key, Arc::clone(&shared_rejected))]);
                        }
                        other @ (OwnedCutFrontier::Rows { .. }
                        | OwnedCutFrontier::Empty { .. }
                        | OwnedCutFrontier::Refused(_)) => joined.extend([(key, Arc::new(other))]),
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
}
impl<I: Instruments, D: InternServicePort<Instruments = I>, P: PackingServicePort, S: Tables>
    JoinServicePort<S> for CarryService<&CarryService<I, D, P>, &mut S, ()>
{
    fn join_handovers(
        self,
        mut handed: Handovers<S>,
        base_prefix: SeedPrefix<'_>,
    ) -> Result<JoinedHandovers<S>, TableError> {
        let kit = &self.instruments.instruments;
        let start = kit.enter(CrossFilePoint::CarryJoin.into());
        for handover in &mut handed.0 {
            if handover.finalized == FinalizeState::Open {
                handover.seal(
                    self.instruments
                        .dictionaries
                        .layer(&FrozenDictionary::default()),
                );
            }
        }

        let mut joined =
            JoinedHandovers::with_words(self.seed_joined_words(&handed.0, base_prefix));

        if let Err(err) = self.intern_canonical_vocabulary(&handed.0, &mut joined) {
            kit.leave(start, &[]);
            return Err(err);
        }

        let joined_blocks = match self.consume_renumbered_handovers(handed, &mut joined) {
            Ok(blocks) => blocks,
            Err(err) => {
                kit.leave(start, &[]);
                return Err(err);
            }
        };
        kit.leave(
            start,
            &[MeasurementCount {
                name: CrossFileCount::RowsIn.into(),
                value: CountAmount::from(joined_blocks.0),
            }],
        );
        Ok(joined)
    }
}

impl<S> Debug for Handover<S>
where
    S: Tables,
{
    fn fmt(&self, f: &mut Formatter<'_>) -> FmtResult {
        f.debug_struct(stringify!(Handover))
            .field(stringify!(records), &self.records.len())
            .field(stringify!(paths), &self.paths.len())
            .field(stringify!(finalized), &self.finalized)
            .finish_non_exhaustive()
    }
}

impl<S, I, P> Debug for FileHandoverWriter<'_, S, I, P>
where
    S: Tables,
{
    fn fmt(&self, f: &mut Formatter<'_>) -> FmtResult {
        f.debug_struct(stringify!(FileHandoverWriter))
            .field(stringify!(file), &self.file)
            .field(stringify!(blocks), &self.blocks.len())
            .field(stringify!(frontiers), &self.frontiers.len())
            .finish_non_exhaustive()
    }
}

impl<S: Tables, D, P> AsRef<IntakeState> for CarryService<FileHandoverWriter<'_, S, D, P>, (), ()> {
    fn as_ref(&self) -> &IntakeState {
        &self.instruments.intake
    }
}

impl<S: Tables> JoinedHandovers<S> {
    /// Interns `path` in the coordinator's joined file numbering and returns its ordinal.
    ///
    /// # Errors
    ///
    /// Returns [`TableError::TooManyRows`] when the distinct path count exceeds `u32::MAX`.
    fn intern_path(&mut self, path: SourcePath<'_>) -> Result<FileId, TableError> {
        let owned = FilePath::from(path.as_ref().to_owned());
        if let Some(&existing) = self.path_ids.get(&owned) {
            return Ok(existing);
        }
        let id = CheckedFileId::try_from(Count::from(self.paths.len()))?.0;
        self.paths.push(owned.clone());
        let _prev = self.path_ids.insert(owned, id);
        Ok(id)
    }
    /// Pre-reserves `blocks`, `frontiers`, and multi-worker `dispatched_requests` capacities before
    /// coordinator handover renumbering.
    fn reserve_for_join(&mut self, blocks: Count, frontiers: Count, dispatched: Count) {
        self.blocks
            .get_mut()
            .unwrap_or_else(PoisonError::into_inner)
            .reserve(usize::from(blocks));
        self.frontiers
            .get_mut()
            .unwrap_or_else(PoisonError::into_inner)
            .reserve(usize::from(frontiers));
        if usize::from(dispatched) > 0_usize {
            self.dispatched_requests.reserve(usize::from(dispatched));
        }
    }
}
