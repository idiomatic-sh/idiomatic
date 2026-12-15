//! `ScanService` wiring, `WholeFileOpeners`, `HostTables`, `ProjectTables`, `RecordingSink`, and scan helpers.

use crate::fake_store::{CrossingCounter, NoCount, Store, TestTable};
use crate::program_builder::bind_with;
use crate::screen_fixture::screen_with;
use crate::subject::{
    BindingLayout, BindingPlace, CarrySource, CarryTable, CrossFileSink, CutFrontier, FileLanguage,
    FileRefusal, FileTablesRequest, HostTables, ProjectFileRead, ProjectTables, RequestPlace,
    RuleAnswer, ScanBinding, ScanEnv, ScanParts, ScanService, ScreeningPassEnv,
    ScreeningPassService, WholeFileOpeners, WitnessAvailability,
};
use crate::walk_fixture::DemoWalkFactory;
use instrumentation::{Instruments, Off};
use ryo_language::{
    Bytes, Dictionary, FileProject, LanguageNumber, ManifestText, NoteRequest, NumberedWalk,
    Relation, SourcePath, SymbolTableService, TableFill,
};
use ryo_operators::prefix::interface::PrefixServicePort;
use ryo_operators::worker::interface::WorkerServicePort as _;
use ryo_operators::{
    CompareService, FileBuffers, HostedNumber, KernelsService, OperatorCatalogService, RuleOrdinal,
    RunService, StopsService,
};
use ryo_plan::lower::types::BindingSlice;
use ryo_relations::{CatalogService, TermsService, cells::types::FileId};
use ryo_table::table::interface::TableServicePort;
use ryo_table::{
    stored_read::interface::StoredReadServicePort as _,
    table::{
        errors::TableError,
        schema::Shape,
        types::{Count, RowCount},
    },
    worker_tables::interface::WorkerTablesServicePort as Tables,
};
use ryo_tree::trees::interface::TreesServicePort;
use std::sync::Arc;

type EngineRun<Prefix, O> =
    RunService<KernelsService<CompareService<Off>, Off, O>, StopsService<Off, Prefix>, Off>;

/// Static host-table double returning no extra caller-hosted tables.
#[derive(Clone, Copy, Default)]
pub(crate) struct DemoHost;

impl HostTables for DemoHost {
    fn shapes(&self) -> &[Shape] {
        &[]
    }
    fn columns(
        &self,
        _: HostedNumber,
    ) -> Result<
        impl Iterator<Item = impl ExactSizeIterator<Item = ryo_engine::HostValue<'_>>>,
        FileRefusal,
    > {
        Ok(std::iter::empty::<
            std::iter::Empty<ryo_engine::HostValue<'_>>,
        >())
    }
}

/// Static `ProjectTables` double for file-local and split scans.
#[derive(Clone, Copy, Default)]
pub(crate) struct DemoProjectTables;

impl<K: Instruments> ProjectTables<K> for DemoProjectTables {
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
    fn file_tables<O, W>(
        &self,
        _request: FileTablesRequest<'_, O, W>,
    ) -> Result<ProjectFileRead, FileRefusal>
    where
        O: FileProject,
        W: TableFill,
    {
        Ok(ProjectFileRead::default())
    }
}

/// Numbered walk selected by the fixture's composition root.
type DemoNumberedWalk<I, D, T> = NumberedWalk<DemoWalkFactory<I, D>, I, D, SymbolTableService, T>;

/// Open the demo walk once for each scan worker.
pub(crate) struct DemoOpeners<
    T: TreesServicePort,
    I: Instruments,
    D: ryo_symbols::intern::interface::InternServicePort<Instruments = I>,
> {
    walk: Arc<DemoNumberedWalk<I, D, T>>,
}

impl<
    T: TreesServicePort,
    I: Instruments,
    D: ryo_symbols::intern::interface::InternServicePort<Instruments = I>,
> DemoOpeners<T, I, D>
{
    /// Creates a `DemoOpeners` backed by `DemoWalkFactory`.
    pub(crate) fn new(kit: I, dictionaries: D, trees: T) -> Self {
        Self {
            walk: Arc::new(
                NumberedWalk::try_from((
                    DemoWalkFactory(kit.clone(), dictionaries.clone()),
                    dictionaries,
                    || SymbolTableService,
                    kit,
                    trees,
                ))
                .expect("demo walk links"),
            ),
        }
    }
}

impl<
    T: TreesServicePort,
    I: Instruments,
    D: ryo_symbols::intern::interface::InternServicePort<Instruments = I>,
> WholeFileOpeners for DemoOpeners<T, I, D>
{
    type Instruments = I;
    type Reader<'s>
        = ryo_language::TypedWalkReader<'s, DemoWalkFactory<I, D>, I, D, SymbolTableService, T>
    where
        Self: 's;

    fn open(&self, _: LanguageNumber) -> Self::Reader<'_> {
        self.walk.open_typed()
    }
}

/// Concrete `ScreeningPassEnv` wired to `ScreenServicePort` and `I`.
pub(crate) struct DemoPassEnv<S, I, D, T, A>(std::marker::PhantomData<(S, I, D, T, A)>);

impl<
    T: TreesServicePort,
    A: TableServicePort + 'static,
    I,
    D: ryo_symbols::intern::interface::InternServicePort<Instruments = I>,
    S: crate::subject::ScreenServicePort + 'static,
