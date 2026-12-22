//! Shared scan admission, observers, and worker composition.
use super::fake_store::{CrossingCounter, Store, TestTable};
use super::screen_fixture::{DEMO_IDENTIFIERS, DemoIdentifiers};
use super::{fake_store, program_factory, scan_worker, screen_fixture, walk_fixture, workers};
use crate::scan_worker::Resources;
use core::marker::PhantomData;
use instrumentation::{Instruments, Off};
use ryo_engine::host_tables::interface::HostTablesServicePort;
use ryo_engine::host_tables::types::HostValue;
use ryo_engine::project_tables::interface::{
    FileTablesServicePort, ProjectTablesServicePort as ProjectTables, WitnessServicePort,
};
use ryo_engine::project_tables::types::{FileTablesRequest, ProjectFileRead, WitnessAvailability};
use ryo_engine::scan::errors::FileRefusal;
use ryo_engine::scan::interface::{
    CarryWriterServicePort, CrossFileSinkServicePort, ScanServicePort,
};
use ryo_engine::scan::types::{
    BindingLayout, BindingPlace, CarrySource, CarryTable, CutFrontier, EnabledRules,
    ExecutablePermission, FileLanguage, FileRead, InputReadFailure, ProjectNotes, RequestPlace,
    RuleAnswer, ScanBinding, ScanFile,
};
use ryo_engine::whole_file_openers::interface::WholeFileOpenersServicePort;
use ryo_language::author::types::{Bytes, RootPath, SourcePath};
use ryo_language::connection::concepts::file_project::interface::FileProjectServicePort as FileProject;
use ryo_language::connection::concepts::language_port::types::LanguageNumber;
use ryo_language::connection::concepts::manifest::types::ManifestText;
use ryo_language::connection::types::{LanguageNaming, NoteRequest};
use ryo_language::walk::concepts::numbered::interface::NumberedServicePort;
use ryo_operators::operator_catalog::types::{OperatorCall, ProjectArguments};
use ryo_operators::prepare::types::{HostedNumber, RuleOrdinal};
use ryo_operators::steps::types::StepNumber;
use ryo_operators::worker::interface::WorkerServicePort as _;
use ryo_operators::worker_write::interface::WorkerWriteServicePort;
use ryo_plan::lower::types::BindingSlice;
use ryo_relations::catalog::types::Relation;
use ryo_relations::cells::types::FileId;
use ryo_symbols::intern::types::Dictionary;
use ryo_table::stored_read::interface::StoredReadServicePort;
use ryo_table::table::errors::TableError;
use ryo_table::table::schema::Shape;
use ryo_table::table::types::ColumnName;
use ryo_table::table::types::{Count, RowCount};
use ryo_table::table_fill::interface::TableFillServicePort as TableFill;
use ryo_tree::trees::interface::TreesServicePort as _;
use std::iter::Empty;
/// Host that declares a table but refuses its contents.
#[derive(Clone)]
pub(crate) struct DemoHost(pub Shape);

impl HostTablesServicePort for DemoHost {
    fn shapes(&self) -> &[Shape] {
        std::slice::from_ref(&self.0)
    }
    fn columns(
        &self,
        _: HostedNumber,
    ) -> Result<impl Iterator<Item = impl ExactSizeIterator<Item = HostValue<'_>>>, FileRefusal>
    {
        Err::<Empty<Empty<HostValue<'_>>>, _>(FileRefusal::IncompleteFill)
    }
}

/// Static `ProjectTables` double for file-local and split scans.
#[derive(Clone, Copy, Default)]
pub(crate) struct DemoProjectTables;

impl<K: Instruments> ProjectTables<K> for DemoProjectTables {
    fn reads_in_visit(&self) -> NoteRequest {
        NoteRequest::Unwanted
    }
    type Witness<'a, W>
        = DemoProjectTables
    where
        Self: 'a,
        W: TableFill + 'a;
    type File<'a, O, W>
        = DemoProjectTables
    where
        Self: 'a,
        O: FileProject + 'a,
        W: TableFill + 'a;
}
impl<T> From<(&Self, T)> for DemoProjectTables {
    fn from((&host, _): (&Self, T)) -> Self {
        host
    }
}
impl WitnessServicePort for DemoProjectTables {
    fn witness(
        self,
        _: Relation,
        _: SourcePath<'_>,
        _: FileId,
        _: &mut Dictionary,
    ) -> WitnessAvailability {
        WitnessAvailability::Unavailable
    }
}
impl FileTablesServicePort for DemoProjectTables {
    fn file_tables(self, _: FileTablesRequest<'_>) -> Result<ProjectFileRead, FileRefusal> {
        Ok(ProjectFileRead::default())
    }
}
struct DemoOpeners<I, N>(N, PhantomData<I>);
impl<I: Instruments, N: NumberedServicePort> WholeFileOpenersServicePort for DemoOpeners<I, N> {
    type Reader<'s>
        = N::Typed<'s>
    where
        Self: 's;
    type Instruments = I;
    fn open(&self, _: LanguageNumber) -> Self::Reader<'_> {
        self.0.open_typed()
    }
}
/// The host and counter vary independently of the selected language.
pub(crate) fn for_host<H, I, C>(
    kit: I,
    stores: Store<C>,
) -> impl ScanServicePort<Instruments = I, Host = H, Project = DemoProjectTables, Store = Store<C>>
where
    H: HostTablesServicePort,
    I: Instruments,
    C: CrossingCounter + 'static,
{
    let trees = fake_store::trees(kit.clone());
    let dictionaries = workers::dictionaries(kit.clone());
    let prefix = workers::worker(kit.clone(), trees.lookup().clone()).prefix();
    let walk = walk_fixture::demo_numbered(kit.clone(), dictionaries.clone(), trees.clone());
    let resources = Resources {
        dictionaries,
        trees,
        table: fake_store::table(kit.clone()),
    };
    scan_worker::new(
        kit.clone(),
        stores,
        DemoOpeners::<I, _>(walk, PhantomData),
        program_factory::bind_service(kit.clone()),
        (
            screen_fixture::screen_service(kit.clone()),
            screen_fixture::screen_service(kit),
        ),
        resources,
        move |store| workers::runner_with(store, Off, prefix.clone(), workers::dictionaries(Off)),
    )
}
/// Choose the counter for measuring actual crossing reads.
pub(crate) fn scan_service_with<I, C>(
    kit: I,
    stores: Store<C>,
) -> impl ScanServicePort<Instruments = I, Host = DemoHost, Project = DemoProjectTables, Store = Store<C>>
where
    I: Instruments,
    C: CrossingCounter + 'static,
{
    for_host::<DemoHost, _, _>(kit, stores)
}
/// Builds a full real `ScanService` wired to `instruments`.
pub(crate) fn scan_service<I>(
    instruments: I,
) -> impl ScanServicePort<Instruments = I, Host = DemoHost, Project = DemoProjectTables, Store = Store>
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
pub(crate) fn make_scan_file<'f>(
    (file, path): (FileId, SourcePath<'f>),
    language: FileLanguage,
    read: FileRead<'f>,
    rules: EnabledRules<'f>,
    project: ProjectNotes,
    executable: Result<ExecutablePermission, &'f InputReadFailure>,
    root: &'f RootPath,
) -> ScanFile<'f> {
    ScanFile {
        file,
        path,
        language,
        read,
        rules,
        naming: LanguageNaming::Detected,
        project,
        executable,
        root,
    }
}

