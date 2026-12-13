//! `ScanService` wiring, `WholeFileOpeners`, `HostTables`, `ProjectTables`, `RecordingSink`, and scan helpers.

use crate::fake_store::{CrossingCounter, NoCount, Store, TestTable};
use crate::program_builder::{BuilderEnv, bind_service};
use crate::screen_fixture::{RecordedScreenEnv, screen_service};
use crate::subject::{
    BindingLayout, BindingPlace, CarrySource, CarryTable, CrossFileSink, CutFrontier, FileLanguage,
    FileRefusal, FileTablesRequest, HostTables, ProjectFileRead, ProjectTables, RequestPlace,
    RuleAnswer, Scan as _, ScanBinding, ScanEnv, ScanParts, ScanResult, ScanService,
    ScreeningPassEnv, ScreeningPassService, WholeFileOpeners, WholeFileWorker, WitnessAvailability,
    WorkerFile,
};
use crate::walk_fixture::DemoWalk;
use instrumentation::{Instruments, Off};
use ryo_language::{
    Bytes, Dictionary, FileProject, LanguageNumber, ManifestText, NoteRequest, NumberedWalk,
    Relation, SourcePath, SymbolTableService, TableFill,
};
use ryo_operators::{
    CompareService, FileBuffers, HostedNumber, KernelsService, OperatorCatalogService, RuleOrdinal,
    RunService, StopsService,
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
    fn fill<W, K>(
        &self,
        _relation: HostedNumber,
        _words: &mut Dictionary<K>,
        _fill: &mut W,
    ) -> Result<(), FileRefusal>
    where
        W: TableFill,
        K: Instruments,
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
    fn witness<W, K>(
        &self,
        _relation: Relation,
        _path: SourcePath<'_>,
        _file: FileId,
        _words: &mut Dictionary<K>,
        _fill: &mut W,
    ) -> WitnessAvailability
    where
        W: TableFill,
        K: Instruments,
    {
        WitnessAvailability::Unavailable
    }
    fn file_tables<O, W, K>(
        &self,
        _request: FileTablesRequest<'_, O, W, K>,
    ) -> Result<ProjectFileRead, FileRefusal>
    where
        O: FileProject,
        W: TableFill,
        K: Instruments,
    {
        Ok(ProjectFileRead::default())
    }
}

/// Concrete worker driving `NumberedWalk<DemoWalk<I>, I, ryo_symbols::DictionaryFactory<I>>::open_typed()` through `Scan::visit_file`.
pub(crate) struct DemoWorker<'s, I, C = NoCount>
where
    I: Instruments + Clone + 'static,
    C: CrossingCounter + 'static,
{
    scan: &'s ScanService<DemoScanEnv<I, C>>,
    walk: &'s NumberedWalk<DemoWalk<I>, I, ryo_symbols::DictionaryFactory<I>>,
}

impl<I, C> WholeFileWorker<Store<C>, LocateService<Off>, DemoHost, DemoProjectTables>
    for DemoWorker<'_, I, C>
where
    I: Instruments + Clone + 'static,
    C: CrossingCounter + 'static,
{
    type Instruments = I;
    fn scan<O>(
        &mut self,
        file: WorkerFile<'_, '_, Store<C>, LocateService<Off>, DemoHost, DemoProjectTables, O, I>,
    ) -> ScanResult
    where
        O: FileProject,
    {
        let mut reader = self.walk.open_typed();
        self.scan.visit_file(file, &mut reader)
    }
}

/// `WholeFileOpeners` spawning `DemoWorker` instances over `NumberedWalk<DemoWalk>`.
pub(crate) struct DemoOpeners<I: Instruments> {
    walk: Arc<NumberedWalk<DemoWalk<I>, I, ryo_symbols::DictionaryFactory<I>>>,
}

impl<I: Instruments> DemoOpeners<I> {
    /// Creates a `DemoOpeners` backed by `DemoWalk`.
    pub(crate) fn new(kit: I) -> Self {
        Self {
            walk: Arc::new(
                NumberedWalk::new(
                    DemoWalk(kit.clone()),
                    ryo_symbols::DictionaryFactory::new(kit.clone()),
                    kit,
                )
                .expect("demo walk links"),
            ),
        }
    }
}

impl<I, C>
    WholeFileOpeners<
        Store<C>,
        LocateService<Off>,
        DemoHost,
        DemoProjectTables,
        ScanService<DemoScanEnv<I, C>>,
    > for DemoOpeners<I>
where
    I: Instruments + Clone + 'static,
    C: CrossingCounter + 'static,
{
    type Instruments = I;
    type Worker<'s> = DemoWorker<'s, I, C>;

    fn open<'s>(
        &'s self,
        _language: LanguageNumber,
        scan: &'s ScanService<DemoScanEnv<I, C>>,
    ) -> Self::Worker<'s> {
        DemoWorker {
            scan,
            walk: &self.walk,
        }
    }
}

