//! Closed project population key construction, caching, provider collection and row staging.
use super::types::ActivePopulation;
use super::types::CacheEntry;
use super::types::ClosedCollectRequest;
use super::types::DigestState;
use super::types::DigestTag;
use super::types::InventoryInputs;
use super::types::ObservationFreshness;
use super::types::ObservedBatch;
use super::types::ProjectRowCollector;
use super::types::ProjectedRows;
use super::types::RawWord;
use super::types::ReceiptCheck;
use super::types::RowWidth;
use super::types::StagedPartial;
use super::types::StagedRowSpan;
use super::types::ValidatedProject;
use crate::cross_file::concepts::joined::types::JoinedHandovers;
use crate::cross_file::concepts::population::types::CachedPopulation;
use crate::cross_file::concepts::population::types::ClosedPopulationKey;
use crate::cross_file::concepts::population::types::CollectedPopulation;
use crate::cross_file::concepts::population::types::InventoryInputsDigest;
use crate::cross_file::concepts::population::types::OwnedAuthority;
use crate::cross_file::concepts::project_collect::interface::CollectSessionServicePort;
use crate::cross_file::concepts::project_collect::interface::ProjectCollectServicePort;
use crate::cross_file::concepts::project_writing::interface::ProjectTablesWriterServicePort;
use crate::cross_file::concepts::project_writing::interface::ProjectWritingServicePort;
use crate::cross_file::constants::CLOSED_POPULATION_LIMIT;
use crate::cross_file::constants::MSG_RECEIPT_DIFFERS;
use crate::cross_file::schema::CrossFileCount;
use crate::cross_file::types::ClosedPopulations;
use crate::cross_file::types::CrossFilePoint;
use crate::cross_file::types::ProjectAuthority;
use crate::cross_file::types::ProjectInputs;
use crate::cross_file::types::ProjectRoot;
use crate::cross_file::types::RequestFile;
use crate::missing::interface::MissingServicePort;
use crate::scan::errors::FileRefusal;
use crate::scan::errors::PartialCause;
use crate::scan::errors::ProjectRefusal;
use instrumentation::CountAmount;
use instrumentation::Instruments;
use instrumentation::MeasurementCount;
use rustc_hash::FxHashMap;
use ryo_language::author::concepts::symbol_table::types::Symbols;
use ryo_language::author::types::ByteSlice;
use ryo_language::author::types::EntryObservation;
use ryo_language::author::types::FilePath;
use ryo_language::author::types::ObservedEntries;
use ryo_language::author::types::ProjectEntries;
use ryo_language::author::types::Repository;
use ryo_language::connection::concepts::file_project::interface::FileProjectServicePort as FileProject;
use ryo_language::connection::concepts::language_port::errors::LanguageError;
use ryo_language::connection::concepts::language_port::interface::LanguagePortServicePort as LanguagePort;
use ryo_language::connection::concepts::language_port::types::FileNote;
use ryo_language::connection::concepts::language_port::types::ProjectAnswer;
use ryo_language::connection::concepts::language_port::types::ProjectToRead;
use ryo_language::connection::concepts::manifest::types::ManifestFile;
use ryo_language::connection::concepts::manifest::types::Refused;
use ryo_language::connection::concepts::project_rows::types::Delivery;
use ryo_language::connection::concepts::project_rows::types::ProjectFileRows;
use ryo_relations::catalog::types::Relation;
use ryo_relations::cells::types::FileId;
use ryo_relations::form::interface::FormServicePort;
use ryo_relations::form::schema::{EncodedEntry, TypedEntry};
use ryo_relations::row_writer::types::Missing;
use ryo_relations::row_writer::types::PartialReport;
use ryo_relations::row_writer::types::ReportScope;
use ryo_relations::row_writer::types::ReportText;
use ryo_relations::rows::interface::RowsServicePort as Rows;
use ryo_symbols::intern::interface::InternServicePort;
use ryo_symbols::lookup::types::FrozenDictionary;
use ryo_table::table::types::CellWord;
#[cfg(test)]
use ryo_table::table::types::Count;
use ryo_table::worker_tables::interface::WorkerTablesServicePort as Tables;
use std::fmt::{Debug, Formatter, Result as FmtResult};
use std::ops::Deref;
use std::sync::Arc;
impl Default for DigestState {
    /// Starts a new deterministic 128-bit digest state.
    fn default() -> Self {
        Self([0xCBF2_9CE4_8422_2325_u64, 0x8422_2325_CBF2_9CE4_u64])
    }
}
impl DigestState {
    /// Mixes one domain-tagged byte slice with length-prefixing into the digest state.
    fn mix(&mut self, tag: DigestTag, bytes: ByteSlice<'_>) {
        const P0: u64 = 0x9E37_79B9_7F4A_7C15_u64;
        const P1: u64 = 0xBF58_476D_1CE4_E5B9_u64;
        let tag_u64 = match tag {
            DigestTag::InventoryPath => 1_u64,
            DigestTag::Read => 2_u64,
            DigestTag::NoteLanguage => 3_u64,
            DigestTag::NoteBytes => 4_u64,
            DigestTag::NoteAbsent => 5_u64,
            DigestTag::ManifestText => 6_u64,
            DigestTag::ManifestAbsent => 7_u64,
            DigestTag::UnreadPath => 8_u64,
            DigestTag::UnreadReason => 9_u64,
            DigestTag::AbsentPath => 10_u64,
            DigestTag::MissingSlot => 11_u64,
        };
        let raw: &[u8] = bytes.into();
        let len = u64::try_from(raw.len()).unwrap_or(u64::MAX);
        self.0[0] = (self.0[0] ^ tag_u64).wrapping_mul(P0) ^ len;
        self.0[1] = self.0[1].rotate_left(13_u32).wrapping_add(tag_u64) ^ len.wrapping_mul(P1);
        let (chunks, remainder) = raw.as_chunks::<8_usize>();
        for chunk in chunks {
            let word = u64::from_le_bytes(*chunk);
            self.0[0] = (self.0[0].rotate_left(13_u32) ^ word).wrapping_mul(P0);
            self.0[1] = (self.0[1].rotate_left(17_u32) ^ word).wrapping_mul(P1);
        }
        for &byte in remainder {
            self.0[0] = (self.0[0] ^ u64::from(byte)).wrapping_mul(P0);
            self.0[1] = (self.0[1].rotate_left(7_u32) ^ u64::from(byte)).wrapping_mul(P1);
        }
    }
}

