//! Worker-to-destination handover transfer (`Handover`, `FileHandoverWriter`, `WorkerTransfer`),
//! `CrossFileSinkServicePort`, shard `receive` finalization, and deterministic file-order handover joining.
use super::interface::{CarryServicePort, JoinServicePort};
use super::schema::SourceNumbers;
use super::types::{DistinctVocabulary, IntakeState, SeedPrefix, SeededHandover, TransferSeed};
use crate::answers::types::AbsentWord;
use crate::cross_file::concepts::joined::schema::CheckedFileId;
use crate::cross_file::concepts::joined::types::{
    BlockCount, BlockKey, FrontierSlotKey, JoinedHandovers,
};
use crate::cross_file::concepts::packing::interface::{
    CarryNumbersServicePort, PackServicePort, PackingServicePort,
};
use crate::cross_file::concepts::packing::types::CarryBlock;
use crate::cross_file::schema::CrossFileCount;
use crate::cross_file::types::{
    CarriedEntry, CrossFilePoint, DispatchedRequest, FileHandoverRecord, FinalizeState,
    FrontierRecord, Handover, Handovers, LanguageNotes, OwnedCutFrontier, PackedSuffix,
    TransferVocabulary, WordSlot,
};
use crate::scan::interface::{CarryWriterServicePort, CrossFileSinkServicePort};
use crate::scan::types::{
    BindingPlace, CarriedBlock, CarrySource, CarryTable, CutFrontier, RequestPlace,
};
use core::marker::PhantomData;
use instrumentation::{CountAmount, Instruments, MeasurementCount};
use rustc_hash::FxHashMap;
use ryo_language::author::types::{Bytes, FilePath};
use ryo_language::connection::concepts::language_port::types::LanguageNumber;
use ryo_language::connection::concepts::manifest::types::ManifestText;
use ryo_operators::worker_write::interface::WorkerWriteServicePort;
use ryo_relations::cells::types::FileId;
use ryo_symbols::intern::interface::InternServicePort;
use ryo_symbols::intern::types::Dictionary;
use ryo_symbols::lookup::types::{FrozenDictionary, TextBytes, TextCount, TextId, TextLookup};
use ryo_table::table::errors::TableError;
use ryo_table::table::types::{CellWord, Count, FileRenumbering, Half, WordRenumbering};
use ryo_table::worker_tables::interface::WorkerTablesServicePort as Tables;
use std::collections::hash_map::Entry;
use std::fmt::{Debug, Formatter, Result as FmtResult};
use std::sync::Arc;

mod handover;

/// Coordinator session joining and renumbering worker handovers into a destination store.
pub(super) struct CarryJoinWriter<'a, Owner, S> {
    /// Owning carry service.
    owner: &'a Owner,
    /// Coordinator worker table store.
    store: &'a mut S,
}

impl<'a, Owner, S> CarryJoinWriter<'a, Owner, S> {
    /// Constructs a handover join writer borrowing `owner` and `store`.
    pub(super) const fn with(owner: &'a Owner, store: &'a mut S) -> Self {
        Self { owner, store }
    }
}

/// Worker handover file intake recording carried blocks, frontiers, notes, and manifests.
pub(super) struct FileHandoverWriter<'a, S, Owner, D>
where
    S: Tables,
    D: InternServicePort,
    Owner: CarryServicePort<D>,
{
    /// Packing policy borrowed from the owning carry service.
    packing: &'a Owner::Packing,
    /// Owning carry policy supplying transfer numbering.
    owner: &'a Owner,
    /// Measurement adapter borrowed from the owning carry service.
    instruments: &'a D::Instruments,
    /// Owning worker handover.
    handover: &'a mut Handover<S>,
    /// Whether the owning handover was open when this intake was created.
    intake: IntakeState,
    /// File identifier recorded by the first sink call on this file.
    file: Option<FileId>,
    /// Packed blocks published during `carry`, in publication order.
    blocks: Vec<CarriedEntry<S::Packed>>,
    /// Map from `CarriedBlock` to position in `blocks` to replace or reuse cleanly.
    block_positions: FxHashMap<CarriedBlock, Count>,
    /// Cut frontiers recorded for this file.
    frontiers: Vec<FrontierRecord>,
    /// Per-file project notes recorded for this file.
    notes: Option<LanguageNotes>,
    /// Manifest text recorded for this file.
    manifest: Option<ManifestText>,
    /// Most recent `RequestPlace` recorded in `handover.dispatched_requests` for this file.
    last_dispatched_request: Option<RequestPlace>,
    /// Dictionary policy marker matching [`CarryServicePort<D>`].
    _dict: PhantomData<fn() -> D>,
}