> ScreeningPassEnv for DemoPassEnv<S, I, D, T, A>
where
    I: Instruments + Clone + 'static,
{
    type Dictionaries = D;
    type Table = A;
    type Trees = T;
    type Screen = S;
    type Symbols = SymbolTableService;
    type Instruments = I;
}

/// Concrete `ScanEnv` wiring every real `ryo_engine` and kernel service.
pub(crate) struct DemoScanEnv<S, Prefix, I, D, O, T, A, B, C = NoCount>(
    std::marker::PhantomData<(I, D, O, T, A)>,
    std::marker::PhantomData<(S, Prefix, B, C)>,
);

impl<
    T: TreesServicePort,
    A: TableServicePort + 'static,
    I,
    C,
    D: ryo_symbols::intern::interface::InternServicePort<Instruments = I>,
    O: ryo_symbols::intern::interface::InternServicePort<Instruments = Off>,
    Prefix: PrefixServicePort,
    B: ryo_programs::bind::interface::BindServicePort,
    S: crate::subject::ScreenServicePort + 'static,
> ScanEnv for DemoScanEnv<S, Prefix, I, D, O, T, A, B, C>
where
    I: Instruments + Clone + 'static,
    C: CrossingCounter + 'static,
{
    type Dictionaries = D;
    type Table = A;
    type Host = DemoHost;
    type Project = DemoProjectTables;
    type Stores = Store<C>;
    type Locate = T::Locate;
    type Openers = DemoOpeners<T, I, D>;
    type ScreeningPass = ScreeningPassService<DemoPassEnv<S, I, D, T, A>>;
    type Run = EngineRun<Prefix, O>;
    type Bind = B;
    type PrepareScreens = S;
    type Catalog = CatalogService;
    type Terms = TermsService;
    type Operators = OperatorCatalogService<Off>;
    type Symbols = SymbolTableService;
    type Instruments = I;
    type Trees = T;
}

/// Builds a full real `ScanService` wired to `instruments` and `stores`.
pub(crate) fn scan_service_with<I, C>(
    instruments: I,
    stores: Store<C>,
) -> ScanService<
    DemoScanEnv<
        impl crate::subject::ScreenServicePort + 'static,
        impl PrefixServicePort,
        I,
        impl ryo_symbols::intern::interface::InternServicePort<Instruments = I>,
        impl ryo_symbols::intern::interface::InternServicePort<Instruments = Off>,
        impl TreesServicePort,
        impl TableServicePort,
        impl ryo_programs::bind::interface::BindServicePort,
        C,
    >,
>
where
    I: Instruments + Clone + 'static,
    C: CrossingCounter + 'static,
{
    let table = crate::fake_store::table(instruments.clone());
    let trees = ryo_tree::factory::new(instruments.clone(), table.clone().row_lookup());
    let pass = ScreeningPassService::new(
        screen_with(
            instruments.clone(),
            ryo_symbols::factory::new(instruments.clone()),
        ),
        SymbolTableService,
        ryo_symbols::factory::new(instruments.clone()),
        table.clone(),
        &trees,
        instruments.clone(),
    );
    let run = RunService::new(
        KernelsService::new(
            &OperatorCatalogService::new(ryo_operators::OperatorItems::all(), Off),
            CompareService::new(ryo_operators::FunctionItems::all(), Off),
            ryo_symbols::factory::new(Off),
            Off,
        ),
        StopsService::new(
            ryo_operators::FunctionItems::all(),
            ryo_operators::factory::new(instruments.clone(), trees.lookup().clone()).prefix(),
            Off,
        ),
        Off,
    );
    ScanService::new(ScanParts {
        pass,
        run,
        stores,
        bind: bind_with(
            instruments.clone(),
            ryo_symbols::factory::new(instruments.clone()),
            ryo_symbols::factory::new(Off),
        ),
        prepare_screens: screen_with(
            instruments.clone(),
            ryo_symbols::factory::new(instruments.clone()),
        ),
        locate: trees.locate(),
        catalog: CatalogService,
        terms: TermsService,
        operators: OperatorCatalogService::new(ryo_operators::OperatorItems::all(), Off),
        symbols: SymbolTableService,
        openers: DemoOpeners::new(
            instruments.clone(),
            ryo_symbols::factory::new(instruments.clone()),
            trees.clone(),
        ),
        trees,
        table,
        dictionaries: ryo_symbols::factory::new(instruments.clone()),
        instruments,
    })
}

/// Builds a full real `ScanService` wired to `instruments`.
pub(crate) fn scan_service<I>(
    instruments: I,
) -> ScanService<
    DemoScanEnv<
        impl crate::subject::ScreenServicePort + 'static,
        impl PrefixServicePort,
        I,
        impl ryo_symbols::intern::interface::InternServicePort<Instruments = I>,
        impl ryo_symbols::intern::interface::InternServicePort<Instruments = Off>,
        impl TreesServicePort,
        impl TableServicePort,
        impl ryo_programs::bind::interface::BindServicePort,
        NoCount,
    >,
>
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

impl<C, K: Instruments> CrossFileSink<Store<C>, K> for RecordingSink
where
    C: CrossingCounter + 'static,
{
    fn carry<'t>(
        &mut self,
        _source: CarrySource<'_>,
        buffers: &mut FileBuffers<Store<C>>,
        _file: FileId,
        tables: impl IntoIterator<Item = CarryTable<'t, TestTable<C>>>,
    ) -> Result<(), TableError> {
        for item in tables {
            self.carried_blocks += 1_usize;
            let reader = buffers.as_ref().read(item.table);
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