impl<S: Tables> From<(&ProjectInputs<'_>, &[RequestFile<'_>], &JoinedHandovers<S>)>
    for InventoryInputsDigest
{
    fn from(
        (inputs, inventory_files, joined): (
            &ProjectInputs<'_>,
            &[RequestFile<'_>],
            &JoinedHandovers<S>,
        ),
    ) -> Self {
        let mut state = DigestState::default();
        for (idx, inv_path) in inputs.inventory.iter().enumerate() {
            state.mix(
                DigestTag::InventoryPath,
                ByteSlice::from(inv_path.as_ref().as_bytes()),
            );
            match inventory_files.get(idx) {
                Some(RequestFile::Read { file, .. } | RequestFile::OnDisk { file, .. }) => {
                    state.mix(DigestTag::Read, ByteSlice::default());
                    if let Some(entry) = joined.notes.get(file) {
                        let lang_bytes = u32::from(entry.language).to_le_bytes();
                        state.mix(DigestTag::NoteLanguage, ByteSlice::from(&lang_bytes[..]));
                        state.mix(DigestTag::NoteBytes, ByteSlice::from(&entry.bytes));
                    } else {
                        state.mix(DigestTag::NoteAbsent, ByteSlice::default());
                    }
                    if let Some(text) = joined.manifests.get(file) {
                        state.mix(
                            DigestTag::ManifestText,
                            ByteSlice::from(text.as_ref().as_bytes()),
                        );
                    } else {
                        state.mix(DigestTag::ManifestAbsent, ByteSlice::default());
                    }
                }
                Some(RequestFile::Unread { refused, .. }) => {
                    state.mix(
                        DigestTag::UnreadPath,
                        ByteSlice::from(refused.path.as_ref().as_bytes()),
                    );
                    state.mix(
                        DigestTag::UnreadReason,
                        ByteSlice::from(refused.reason.as_ref().as_bytes()),
                    );
                }
                Some(RequestFile::Absent { path, .. }) => {
                    state.mix(
                        DigestTag::AbsentPath,
                        ByteSlice::from(path.as_ref().as_bytes()),
                    );
                }
                None => {
                    state.mix(DigestTag::MissingSlot, ByteSlice::default());
                }
            }
        }
        InventoryInputsDigest(state.0)
    }
}

impl ProjectRowCollector {
    /// Append a row and its range in the shared word buffer.
    #[inline]
    fn words(&mut self, relation: Relation, words: &[CellWord]) {
        self.words
            .extend(words.iter().map(|&word| RawWord(u64::from(word))));
        self.rows.push(StagedRowSpan {
            relation,
            width: RowWidth(words.len()),
        });
    }

    /// Retain a partial with its originating file, if supplied.
    fn report(
        &mut self,
        relation: Relation,
        scope: ReportScope,
        report: ReportText<'_>,
        missing: Missing,
    ) {
        self.partials.push(StagedPartial {
            relation,
            file: match scope {
                ReportScope::Project => None,
                ReportScope::File(file) => Some(file),
            },
            cause: PartialCause::from(<&str>::from(report).to_owned()),
            missing,
        });
    }
}

/// Expands `Rows<Row>` for every catalog relation using `RelationsItem`.
macro_rules! impl_collector_rows {
    ( $( $group:ident { $( $item:ident $module:ident $row:ident $column:ident ; )* } )* ) => {
        $( $(

impl<P:FormServicePort> Rows<::ryo_relations::catalog::schema::$row> for ProjectedRows<&P>{
 fn write(&mut self,row: ::ryo_relations::catalog::schema::$row){self.append(TypedEntry::$item(row));}
 fn partial(&mut self,report:ReportText<'_>,missing:Missing){self.append(TypedEntry::Partial{relation:Relation::$item,scope:ReportScope::Project,report,missing});}
 fn partial_at(&mut self,file:FileId,report:ReportText<'_>,missing:Missing){self.append(TypedEntry::Partial{relation:Relation::$item,scope:ReportScope::File(file),report,missing});}
}
)* )*
impl<P:FormServicePort> ProjectedRows<&P>{
 fn append(&mut self,row:TypedEntry<'_>){
 for encoded in self.0.project_rows([row]){
 match encoded{
 $( $(EncodedEntry::$item(words)=>self.1.words(Relation::$item,words.as_ref()),)* )*
 EncodedEntry::Partial(rel,PartialReport::Project(text,missing))=>self.1.report(rel,ReportScope::Project,text,missing),
 EncodedEntry::Partial(rel,PartialReport::File(file,text,missing))=>self.1.report(rel,ReportScope::File(file),text,missing),
 }
 }
 }
}
    };
}

ryo_relations::each_relation!(impl_collector_rows);

impl From<(&ObservedEntries, &[EntryObservation])> for ReceiptCheck {
    fn from((observed, receipt): (&ObservedEntries, &[EntryObservation])) -> Self {
        if observed.as_ref() == receipt {
            ReceiptCheck::Matches
        } else {
            ReceiptCheck::Mismatched
        }
    }
}
impl From<&ProjectInputs<'_>> for Repository {
    fn from(inputs: &ProjectInputs<'_>) -> Self {
        match inputs.authority {
            ProjectAuthority::Given => Repository::Given,
            ProjectAuthority::Disk(_) => Repository::Disk,
        }
    }
}
impl<P: FileProject + ?Sized> From<(&P, &[EntryObservation])> for ObservationFreshness {
    fn from((observe, observed): (&P, &[EntryObservation])) -> Self {
        if observed.is_empty() {
            return ObservationFreshness::Fresh;
        }
        let paths: Vec<FilePath> = observed.iter().map(|item| item.path.clone()).collect();
        if observe.entries(&paths).as_ref() == observed {
            ObservationFreshness::Fresh
        } else {
            ObservationFreshness::Stale
        }
    }
}
impl<S: Tables> From<&ClosedCollectRequest<'_, S>> for ClosedPopulationKey {
    fn from(req: &ClosedCollectRequest<'_, S>) -> Self {
        let inputs = req.inputs;
        let wanted = req.wanted;
        let mut sorted_wanted = wanted.to_vec();
        sorted_wanted.sort_unstable();
        sorted_wanted.dedup();
        ClosedPopulationKey {
            root: inputs.root.clone(),
            authority: OwnedAuthority::from(inputs.authority),
            root_check: inputs.root_check.clone(),
            scope: inputs.scope.clone(),
            given_inventory: inputs.given_inventory.clone(),
            inventory: inputs.inventory.to_vec(),
            wanted: sorted_wanted,
            inputs_digest: InventoryInputsDigest::from((inputs, req.inventory_files, req.joined)),
        }
    }
}
impl<K> ClosedPopulations<K>
where
    K: Send + Sync + 'static,
{
    /// Evicts any cached entry matching `key` (for example, after a failed freshness check).
    fn remove(&mut self, key: &ClosedPopulationKey) {
        if let Some(pos) = self.entries.iter().position(|entry| &entry.key == key) {
            let _removed = self.entries.remove(pos);
        }
    }
    /// Returns the number of retained closed collections.
    #[cfg(test)]
    pub(crate) fn len(&self) -> Count {
        Count::from(self.entries.len())
    }
}

/// Reusable selection or a collection bound to one store and observer.
pub(super) struct ProjectCollectService<P, B> {
    /// Collection policy.
    policy: P,
    /// Selected instrumentation or a borrowing session.
    binding: B,
}
impl<P, B> From<(P, B)> for ProjectCollectService<P, B> {
    fn from((policy, binding): (P, B)) -> Self {
        Self { policy, binding }
    }
}
/// Collaborators selected for every closed collection.
pub(super) struct CollectPolicy<L, M, D, W, P> {
    /// Project reader.
    language: L,
    /// Missing contribution diagnostics.
    missing: M,
    /// Dictionary operations.
    dictionaries: D,
    /// Per-relation output builders.
    writers: W,
    /// Row projection.
    projector: P,
}
impl<L, M, I, D, W, P, Lang> ProjectCollectService<CollectPolicy<L, M, D, W, P>, I>
where
    L: Deref<Target = Lang> + Send + Sync,
    Lang: LanguagePort<Instruments = I>,
    M: MissingServicePort,
    D: InternServicePort<Instruments = I>,
    W: ProjectWritingServicePort<Kit = I>,
    P: FormServicePort + Send + Sync,
    I: Instruments,
{
    /// Select the dependencies once for all collection sessions.
    pub(super) fn new(
        language: L,
        missing: M,
        instruments: I,
        dictionaries: D,
        writers: W,
        projector: P,
    ) -> Self {
        Self {
            policy: CollectPolicy {
                language,
                missing,
                dictionaries,
                writers,
                projector,
            },
            binding: instruments,
        }
    }
    /// Consume the provider batch only after checking its observation receipt.
    fn collect_validated(
        &self,
        result: Result<ProjectAnswer, LanguageError>,
        observed: &ObservedEntries,
        rows: ProjectFileRows,
    ) -> Result<ValidatedProject, ProjectRefusal> {
        let answer = result.map_err(|error| ProjectRefusal::from(error.to_string()))?;
        if ReceiptCheck::from((observed, answer.observed_entries.as_slice()))
            == ReceiptCheck::Mismatched
        {
            return Err(ProjectRefusal::from(MSG_RECEIPT_DIFFERS.to_owned()));
        }
        let collect_start = self
            .observer()
            .enter(CrossFilePoint::PopulationCollect.into());
        let collector = ProjectRowCollector::from((&self.policy.projector, rows));
        self.observer().leave(collect_start, &[]);
        Ok(ValidatedProject { answer, collector })
    }
}
impl<L, M, I, D, W, P, Lang> ProjectCollectServicePort
    for ProjectCollectService<CollectPolicy<L, M, D, W, P>, I>
where
    L: Deref<Target = Lang> + Send + Sync,
    Lang: LanguagePort<Instruments = I>,
    M: MissingServicePort,
    D: InternServicePort<Instruments = I>,
    W: ProjectWritingServicePort<Kit = I>,
    P: FormServicePort + Send + Sync,
    I: Instruments,
{
    type Kit = I;
    fn observer(&self) -> &Self::Kit {
        &self.binding
    }
    type Session<'a, S: Tables + 'a, O: FileProject + 'a>
        = ProjectCollectService<&'a Self, (&'a mut S, &'a O)>
    where
        Self: 'a;
}
impl<L, M, I, D, W, P, Lang, S: Tables, O: FileProject>
    ProjectCollectService<&ProjectCollectService<CollectPolicy<L, M, D, W, P>, I>, (&mut S, &O)>
where
    L: Deref<Target = Lang> + Send + Sync,
    Lang: LanguagePort<Instruments = I>,
    M: MissingServicePort,
    D: InternServicePort<Instruments = I>,
    W: ProjectWritingServicePort<Kit = I>,
    P: FormServicePort + Send + Sync,
    I: Instruments,
{
    /// Collects per-file notes, manifests, and missing-file refusals for a closed project read.
    fn collect_inventory_inputs(&self, req: &ClosedCollectRequest<'_, S>) -> InventoryInputs
where {
        let files_start = ProjectCollectServicePort::observer(self.policy)
            .enter(CrossFilePoint::PopulationFiles.into());
        let mut notes = Vec::with_capacity(req.inputs.inventory.len());
        let mut manifests = Vec::new();
        let mut extra_refused = Vec::new();
        for (idx, inv_path) in req.inputs.inventory.iter().enumerate() {
            match req.inventory_files.get(idx) {
                Some(RequestFile::Read { file, .. } | RequestFile::OnDisk { file, .. }) => {
                    if let Some(entry) = req.joined.notes.get(file) {
                        notes.push(FileNote::Written {
                            language: entry.language,
                            notes: entry.bytes.clone(),
                        });
                    } else {
                        notes.push(FileNote::Unwritten);
                    }
                    if let Some(text) = req.joined.manifests.get(file) {
                        manifests.push(ManifestFile {
                            path: inv_path.clone(),
                            text: text.clone(),
                        });
                    }
                }
                Some(RequestFile::Unread { refused, .. }) => {
                    notes.push(FileNote::Unwritten);
                    extra_refused.push(refused.clone());
                }
                Some(RequestFile::Absent { .. }) | None => {
                    notes.push(FileNote::Unwritten);
                    let reason = self
                        .policy
                        .policy
                        .missing
                        .missing_contribution(req.inputs.root, inv_path);
                    extra_refused.push(Refused {
                        path: inv_path.clone(),
                        reason,
                    });
                }
            }
        }
        ProjectCollectServicePort::observer(self.policy).leave(
            files_start,
            &[MeasurementCount {
                name: CrossFileCount::RowsOut.into(),
                value: CountAmount::from(
                    u64::try_from(req.inputs.inventory.len()).unwrap_or(u64::MAX),
                ),
            }],
        );
        InventoryInputs {
            notes,
            manifests,
            extra_refused,
        }
    }

    /// Probes candidate entries and observes their live entry states for one closed collection pass.
    fn probe_and_observe_entries(
        &self,
        req: &ClosedCollectRequest<'_, S>,
        inv_inputs: &InventoryInputs,
        wanted: &[Relation],
    ) -> ObservedEntries {
        let entries_start = ProjectCollectServicePort::observer(self.policy)
            .enter(CrossFilePoint::PopulationEntries.into());
        let probe = ProjectToRead {
            root: req.inputs.root,
            repository: Repository::from(req.inputs),
            search_scope: req.inputs.scope,
            given_inventory: req.inputs.given_inventory,
            observed_entries: &ObservedEntries::default(),
            manifests: &inv_inputs.manifests,
            files: req.inputs.inventory,
            notes: &inv_inputs.notes,
            wanted,
        };
        let mut entries = self.policy.policy.language.project_entries(&probe);
        ProjectCollectServicePort::observer(self.policy).leave(
            entries_start,
            &[MeasurementCount {
                name: CrossFileCount::RowsOut.into(),
                value: CountAmount::from(u64::try_from(entries.0.len()).unwrap_or(u64::MAX)),
            }],
        );

        let observe_start = ProjectCollectServicePort::observer(self.policy)
            .enter(CrossFilePoint::PopulationObserve.into());
        let observed = ObservedBatch::from((self.binding.1, &mut entries)).0;
        ProjectCollectServicePort::observer(self.policy).leave(observe_start, &[]);
        observed
    }

    /// Executes one closed project collection pass over the full inventory.
    fn collect_closed_once(
        self,
        req: &ClosedCollectRequest<'_, S>,
        wanted: &[Relation],
    ) -> Result<CollectedPopulation<S::Packed>, FileRefusal> {
        if let ProjectRoot::Refused(msg) = &req.inputs.root_check {
            return Err(FileRefusal::Project(ProjectRefusal::from(
                msg.as_ref().to_owned(),
            )));
        }

        let inv_inputs = self.collect_inventory_inputs(req);
        let observed = self.probe_and_observe_entries(req, &inv_inputs, wanted);

        let numbers_start = ProjectCollectServicePort::observer(self.policy)
            .enter(CrossFilePoint::PopulationNumbers.into());

        let mut writers = W::Tables::<'_, S>::from((
            &self.policy.policy.writers,
            (&mut *self.binding.0, FxHashMap::default()),
        ));
        ProjectTablesWriterServicePort::open(&mut writers, wanted);
        ProjectCollectServicePort::observer(self.policy).leave(
            numbers_start,
            &[MeasurementCount {
                name: CrossFileCount::RowsOut.into(),
                value: CountAmount::from(
                    u64::try_from(req.inputs.inventory.len()).unwrap_or(u64::MAX),
                ),
            }],
        );

        let provider_start = ProjectCollectServicePort::observer(self.policy)
            .enter(CrossFilePoint::PopulationProvider.into());
        let read_req = ProjectToRead {
            root: req.inputs.root,
            repository: Repository::from(req.inputs),
            search_scope: req.inputs.scope,
            given_inventory: req.inputs.given_inventory,
            observed_entries: &observed,
            manifests: &inv_inputs.manifests,
            files: req.inputs.inventory,
            notes: &inv_inputs.notes,
            wanted,
        };
        let mut symbols = Symbols::default();
        let mut rows = ProjectFileRows::default();
        let answer_res = self
            .policy
            .policy
            .language
            .project(&read_req, &mut symbols, &mut rows);
        // Drop cloned notes and manifests immediately after provider resolution finishes so
        // they never coexist with writer draining and table packing.
        let InventoryInputs {
            notes: inv_notes,
            manifests: inv_manifests,
            extra_refused,
        } = inv_inputs;
        drop(inv_notes);
        drop(inv_manifests);
        let collected = self.policy.collect_validated(answer_res, &observed, rows);
        ProjectCollectServicePort::observer(self.policy).leave(provider_start, &[]);
        let ValidatedProject { answer, collector } = match collected {
            Ok(value) => value,
            Err(reason) => {
                writers.release(wanted);
                return Err(FileRefusal::Project(reason));
            }
        };

        let mut all_paths = req.inputs.inventory.to_vec();
        all_paths.extend(answer.unlisted);

        let mut words = self
            .policy
            .policy
            .dictionaries
            .layer(&FrozenDictionary::default());
        let mut partials = Vec::new();
        if let Err(err) =
            writers.drain_into_writers(collector, &symbols, &all_paths, &mut words, &mut partials)
        {
            writers.release(wanted);
            return Err(err);
        }
        drop(symbols);

        let packed_tables = ProjectTablesWriterServicePort::pack_relations(writers, wanted)?;

        let mut refused: Vec<Refused> = answer
            .refused
            .into_iter()
            .map(|item| Refused {
                path: item.path,
                reason: item.reason,
            })
            .collect();
        refused.extend(extra_refused);

        Ok(CollectedPopulation {
            tables: packed_tables,
            words: self.policy.policy.dictionaries.freeze(words),
            paths: all_paths,
            partials,
            refused,
            consulted: answer.consulted,
            observed: observed.as_ref().to_vec(),
        })
    }
}