impl<'a, S, Owner, D> FileHandoverWriter<'a, S, Owner, D>
where
    S: Tables,
    D: InternServicePort,
    Owner: CarryServicePort<D>,
{
    /// Opens a handover file intake bound to `packing`, `owner`, `instruments`, and `handover`.
    pub(super) fn new<I>(
        packing: &'a Owner::Packing,
        owner: &'a Owner,
        instruments: &'a I,
        handover: &'a mut Handover<S>,
    ) -> Self
    where
        I: Instruments,
        D: InternServicePort<Instruments = I>,
    {
        let intake = match handover.finalized {
            FinalizeState::Open => IntakeState::Open,
            FinalizeState::Finalized => IntakeState::Finalized,
        };
        Self {
            packing,
            owner,
            instruments,
            handover,
            intake,
            file: None,
            blocks: Vec::new(),
            block_positions: FxHashMap::default(),
            frontiers: Vec::new(),
            notes: None,
            manifest: None,
            last_dispatched_request: None,
            _dict: PhantomData,
        }
    }
}

/// Borrowed carry writer bound to one handover file sink and a worker write session.
pub(super) struct HandoverCarryWriter<'a, Sink, W> {
    /// Target file handover intake.
    sink: &'a mut Sink,
    /// Worker table writer used to inspect carried tables.
    writer: W,
}

impl<'a, Sink, W> HandoverCarryWriter<'a, Sink, W> {
    /// Binds a file handover sink and worker table writer for block carryover.
    pub(super) const fn with(sink: &'a mut Sink, writer: W) -> Self {
        Self { sink, writer }
    }
}

/// Translates scan-local file and symbol identifiers into transfer-world slots for packing.
pub(super) struct CarryNumbersWriter<'a, Owner, S: Tables> {
    /// Owning carry policy supplying symbol interning.
    owner: &'a Owner,
    /// Validated per-source tables and handover state.
    state: SourceNumbers<'a, S>,
}

impl<'a, Owner, S: Tables> CarryNumbersWriter<'a, Owner, S> {
    /// Constructs a carry number translator for `owner` and pre-validated `state`.
    pub(super) const fn with(owner: &'a Owner, state: SourceNumbers<'a, S>) -> Self {
        Self { owner, state }
    }
}

impl<'a, Owner, S> From<(&'a Owner, &'a mut S)> for CarryJoinWriter<'a, Owner, S> {
    fn from((owner, store): (&'a Owner, &'a mut S)) -> Self {
        Self::with(owner, store)
    }
}

impl<'a, S, Owner, D> From<(&'a Owner, &'a mut Handover<S>)> for FileHandoverWriter<'a, S, Owner, D>
where
    S: Tables,
    D: InternServicePort,
    Owner: CarryServicePort<D>,
{
    fn from((owner, handover): (&'a Owner, &'a mut Handover<S>)) -> Self {
        Self::new(owner.packing(), owner, owner.instruments(), handover)
    }
}

impl<'a, Sink, W> From<(&'a mut Sink, W)> for HandoverCarryWriter<'a, Sink, W> {
    fn from((sink, writer): (&'a mut Sink, W)) -> Self {
        Self::with(sink, writer)
    }
}

impl<'a, Owner, S: Tables>
    From<(
        &'a Owner,
        CarrySource<'a>,
        &'a mut Handover<S>,
        FxHashMap<FileId, CellWord>,
        FxHashMap<TextId, CellWord>,
    )> for CarryNumbersWriter<'a, Owner, S>
{
    fn from(
        (owner, source, handover, files, words): (
            &'a Owner,
            CarrySource<'a>,
            &'a mut Handover<S>,
            FxHashMap<FileId, CellWord>,
            FxHashMap<TextId, CellWord>,
        ),
    ) -> Self {
        Self::with(
            owner,
            SourceNumbers {
                source,
                handover,
                files,
                words,
            },
        )
    }
}

