//! `ScanService` wiring, `WholeFileOpeners`, `HostTables`, `ProjectTables`, `RecordingSink`, and scan helpers.

use crate::fake_store::{CrossingCounter, FakeStore, FakeStores, FakeTable, NoCount};
use crate::program_builder::{BuilderEnv, bind_service};
use crate::screen_fixture::{RecordedScreenEnv, screen_service};
use crate::subject::{
    BindingLayout, BindingPlace, CarrySource, CarryTable, CrossFileSink, CutFrontier, FileLanguage,
    FileRefusal, HostTables, ProjectFileRead, ProjectTables, RequestPlace, RuleAnswer, ScanBinding,
    ScanEnv, ScanResult, ScanService, ScreeningPassEnv, ScreeningPassService, WholeFileOpeners,
    WholeFileWorker, WitnessAvailability, WorkerFile,
};
use crate::walk_fixture::DemoWalk;
use instrumentation::{Instruments, Off};
use ryo_language::{
    Bytes, Dictionary, FileProject, LanguageNumber, ManifestText, NoteRequest, NumberedWalk,
    Relation, SourcePath, TableFill, TypedReader,
};
use ryo_operators::{
    CompareService, FileBuffers, HostedNumber, KernelsService, RuleOrdinal, RunService,
    StopsService,
};
use ryo_plan::BindingSlice;
use ryo_programs::BindService;
use ryo_relations::{CatalogService, FileId, TermsService};
use ryo_table::{Count, RowCount, Shape, StoredRead as _, TableError, Tables};
use ryo_tree::LocateService;
use std::sync::Arc;

type EngineRun = RunService<KernelsService<CompareService<Off>, Off>, StopsService<Off>, Off>;

/// Static host-table double returning no extra caller-hosted tables.
#[derive(Clone, Copy, Default)]
pub(crate) struct DemoHost;

impl HostTables for DemoHost {
    fn shapes(&self) -> &[Shape] {
        &[]
    }
    fn fill<W>(
        &self,
        _relation: HostedNumber,
        _words: &mut Dictionary,
        _fill: &mut W,
    ) -> Result<(), FileRefusal>
    where
        W: TableFill,
    {
        Ok(())
    }
}

/// Static `ProjectTables` double for file-local and split scans.
#[derive(Clone, Copy, Default)]
pub(crate) struct DemoProjectTables;

impl ProjectTables for DemoProjectTables {
    fn reads_in_visit(&self) -> NoteRequest {
        NoteRequest::Unwanted
    }
    fn witness<W>(
        &self,
        _relation: Relation,
        _path: SourcePath<'_>,
        _file: FileId,
        _words: &mut Dictionary,
        _fill: &mut W,
    ) -> WitnessAvailability
    where
        W: TableFill,
    {
        WitnessAvailability::Unavailable
    }
    fn file_tables<W>(
        &self,
        _file: FileId,
        _path: SourcePath<'_>,
        _observe: &dyn FileProject,
        _notes: &Bytes,
        _language: FileLanguage,
        _relations: &[Relation],
        _words: &mut Dictionary,
        _fills: &mut [W],
    ) -> Result<ProjectFileRead, FileRefusal>
    where
        W: TableFill,
    {
        Ok(ProjectFileRead::default())
    }
}

/// Generic worker holding an un-erased `TypedReader` opened once from `NumberedWalk`.
struct TypedDemoWorker<'s, R, I, C>
where
    I: Instruments + Clone + 'static,
    C: CrossingCounter + 'static,
{
    scan: &'s ScanService<DemoScanEnv<I, C>>,
    reader: R,
}

impl<R, I, C> WholeFileWorker<FakeStore<C>, LocateService<Off>, DemoHost, DemoProjectTables>
    for TypedDemoWorker<'_, R, I, C>