impl<L, M, I, D, W, P, Lang, S: Tables, O: FileProject> CollectSessionServicePort<S>
    for ProjectCollectService<&ProjectCollectService<CollectPolicy<L, M, D, W, P>, I>, (&mut S, &O)>
where
    L: Deref<Target = Lang> + Send + Sync,
    Lang: LanguagePort<Instruments = I>,
    M: MissingServicePort,
    D: InternServicePort<Instruments = I>,
    W: ProjectWritingServicePort<Kit = I>,
    P: FormServicePort + Send + Sync,
    I: Instruments,
{
    fn ensure_closed_population(
        self,
        req: &ClosedCollectRequest<'_, S>,
        retained: &mut ClosedPopulations<S::Packed>,
    ) -> Result<ActivePopulation<S::Packed>, FileRefusal> {
        let key = ClosedPopulationKey::from(req);
        if let Some(cached) = CacheEntry::from((&*retained, &key)).0 {
            if ObservationFreshness::from((self.binding.1, cached.observed.as_slice()))
                == ObservationFreshness::Fresh
            {
                if let Some(promoted) = CacheEntry::from((&mut *retained, &key)).0 {
                    return Ok(ActivePopulation(Arc::clone(promoted)));
                }
            } else {
                retained.remove(&key);
            }
        }
        let collected = Arc::new(self.collect_closed_once(req, &key.wanted)?);
        retained.extend([(key, Arc::clone(&collected))]);
        Ok(ActivePopulation(collected))
    }
}