/// Asserts that `answer` is `RuleAnswer::Rows` with `expected` rows.
pub(crate) fn assert_rows<A>(answer: &RuleAnswer<A>, expected: usize, label: &str)
where
    A: StoredReadServicePort,
{
    let RuleAnswer::Rows { rows, .. } = answer else {
        panic!("{label}: expected Rows({expected}), got {answer:?}");
    };
    assert_eq!(rows.rows(), RowCount::from(expected), "{label}");
}

/// Recording `CrossFileSinkServicePort` counting carried tables, carried rows, frontiers, notes, and manifests.
#[derive(Default)]
pub(crate) struct RecordingSink {
    pub carried_blocks: usize,
    pub carried_rows: usize,
    pub frontiers: usize,
    pub notes: usize,
    pub manifests: usize,
    pub last_manifest: Option<(FileId, ManifestText)>,
}

impl<C, K: Instruments> CrossFileSinkServicePort<Store<C>, K> for RecordingSink
where
    C: CrossingCounter + 'static,
{
    type Writer<'a, W>
        = RecordingWriter<'a, W>
    where
        Self: 'a,
        W: WorkerWriteServicePort<Store = Store<C>> + 'a;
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
    fn manifest(&mut self, file: FileId, text: ManifestText) {
        self.last_manifest = Some((file, text));
        self.manifests += 1_usize;
    }
}

pub(crate) struct RecordingWriter<'a, W>(&'a mut RecordingSink, W);
impl<'a, W> From<(&'a mut RecordingSink, W)> for RecordingWriter<'a, W> {
    fn from((sink, writer): (&'a mut RecordingSink, W)) -> Self {
        Self(sink, writer)
    }
}
impl<C: CrossingCounter + 'static, W: WorkerWriteServicePort<Store = Store<C>>>
    CarryWriterServicePort<Store<C>> for RecordingWriter<'_, W>
{
    fn carry<'t>(
        self,
        _source: CarrySource<'_>,
        _file: FileId,
        tables: impl IntoIterator<Item = CarryTable<'t, TestTable<C>>>,
    ) -> Result<(), TableError>
    where
        TestTable<C>: 't,
    {
        for item in tables {
            self.0.carried_blocks += 1;
            self.0.carried_rows += usize::from(self.1.columns(item.table).rows());
        }
        Ok(())
    }
}

/// Bind the host choices before sharing a scan over a request.
pub(crate) fn prepare<'a, 'p, S>(
    service: &'a S,
    hosts: &'p [S::Host],
) -> S::Preparation<'a, 'p, DemoIdentifiers>
where
    S: ScanServicePort + 'a,
{
    S::Preparation::from((
        service,
        hosts,
        core::slice::from_ref(&DEMO_IDENTIFIERS),
        &DEMO_IDENTIFIERS,
    ))
}
/// Borrow one worker, its observer and sink for an admitted file.
pub(crate) fn bind<'a, 's, S, O, X>(
    service: &'a S,
    projects: &'a [S::Project],
    observer: &'a O,
    sink: &'a mut X,
    scratch: &'a mut S::Scratch<'s>,
) -> S::Session<'a, 's, O, X>
where
    's: 'a,
    S: ScanServicePort + 's,
    O: FileProject,
    X: CrossFileSinkServicePort<S::Store, S::Instruments>,
{
    S::Session::from((service, projects, observer, sink, scratch))
}

/// Kind vocabulary in the order emitted by the test reader.
pub(crate) const KIND_NAMES: [&str; 4] = ["blank", "root", "function", "call"];
/// Read the same public function columns in the semantic and allocation checks.
pub(crate) fn function_projection() -> OperatorCall {
    OperatorCall::Project(ProjectArguments {
        from: StepNumber::from(0_usize),
        columns: ["file", "span", "name"]
            .map(|name| ColumnName::from(name.to_owned()))
            .into(),
    })
}