where
    R: TypedReader,
    I: Instruments + Clone + 'static,
    C: CrossingCounter + 'static,
{
    fn scan(
        &mut self,
        file: WorkerFile<'_, '_, FakeStore<C>, LocateService<Off>, DemoHost, DemoProjectTables>,
    ) -> ScanResult {
        file.visit_with(self.scan, &mut self.reader)
    }
}

/// Erased worker handle returned by `DemoOpeners::open`, keeping one `TypedReader` per worker.
pub(crate) struct DemoWorker<'s, C = NoCount>(
    Box<dyn WholeFileWorker<FakeStore<C>, LocateService<Off>, DemoHost, DemoProjectTables> + 's>,
)
where
    C: CrossingCounter + 'static;

impl<C> WholeFileWorker<FakeStore<C>, LocateService<Off>, DemoHost, DemoProjectTables>
    for DemoWorker<'_, C>
where
    C: CrossingCounter + 'static,
{
    fn scan(
        &mut self,
        file: WorkerFile<'_, '_, FakeStore<C>, LocateService<Off>, DemoHost, DemoProjectTables>,
    ) -> ScanResult {
        self.0.scan(file)
    }
}

/// `WholeFileOpeners` spawning `DemoWorker` instances over `NumberedWalk<DemoWalk>`.
pub(crate) struct DemoOpeners {
    walk: Arc<NumberedWalk<DemoWalk, Off>>,
}

impl DemoOpeners {
    /// Creates a `DemoOpeners` backed by `DemoWalk`.
    pub(crate) fn new() -> Self {
        Self {
            walk: Arc::new(NumberedWalk::new(DemoWalk, Off).expect("demo walk links")),
        }
    }
}

impl<I, C>
    WholeFileOpeners<
        FakeStore<C>,
        LocateService<Off>,
        DemoHost,
        DemoProjectTables,
        ScanService<DemoScanEnv<I, C>>,
    > for DemoOpeners
where
    I: Instruments + Clone + 'static,
    C: CrossingCounter + 'static,
{
    type Worker<'s> = DemoWorker<'s, C>;

    fn open<'s>(
        &'s self,
        _language: LanguageNumber,
        scan: &'s ScanService<DemoScanEnv<I, C>>,
    ) -> Self::Worker<'s> {
        DemoWorker(Box::new(TypedDemoWorker {
            scan,
            reader: self.walk.open_typed(),
        }))
    }
}

/// Concrete `ScreeningPassEnv` wired to `ScreenService` and `I`.
pub(crate) struct DemoPassEnv<I>(std::marker::PhantomData<I>);

impl<I> ScreeningPassEnv for DemoPassEnv<I>
where
    I: Instruments + Clone + 'static,
{
    type Screen = crate::subject::ScreenService<RecordedScreenEnv<I>>;
    type Instruments = I;
}

/// Concrete `ScanEnv` wiring every real `ryo_engine` and kernel service.
pub(crate) struct DemoScanEnv<I, C = NoCount>(std::marker::PhantomData<(I, C)>);

impl<I, C> ScanEnv for DemoScanEnv<I, C>
where
    I: Instruments + Clone + 'static,
    C: CrossingCounter + 'static,
{
    type Host = DemoHost;
    type Project = DemoProjectTables;
    type Stores = FakeStores<C>;
    type Locate = LocateService<Off>;
    type Openers = DemoOpeners;
    type ScreeningPass = ScreeningPassService<DemoPassEnv<I>>;
    type Run = EngineRun;
    type Bind = BindService<BuilderEnv<I>>;
    type PrepareScreens = crate::subject::ScreenService<RecordedScreenEnv<I>>;
    type Catalog = CatalogService;
    type Terms = TermsService;
    type Instruments = I;
}