impl<P: FormServicePort> From<(&P, ProjectFileRows)> for ProjectRowCollector {
    fn from((projector, mut rows): (&P, ProjectFileRows)) -> Self {
        let mut collector = ProjectedRows(projector, ProjectRowCollector::default());
        let _delivery = Delivery::from((&mut rows, &mut collector));
        collector.1
    }
}

impl<P: FileProject + ?Sized> From<(&P, &mut ProjectEntries)> for ObservedBatch {
    fn from((observe, entries): (&P, &mut ProjectEntries)) -> Self {
        entries.0.sort_unstable();
        entries.0.dedup();
        Self(if entries.0.is_empty() {
            ObservedEntries::default()
        } else {
            observe.entries(&entries.0)
        })
    }
}

impl<'a, K: Send + Sync + 'static> From<(&'a ClosedPopulations<K>, &ClosedPopulationKey)>
    for CacheEntry<'a, K>
{
    fn from((cache, key): (&'a ClosedPopulations<K>, &ClosedPopulationKey)) -> Self {
        Self(
            cache
                .entries
                .iter()
                .find(|entry| &entry.key == key)
                .map(|entry| &entry.population),
        )
    }
}
impl<'a, K: Send + Sync + 'static> From<(&'a mut ClosedPopulations<K>, &ClosedPopulationKey)>
    for CacheEntry<'a, K>
{
    fn from((cache, key): (&'a mut ClosedPopulations<K>, &ClosedPopulationKey)) -> Self {
        let Some(pos) = cache.entries.iter().position(|entry| &entry.key == key) else {
            return Self(None);
        };
        if let Some(tail) = cache.entries.get_mut(pos..) {
            tail.rotate_left(1);
        }
        Self(cache.entries.last().map(|entry| &entry.population))
    }
}
impl<K: Send + Sync + 'static> Extend<(ClosedPopulationKey, Arc<CollectedPopulation<K>>)>
    for ClosedPopulations<K>
{
    fn extend<T>(&mut self, iter: T)
    where
        T: IntoIterator<Item = (ClosedPopulationKey, Arc<CollectedPopulation<K>>)>,
    {
        for (key, population) in iter {
            self.remove(&key);
            self.entries.push(CachedPopulation { key, population });
            while self.entries.len() > CLOSED_POPULATION_LIMIT {
                let _evicted = self.entries.remove(0);
            }
        }
    }
}

impl<S: Tables> Debug for ClosedCollectRequest<'_, S> {
    fn fmt(&self, f: &mut Formatter<'_>) -> FmtResult {
        f.debug_struct(stringify!(ClosedCollectRequest))
            .field(stringify!(wanted), &self.wanted)
            .finish_non_exhaustive()
    }
}