impl<S, Owner, D> Drop for FileHandoverWriter<'_, S, Owner, D>
where
    S: Tables,
    D: InternServicePort,
    Owner: CarryServicePort<D>,
{
    fn drop(&mut self) {
        let has_data = !self.blocks.is_empty()
            || !self.frontiers.is_empty()
            || self.notes.is_some()
            || self.manifest.is_some();
        if self.intake != IntakeState::Finalized
            && has_data
            && let Some(file) = self.file
        {
            self.handover.records.push(FileHandoverRecord {
                file,
                blocks: std::mem::take(&mut self.blocks).into_boxed_slice(),
                frontiers: std::mem::take(&mut self.frontiers).into_boxed_slice(),
                notes: self.notes.take(),
                manifest: self.manifest.take(),
            });
        }
    }
}

impl<I: Instruments, D: InternServicePort<Instruments = I>, P: PackingServicePort, S: Tables>
    CarryNumbersServicePort for CarryNumbersWriter<'_, CarryService<I, D, P>, S>
{
    fn file(&mut self, file: CellWord) -> Result<CellWord, TableError> {
        let raw =
            u32::try_from(u64::from(file)).map_err(|_err| TableError::UnboundFile { file })?;
        let src_id = FileId::from(raw);
        if let Some(&cached) = self.state.files.get(&src_id) {
            return Ok(cached);
        }
        let idx = usize::try_from(raw).map_err(|_err| TableError::UnboundFile { file })?;
        let Some(&path) = self.state.source.paths.get(idx) else {
            return Err(TableError::UnboundFile { file });
        };
        let dst = handover::intern_handover_path(self.state.handover, path)?;
        let mapped = CellWord::from(u64::from(u32::from(dst)));
        let _prev = self.state.files.insert(src_id, mapped);
        Ok(mapped)
    }

    fn word(&mut self, word: CellWord) -> Result<CellWord, TableError> {
        let raw =
            u32::try_from(u64::from(word)).map_err(|_err| TableError::UnboundWord { word })?;
        let src_id = TextId::from(raw);
        if self.state.source.absent == AbsentWord::Known(src_id) {
            return match self.state.handover.absent {
                AbsentWord::Known(dst_absent) => {
                    Ok(CellWord::from(u64::from(u32::from(dst_absent))))
                }
                AbsentWord::Missing => Err(TableError::MissingPublicNull),
            };
        }
        if let Some(&cached) = self.state.words.get(&src_id) {
            return Ok(cached);
        }
        if u64::from(raw) >= u64::from(TextCount::from(self.state.source.symbols)) {
            return Err(TableError::UnboundWord { word });
        }
        let spelling = TextBytes::from(&self.state.source.symbols[src_id]);
        let dst_id = self
            .owner
            .dictionaries
            .intern(&mut self.state.handover.words, spelling);
        let mapped = CellWord::from(u64::from(u32::from(dst_id)));
        let _prev = self.state.words.insert(src_id, mapped);
        Ok(mapped)
    }
}