/// Concrete `ScreeningPassEnv` wired to `ScreenService` and `I`.
pub(crate) struct DemoPassEnv<I>(std::marker::PhantomData<I>);

impl<I> ScreeningPassEnv for DemoPassEnv<I>
where
    I: Instruments + Clone + 'static,
{
    type Screen = crate::subject::ScreenService<RecordedScreenEnv<I>>;
    type Symbols = SymbolTableService;
    type Instruments = I;
}

/// Concrete `ScanEnv` wiring every real `ryo_engine` and kernel service.
pub(crate) struct DemoScanEnv<I, C = NoCount>(std::marker::PhantomData<(I, C)>);

impl<I, C> ScanEnv for DemoScanEnv<I, C>
where
    I: Instruments + Clone + 'static,
    C: CrossingCounter + 'static,
{
    type Dictionaries = ryo_symbols::DictionaryFactory<I>;
    type Host = DemoHost;
    type Project = DemoProjectTables;
    type Stores = Store<C>;
    type Locate = LocateService<Off>;
    type Openers = DemoOpeners<I>;
    type ScreeningPass = ScreeningPassService<DemoPassEnv<I>>;
    type Run = EngineRun;
    type Bind = BindService<BuilderEnv<I>>;
    type PrepareScreens = crate::subject::ScreenService<RecordedScreenEnv<I>>;
    type Catalog = CatalogService;
    type Terms = TermsService;
    type Operators = OperatorCatalogService<Off>;
    type Symbols = SymbolTableService;
    type Instruments = I;
    type Trees = ryo_tree::FileTreeFactory<I>;
}

/// Builds a full real `ScanService` wired to `instruments` and `stores`.
pub(crate) fn scan_service_with<I, C>(
    instruments: I,
    stores: Store<C>,
) -> ScanService<DemoScanEnv<I, C>>
where
    I: Instruments + Clone + 'static,
    C: CrossingCounter + 'static,
{
    let pass = ScreeningPassService::new(
        screen_service(instruments.clone()),
        SymbolTableService,
        instruments.clone(),
    );
    let run = RunService::new(
        KernelsService::new(CompareService::new(Off), Off),
        StopsService::new(Off),
        Off,
    );
    ScanService::new(ScanParts {
        pass,
        run,
        stores,
        bind: bind_service(instruments.clone()),
        prepare_screens: screen_service(instruments.clone()),
        locate: LocateService::new(Off),
        catalog: CatalogService,
        terms: TermsService,
        operators: OperatorCatalogService::new(Off),
        symbols: SymbolTableService,
        openers: DemoOpeners::new(instruments.clone()),
        trees: ryo_tree::FileTreeFactory::new(instruments.clone()),
        dictionaries: ryo_symbols::DictionaryFactory::new(instruments.clone()),
        instruments,
    })
}

/// Builds a full real `ScanService` wired to `instruments`.
pub(crate) fn scan_service<I>(instruments: I) -> ScanService<DemoScanEnv<I, NoCount>>
where
    I: Instruments + Clone + 'static,
{
    scan_service_with(instruments, Store::default())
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
pub(crate) fn make_scan_file<'f, O>(
    file: FileId,
    path: SourcePath<'f>,
    language: FileLanguage,
    read: crate::subject::FileRead<'f>,
    rules: crate::subject::EnabledRules<'f>,
    observe: &'f O,
    projects: &'f [DemoProjectTables],
    project: crate::subject::ProjectNotes,
    executable: Result<crate::subject::ExecutablePermission, &'f crate::subject::InputReadFailure>,
    root: &'f ryo_language::RootPath,
) -> crate::subject::ScanFile<'f, DemoProjectTables, O> {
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

/// Recording `CrossFileSink` counting carried tables, carried rows, frontiers, notes, and manifests.
#[derive(Default)]
pub(crate) struct RecordingSink {
    pub carried_blocks: usize,
    pub carried_rows: usize,
    pub frontiers: usize,
    pub notes: usize,
    pub manifests: usize,
}

impl<C> CrossFileSink<Store<C>> for RecordingSink
where
    C: CrossingCounter + 'static,
{
    fn carry<'t, K>(
        &mut self,
        _source: CarrySource<'_, K>,
        buffers: &mut FileBuffers<Store<C>>,
        _file: FileId,
        tables: impl IntoIterator<Item = CarryTable<'t, TestTable<C>>>,
    ) -> Result<(), TableError>
    where
        K: Instruments,
    {
        for item in tables {
            self.carried_blocks += 1_usize;
            let reader = ryo_operators::run::service::read(buffers, item.table);
            self.carried_rows += usize::from(reader.rows());
        }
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
