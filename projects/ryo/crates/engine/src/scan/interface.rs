//! Primary per-file scanning contract and its directly named handle traits.
use super::types::FileAnswers;
use super::types::OpenCounters;
use super::types::ScanResult;
use super::types::{JobRules, RequestPlace, ScanFile, ScanInputs};
use crate::host_tables::interface::HostTablesServicePort;
use crate::project_tables::interface::ProjectTablesServicePort;
use crate::scan::types::BindingPlace;
use crate::scan::types::CutFrontier;
#[cfg(test)]
use crate::scan::types::OpenedLanguages;
use crate::scan::types::{CarrySource, CarryTable};
use instrumentation::Instruments;
use ryo_language::author::types::Bytes;
use ryo_language::connection::concepts::file_project::interface::FileProjectServicePort as FileProject;
use ryo_language::connection::concepts::language_port::types::LanguageNumber;
use ryo_language::connection::concepts::manifest::types::ManifestText;
use ryo_language::connection::concepts::source_words::interface::SourceWordsServicePort;
use ryo_operators::worker_write::interface::WorkerWriteServicePort;
use ryo_relations::cells::types::FileId;
use ryo_table::table::errors::TableError;
use ryo_table::tables::types::WorkerShare;
use ryo_table::worker_tables::interface::WorkerTablesServicePort as Tables;

/// Scans one file version so a request's rules run over each file once and hand answers up once.
pub trait ScanServicePort: ScanWorkersServicePort + Send + Sync {
    /// Bind the per-job policies and worker state before accepting a file.
    type Session<'a, 's, O, X>: From<(
            &'a Self,
            &'a [Self::Project],
            &'a O,
            &'a mut X,
            &'a mut Self::Scratch<'s>,
        )> + ScanSessionServicePort<<Self::Store as Tables>::Answers>
    where
        Self: 's,
        's: 'a,
        O: FileProject + 'a,
        X: CrossFileSinkServicePort<Self::Store, Self::Instruments> + 'a,
        Self::Project: 'a;
    /// Measurement policy selected when composing the scan.
    fn instruments(&self) -> &Self::Instruments;
}

/// A single scan with its previously bound worker state and sinks.
pub trait ScanSessionServicePort<A> {
    /// Scan one file and append outcomes in enabled-binding order.
    fn scan(self, file: ScanFile<'_>, findings: &mut FileAnswers<A>) -> ScanResult;
}

/// Worker setup handle of the scan: owner preparation once per call, worker open once per worker.
pub trait ScanWorkersServicePort {
    /// Instruments retained on dictionaries and trees throughout the scan.
    type Instruments: Instruments;
    /// Worker table store fixed by the injected factory.
    type Store: Tables;
    /// Host table provider fixed by the composing edge.
    type Host: HostTablesServicePort;
    /// Project table provider fixed by the composing edge.
    type Project: ProjectTablesServicePort<Self::Instruments>;
    /// Shared immutable call preparation read by every worker.
    type Shared<'p>: Sync;
    /// Per-worker scratch state retained across file visits.
    type Scratch<'s>: WorkerStateServicePort
    where
        Self: 's;

    /// Binds host tables, per-language source-word classifiers (plus unclaimed fallback), and
    /// prepares shared screens once per compatible load and target.
    type Preparation<'a, 'p, W>: From<(&'a Self, &'p [Self::Host], &'p [W], &'p W)>
        + ScanPreparationServicePort<'p, Shared = Self::Shared<'p>>
    where
        Self: 'a,
        Self::Host: 'p,
        W: SourceWordsServicePort + 'p;

    /// Opens one worker's scratch from shared preparation, taking its pool share and job rules.
    fn open<'s, 'p>(
        &'s self,
        shared: &'s Self::Shared<'p>,
        share: WorkerShare,
        rules: JobRules<'s>,
    ) -> Self::Scratch<'s>
    where
        'p: 's;
}

/// Lifecycle handle for a worker's scan scratch state.
pub trait WorkerStateServicePort {
    /// Inspect the open groups only in unit tests, failing if the core is still on loan.
    #[cfg(test)]
    fn opened_languages(&self) -> OpenedLanguages;

    /// Returns preparation counters observed once after worker open.
    fn open_counters(&self) -> OpenCounters;

    /// Releases this worker's state on the thread that opened it.
    fn close(self);
}

/// Receives packed cross-file contributions, cut frontiers, project notes, and manifests.
pub trait CrossFileSinkServicePort<S: Tables, I: Instruments> {
    /// Binds the file worker's write capability for the duration of the transfer.
    type Writer<'a, W>: From<(&'a mut Self, W)> + CarryWriterServicePort<S>
    where
        Self: 'a,
        W: WorkerWriteServicePort<Store = S> + 'a;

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

/// Owners supply host tables only when binding a fresh preparation.
pub trait ScanPreparationServicePort<'p> {
    /// Work shared by every worker in this request.
    type Shared;
    /// Bind admitted programs and prepare the shared screens.
    fn share(self, inputs: ScanInputs<'p>) -> Self::Shared;
}

/// Consume the current file's packing loan exactly once.
pub trait CarryWriterServicePort<S: Tables> {
    /// Publish blocks in order until the first error.
    /// # Errors
    /// Returns the first numbering or packing failure.
    fn carry<'t>(
        self,
        source: CarrySource<'_>,
        file: FileId,
        tables: impl IntoIterator<Item = CarryTable<'t, S::Table>>,
    ) -> Result<(), TableError>
    where
        S::Table: 't;
}