impl<I: Instruments, D: InternServicePort<Instruments = I>, P> CarryService<I, D, P> {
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
        let DistinctVocabulary { words, paths } = handover::collect_distinct_vocabulary(handed);
        for word_bytes in words {
            let _id = self.dictionaries.intern(&mut joined.words, word_bytes);
        }
        for path in paths {
            let owned = FilePath::from(path.as_ref().to_owned());
            if let Entry::Vacant(entry) = joined.path_ids.entry(owned) {
                let id = CheckedFileId::try_from(Count::from(joined.paths.len()))?.0;
                joined.paths.push(entry.key().clone());
                let _stored = entry.insert(id);
            }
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
        wmap.reserve(
            prefix_usize.saturating_add(usize::from(handover::suffix_len(
                &handover.finalized_suffix,
            ))),
        );
        for slot in 0_u64..prefix {
            let raw = u32::try_from(slot).map_err(|_err| TableError::TooManyRows)?;
            wmap.push(Half::from(raw));
        }
        for (offset, word_bytes) in handover::suffix_iter(&handover.finalized_suffix).enumerate() {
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

    /// Seeds the joined dictionary with the shared program prefix and reserved vocabulary slots.
    fn seed_joined_words<S>(
        &self,
        handed: &[Handover<S>],
        base_prefix: SeedPrefix<'_>,
    ) -> Dictionary
    where
        S: Tables,
    {
        match handed.first() {
            Some(first) => {
                let mut words = self.dictionaries.seeded(&first.prefix);
                for reserved_bytes in handover::suffix_iter(&first.reserved_prefix) {
                    let _id = self.dictionaries.reserve(&mut words, reserved_bytes);
                }
                words
            }
            None => match base_prefix {
                SeedPrefix::Program(prefix) => self.dictionaries.seeded(prefix),
                SeedPrefix::Empty => self.dictionaries.seeded(&FrozenDictionary::default()),
            },
        }
    }
}

impl<D, Owner, S, W> CarryWriterServicePort<S>
    for HandoverCarryWriter<'_, FileHandoverWriter<'_, S, Owner, D>, W>
where
    D: InternServicePort,
    Owner: CarryServicePort<D>,
    S: Tables,
    W: WorkerWriteServicePort<Store = S>,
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
        let sink = self.sink;
        if sink.intake == IntakeState::Finalized {
            return Err(TableError::UnboundFile {
                file: CellWord::from(u64::from(u32::from(file))),
            });
        }
        sink.file = Some(file);
        let home = CellWord::from(u64::from(u32::from(file)));
        let SourceNumbers {
            source,
            handover,
            files,
            words,
        } = SourceNumbers::try_from((source, &mut *sink.handover))?;
        let mut mapper =
            Owner::Numbers::<'_, S>::from((sink.owner, source, handover, files, words));
        let mut transfer = <Owner::Packing as PackingServicePort>::Session::<'_, W, _>::from((
            sink.packing,
            self.writer,
            &mut mapper,
        ));
        let iter = tables.into_iter().map(|entry| CarryBlock {
            block: entry.block,
            table: entry.table,
            retained: entry.retained,
        });
        let blocks = &mut sink.blocks;
        let positions = &mut sink.block_positions;
        for packed_block in PackServicePort::carry(&mut transfer, home, iter) {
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

impl<D, Owner, S> CrossFileSinkServicePort<S, D::Instruments>
    for FileHandoverWriter<'_, S, Owner, D>
where
    D: InternServicePort,
    Owner: CarryServicePort<D>,
    S: Tables,
{
    type Writer<'a, W>
        = HandoverCarryWriter<'a, Self, W>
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

impl<S: Tables, D: InternServicePort> From<(TransferSeed<'_>, &[TransferVocabulary<'_>], &D)>
    for SeededHandover<S>
{
    fn from(
        (TransferSeed(prefix, absent), vocabularies, dictionaries): (
            TransferSeed<'_>,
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
        Self(Handover {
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
        })
    }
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
    type Packing = P;
    fn packing(&self) -> &Self::Packing {
        &self.packing
    }
    fn dictionaries(&self) -> &D {
        &self.dictionaries
    }
    fn instruments(&self) -> &I {
        &self.instruments
    }
    type Numbers<'a, S>
        = CarryNumbersWriter<'a, Self, S>
    where
        S: Tables + 'a,
        Self: 'a;
    type Join<'a, S>
        = CarryJoinWriter<'a, Self, S>
    where
        S: Tables + 'a,
        Self: 'a;
    type File<'a, S>
        = FileHandoverWriter<'a, S, Self, D>
    where
        S: Tables + 'a,
        Self: 'a;
    fn file<'a, S>(&'a self, handover: &'a mut Handover<S>) -> Self::File<'a, S>
    where
        S: Tables,
    {
        Self::File::from((self, handover))
    }
    fn finalize_handover<S>(&self, handover: &mut Handover<S>)
    where
        S: Tables,
    {
        let start = self.instruments.enter(CrossFilePoint::Receive.into());
        if handover.finalized == FinalizeState::Open {
            handover::seal_handover(
                handover,
                self.dictionaries.layer(&FrozenDictionary::default()),
            );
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

/// Aggregated block, frontier, and dispatch counts across worker handovers.
struct HandoverTotals(Count, Count, Count);

/// Counts total packed blocks, valid frontiers, and dispatched request entries across worker handovers.
fn count_handover_totals<S>(handed: &Handovers<S>) -> HandoverTotals
where
    S: Tables,
{
    let (mut blocks, mut frontiers, mut dispatched) = (0_usize, 0_usize, 0_usize);
    for handover in &handed.0 {
        dispatched += handover.dispatched_requests.len();
        for rec in &handover.records {
            blocks += rec.blocks.len();
            let non_empty = |fr: &FrontierRecord| !matches!(&fr.part, OwnedCutFrontier::Empty { partial } if partial.is_empty());
            frontiers += rec.frontiers.iter().filter(|fr| non_empty(fr)).count();
        }
    }
    HandoverTotals(
        Count::from(blocks),
        Count::from(frontiers),
        Count::from(dispatched),
    )
}

impl<I: Instruments, D: InternServicePort<Instruments = I>, P: PackingServicePort, S: Tables>
    JoinServicePort<S> for CarryJoinWriter<'_, CarryService<I, D, P>, S>
{
    fn join_handovers(
        self,
        mut handed: Handovers<S>,
        base_prefix: SeedPrefix<'_>,
    ) -> Result<JoinedHandovers<S>, TableError> {
        let kit = &self.owner.instruments;
        let start = kit.enter(CrossFilePoint::CarryJoin.into());
        for handover in &mut handed.0 {
            if handover.finalized == FinalizeState::Open {
                handover::seal_handover(
                    handover,
                    self.owner.dictionaries.layer(&FrozenDictionary::default()),
                );
            }
        }

        let mut joined =
            JoinedHandovers::with_words(self.owner.seed_joined_words(&handed.0, base_prefix));
        if let Err(err) = self
            .owner
            .intern_canonical_vocabulary(&handed.0, &mut joined)
        {
            kit.leave(start, &[]);
            return Err(err);
        }
        let (shared_rejected, HandoverTotals(blocks_total, frontiers_total, dispatched_total)) = (
            Arc::new(OwnedCutFrontier::SyntaxRejected),
            count_handover_totals(&handed),
        );
        joined.blocks.reserve(usize::from(blocks_total));
        joined.frontiers.reserve(usize::from(frontiers_total));
        if handed.0.len() > 1_usize {
            joined
                .dispatched_requests
                .reserve(usize::from(dispatched_total));
        }
        let (mut wmap, mut fmap, mut joined_blocks) = (Vec::new(), Vec::new(), BlockCount(0_u64));
        for handover in handed.0 {
            if let Err(err) = self
                .owner
                .fill_worker_maps(&handover, &joined, &mut wmap, &mut fmap)
            {
                kit.leave(start, &[]);
                return Err(err);
            }
            let Handover {
                records,
                dispatched_requests,
                ..
            } = handover;
            if joined.dispatched_requests.is_empty() {
                joined.dispatched_requests = dispatched_requests;
            } else {
                joined.dispatched_requests.extend(dispatched_requests);
            }
            let (f_renum, w_renum) = (FileRenumbering(&fmap), WordRenumbering(&wmap));
            for rec in records {
                for entry in rec.blocks {
                    let renumbered = self.store.renumber(entry.packed, f_renum, w_renum);
                    joined.extend([(
                        BlockKey {
                            file: rec.file,
                            block: entry.block,
                        },
                        renumbered,
                    )]);
                    joined_blocks = BlockCount(joined_blocks.0.saturating_add(1_u64));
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
        let count = MeasurementCount {
            name: CrossFileCount::RowsIn.into(),
            value: CountAmount::from(joined_blocks.0),
        };
        kit.leave(start, &[count]);
        Ok(joined)
    }
}

impl<S, Owner, D> Debug for FileHandoverWriter<'_, S, Owner, D>
where
    S: Tables,
    D: InternServicePort,
    Owner: CarryServicePort<D>,
{
    fn fmt(&self, f: &mut Formatter<'_>) -> FmtResult {
        let kit = core::any::type_name_of_val(self.instruments);
        f.debug_struct(stringify!(FileHandoverWriter))
            .field(stringify!(file), &self.file)
            .field(stringify!(blocks), &self.blocks.len())
            .field(stringify!(frontiers), &self.frontiers.len())
            .field(stringify!(instruments), &kit)
            .finish_non_exhaustive()
    }
}

impl<S, Owner, D> AsRef<IntakeState> for FileHandoverWriter<'_, S, Owner, D>
where
    S: Tables,
    D: InternServicePort,
    Owner: CarryServicePort<D>,
{
    fn as_ref(&self) -> &IntakeState {
        &self.intake
    }
}