/// Builds a full real `ScanService` wired to `instruments` and `stores`.
pub(crate) fn scan_service_with<I, C>(
    instruments: I,
    stores: FakeStores<C>,
) -> ScanService<DemoScanEnv<I, C>>
where
    I: Instruments + Clone + 'static,
    C: CrossingCounter + 'static,
{
    let pass = ScreeningPassService::new(screen_service(instruments.clone()), instruments.clone());
    let run = RunService::new(
        KernelsService::new(CompareService::new(Off), Off),
        StopsService::new(Off),
        Off,
    );
    ScanService::new(
        pass,
        run,
        stores,
        bind_service(instruments.clone()),
        screen_service(instruments.clone()),
        LocateService::new(Off),
        CatalogService,
        TermsService,
        DemoOpeners::new(),
        instruments,
    )
}

/// Builds a full real `ScanService` wired to `instruments`.
pub(crate) fn scan_service<I>(instruments: I) -> ScanService<DemoScanEnv<I, NoCount>>
where
    I: Instruments + Clone + 'static,
{
    scan_service_with(instruments, FakeStores::default())
}

/// Builds an ordinary `ScanBinding` for `rule` in load 0.
pub(crate) fn make_scan_binding(rule: u32) -> ScanBinding {
    ScanBinding {
        load: Count::from(0_usize),
        rule: RuleOrdinal::from(rule),
        slice: BindingSlice::Ordinary,
        hosted: Box::new([]),
        layout: BindingLayout::NoneNeeded,
        given: Box::new([]),
    }
}

/// Builds a standard claimed `ScanFile` over available bytes.
#[expect(
    clippy::too_many_arguments,
    reason = "Test helper builds a complete ScanFile without repeating boilerplate across scan tests."
)]
pub(crate) fn make_scan_file<'f>(
    file: FileId,
    path: SourcePath<'f>,
    language: FileLanguage,
    read: crate::subject::FileRead<'f>,
    rules: crate::subject::EnabledRules<'f>,
    observe: &'f dyn FileProject,
    projects: &'f [DemoProjectTables],
    project: crate::subject::ProjectNotes,
    executable: Result<crate::subject::ExecutablePermission, &'f crate::subject::InputReadFailure>,
    root: &'f ryo_language::RootPath,
) -> crate::subject::ScanFile<'f, DemoProjectTables> {
    crate::subject::ScanFile {
        file,
        path,
        language,
        read,
        rules,
        naming: ryo_language::LanguageNaming::Detected,
        observe,
        project_tables: projects,
        project,
        executable,
        root,
    }
}

/// Asserts that `answer` is `RuleAnswer::Rows` with `expected` rows.
pub(crate) fn assert_rows<S>(answer: &RuleAnswer<S>, expected: usize, label: &str)
where
    S: Tables,
    S::Packed: core::fmt::Debug,
{
    let RuleAnswer::Rows { rows, .. } = answer else {
        panic!("{label}: expected Rows({expected}), got {answer:?}");
    };
    assert_eq!(rows.rows(), RowCount::from(expected), "{label}");
}

/// Recording `CrossFileSink` counting carried tables, frontiers, notes, and manifests.
#[derive(Default)]
pub(crate) struct RecordingSink {
    pub carried_blocks: usize,
    pub frontiers: usize,
    pub notes: usize,
    pub manifests: usize,
}

impl<C> CrossFileSink<FakeStore<C>> for RecordingSink
where
    C: CrossingCounter + 'static,
{
    fn carry<'t>(
        &mut self,
        _source: CarrySource<'_>,
        _buffers: &mut FileBuffers<FakeStore<C>>,
        _file: FileId,
        tables: impl IntoIterator<Item = CarryTable<'t, FakeTable<C>>>,
    ) -> Result<(), TableError> {
        self.carried_blocks += tables.into_iter().count();
        Ok(())
    }
    fn frontier(
        &mut self,
        _file: FileId,
        _binding: BindingPlace,
        _request: RequestPlace,
        _part: CutFrontier<'_>,
    ) {
        self.frontiers += 1_usize;
    }
    fn notes(&mut self, _file: FileId, _language: LanguageNumber, _notes: Bytes) {
        self.notes += 1_usize;
    }
    fn manifest(&mut self, _file: FileId, _text: ManifestText) {
        self.manifests += 1_usize;
    }
}
