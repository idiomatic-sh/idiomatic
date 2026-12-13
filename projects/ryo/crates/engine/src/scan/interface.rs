//! Primary per-file scanning contract and its directly named handle traits.

use super::concepts::crossing_origins::interface::ProjectTables;
use super::concepts::crossing_origins::types::{CarrySource, CarryTable, CutFrontier};
use super::concepts::file_lend::types::WorkerFile;
use super::concepts::file_relations::interface::HostTables;
use super::concepts::outcomes::types::{BindingPlace, FileAnswers, OpenCounters, ScanResult};
use super::types::{JobRules, RequestPlace, ScanFile, ScanInputs};
use ryo_language::{Bytes, FileProject, LanguageNumber, ManifestText, TypedReader};
use ryo_operators::FileBuffers;
use ryo_relations::FileId;
use ryo_table::{TableError, Tables, WorkerShare};
use ryo_tree::Locate;

/// Scans one file version so a request's rules run over each file once and hand answers up once.
pub trait Scan: ScanWorkers + Send + Sync {
    /// Scans one file, appending outcomes in enabled-binding order and sending cut frontiers.
    fn scan<'s, X, O>(
        &'s self,
        file: ScanFile<'_, Self::Project, O>,
        scratch: &mut Self::Scratch<'s>,
        findings: &mut FileAnswers<Self::Store>,
        cross_file: &mut X,
    ) -> ScanResult
    where
        X: CrossFileSink<Self::Store, Self::Instruments>,
        O: FileProject;

    /// Drives one claimed file through the worker's retained `TypedReader`.
    fn visit_file<O, R>(&self, file: ScanWorkerFile<'_, '_, Self, O>, reader: &mut R) -> ScanResult
    where
        O: FileProject,
        R: TypedReader<Instruments = Self::Instruments>;
}

/// Worker setup handle of the scan: owner preparation once per call, worker open once per worker.
pub trait ScanWorkers {
    /// Instruments retained on dictionaries and trees throughout the scan.
    type Instruments: instrumentation::Instruments;
    /// Concrete mutable placement cache retained on each worker.
    type Locate: Locate + Clone + Send + Sync;
    /// Worker table store fixed by the injected factory.
    type Store: Tables;
    /// Host table provider fixed by the composing edge.
    type Host: HostTables;
    /// Project table provider fixed by the composing edge.
    type Project: ProjectTables<Self::Instruments>;
    /// Shared immutable call preparation read by every worker.
    type Shared<'p>: Sync
    where
        Self::Host: 'p;
    /// Per-worker scratch state retained across file visits.
    type Scratch<'s>: WorkerState
    where
        Self: 's;

    /// Binds admitted rules and prepares shared screens once per compatible load and target.
    fn share<'p>(&self, inputs: ScanInputs<'p, Self::Host, Self::Instruments>) -> Self::Shared<'p>
    where
        Self::Host: 'p;

    /// Opens one worker's scratch from shared preparation, taking its pool share and job rules.
    fn open<'s, 'p>(
        &'s self,
        shared: &'s Self::Shared<'p>,
        share: WorkerShare,
        rules: JobRules<'s>,
    ) -> Self::Scratch<'s>
    where
        Self::Host: 'p;
}

/// Lifecycle handle for a worker's scan scratch state.
pub trait WorkerState {
    /// Returns preparation counters observed once after worker open.
    fn open_counters(&self) -> OpenCounters;

    /// Releases this worker's state on the thread that opened it.
    fn close(self);
}

/// Receives packed cross-file contributions, cut frontiers, project notes, and manifests.
pub trait CrossFileSink<S: Tables, I: instrumentation::Instruments> {
    /// Consumes one source's lazy crossing tables in order, packing each completed block.
    ///
    /// # Errors
    ///
    /// Returns a [`TableError`] if packing or transferring a block fails.
    fn carry<'t>(
        &mut self,
        source: CarrySource<'_, I>,
        buffers: &mut FileBuffers<S>,
        file: FileId,
        tables: impl IntoIterator<Item = CarryTable<'t, S::Table>>,
    ) -> Result<(), TableError>
    where
        S::Table: 't;

    /// Records one cut rule's frontier for this file and request.
    fn frontier(
        &mut self,
        file: FileId,
        binding: BindingPlace,
        request: RequestPlace,
        part: CutFrontier<'_>,
    );

    /// Records per-file project notes written by `language`.
    fn notes(&mut self, file: FileId, language: LanguageNumber, notes: Bytes);

    /// Records a manifest file's text when requested.
    fn manifest(&mut self, file: FileId, text: ManifestText);
}

/// File lent to a scan with its worker's associated types.
type ScanWorkerFile<'a, 's, C, O> = WorkerFile<
    'a,
    's,
    <C as ScanWorkers>::Store,
    <C as ScanWorkers>::Locate,
    <C as ScanWorkers>::Host,
    <C as ScanWorkers>::Project,
    O,
    <C as ScanWorkers>::Instruments,
>;
