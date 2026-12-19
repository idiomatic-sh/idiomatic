//! engine's walk workload.
use crate::corpus;
use crate::corpus::FixtureFile;
use crate::fake_store::{Store, TestTable};
use crate::graph;
use instrumentation::{Instruments, Off};
use ryo_engine::host_tables::interface::HostTablesServicePort;
use ryo_engine::host_tables::types::HostValue;
use ryo_engine::project_tables::interface::{
    FileTablesServicePort, ProjectTablesServicePort as ProjectTables, WitnessServicePort,
};
use ryo_engine::project_tables::types::FileTablesRequest;
use ryo_engine::project_tables::types::ProjectFileRead;
use ryo_engine::project_tables::types::WitnessAvailability;
use ryo_engine::scan::errors::FileRefusal;
use ryo_engine::scan::interface::CarryWriterServicePort;
use ryo_engine::scan::interface::CrossFileSinkServicePort;
use ryo_engine::scan::types::BindingPlace;
use ryo_engine::scan::types::CarrySource;
use ryo_engine::scan::types::CarryTable;
use ryo_engine::scan::types::CutFrontier;
use ryo_engine::scan::types::EnabledRule;
use ryo_engine::scan::types::EnabledRules;
use ryo_engine::scan::types::ExecutablePermission;
use ryo_engine::scan::types::FileBytes;
use ryo_engine::scan::types::FileLanguage;
use ryo_engine::scan::types::FileRead;
use ryo_engine::scan::types::ProjectNotes;
use ryo_engine::scan::types::RequestPlace;
use ryo_engine::scan::types::ScanFile;
use ryo_engine::scan::types::SelectionNumber;
use ryo_language::AbsenceCause;
use ryo_language::CellsServicePort;
use ryo_language::Demand;
use ryo_language::Expansions;
use ryo_language::RenderOutcome;
use ryo_language::author::types::Bytes;
use ryo_language::connection::concepts::facts::interface::{
    CatalogFillServicePort as _, FactsServicePort, FileFactsServicePort,
    WorkerFactsServicePort as _,
};
use ryo_language::connection::concepts::typed_reader::interface::ConsumeServicePort;
use ryo_language::connection::concepts::typed_reader::interface::NumberedConsumerServicePort as NumberedConsumer;
use ryo_language::connection::concepts::typed_reader::interface::TypedReaderServicePort as TypedReader;
use ryo_language::connection::concepts::typed_reader::interface::VisitServicePort;
use ryo_language::connection::concepts::typed_reader::types::NumberedFile;
use ryo_language::connection::concepts::vocabulary::types::FieldNames;
use ryo_language::connection::concepts::vocabulary::types::ParseConfigurationIdentity;
use ryo_language::connection::concepts::vocabulary::types::SkippedDirectory;
use ryo_language::connection::concepts::vocabulary::types::WalkKinds;
use ryo_language::connection::types::Coverage;
use ryo_language::connection::types::VisitRequest;
use ryo_language::walk::concepts::numbered::interface::NumberedServicePort;
use ryo_language::walk::concepts::numbered::schema::{CheckedVocabulary, ReaderParts};
use ryo_language::walk::concepts::walk_factory::interface::WalkFactoryServicePort;
use ryo_language::walk::concepts::walk_provider::interface::WalkProviderServicePort;
use ryo_language::walk::concepts::walk_provider::interface::WalkServicePort as WalkUseCase;
use ryo_language::walk::concepts::walk_provider::types::EmptyScratchReader;
use ryo_operators::worker_write::interface::WorkerWriteServicePort;
use ryo_tree::trees::interface::TreesServicePort;

use ryo_language::FileColumns;
use ryo_language::Function;
use ryo_language::FunctionRow;
use ryo_language::KindBits;
use ryo_language::NameText;
use ryo_language::OptionalCapability;
use ryo_language::Relation;
use ryo_language::RenderContext;
use ryo_language::RenderRequest;
use ryo_language::RowsServicePort as Rows;
use ryo_language::Symbol;
use ryo_language::TableFillServicePort as TableFill;
use ryo_language::TextBytes;
use ryo_language::TextCarriage;
use ryo_language::TokenLink;
use ryo_language::TokenLinkRow;
use ryo_language::TreeReadServicePort as TreeRead;
use ryo_language::UnknownName;
use ryo_language::author::concepts::symbol_table::types::Symbols;
use ryo_language::author::types::FilePath;
use ryo_language::author::types::FixedNames;
use ryo_language::author::types::ManifestName;
use ryo_language::author::types::ObservedEntries;
use ryo_language::author::types::ObservedEntryState;
use ryo_language::author::types::PrimaryFileRole;
use ryo_language::author::types::ProjectEntries;
use ryo_language::author::types::ProjectSearchScope;
use ryo_language::author::types::RootPath;
use ryo_language::author::types::SourcePath;
use ryo_language::author::types::SyntaxCompleteness;
use ryo_language::connection::concepts::file_project::interface::FileProjectServicePort as FileProject;
use ryo_language::connection::concepts::fill_dispatch::interface::FillDispatchServicePort as FillDispatch;
use ryo_language::connection::concepts::fillers::interface::FileNotes;
use ryo_language::connection::concepts::fillers::interface::FillersServicePort as Fillers;
use ryo_language::connection::concepts::fillers::interface::NamedFills;
use ryo_language::connection::concepts::fillers::types::NoSyntaxRenderer;
use ryo_language::connection::concepts::language_port::types::LanguageNumber;
use ryo_language::connection::concepts::manifest::types::ManifestText;
use ryo_language::connection::concepts::manifest::types::PerFileSupport;
use ryo_language::connection::concepts::manifest::types::ProjectRequest;
use ryo_language::connection::concepts::manifest::types::Resolved;
use ryo_language::connection::concepts::parsed_file_visit::interface::ParsedVisitServicePort;
use ryo_language::connection::concepts::parsed_file_visit::types::ParsedFile;
use ryo_language::connection::concepts::project_rows::types::ProjectFileRows;
use ryo_language::connection::concepts::source_words::types::SourceWords;
use ryo_language::connection::concepts::vocabulary::types::WalkVocabulary;
use ryo_language::connection::concepts::vocabulary::types::WordForm;
use ryo_language::connection::errors::ProjectError;
use ryo_language::connection::errors::WalkError;
use ryo_language::connection::types::FileCompleteness;
use ryo_language::connection::types::FileRelation;
use ryo_language::connection::types::FillCompleteness;
use ryo_language::connection::types::LanguageNaming;
use ryo_language::connection::types::NoteRequest;
use ryo_language::connection::types::ProjectUse;
use ryo_language::connection::types::Recognition;
use ryo_language::connection::types::WalkRequest;
use ryo_language::connection::types::{FactAnswer, Fill};
use ryo_language::project::concepts::linked::interface::LinkedServicePort as ProjectEngine;
use ryo_operators::prepare::types::ColumnSet;
use ryo_operators::prepare::types::HostedNumber;
use ryo_relations::cells::types::FileId;
use ryo_replay::ReplayError;
use ryo_symbols::intern::interface::InternServicePort as Words;
use ryo_symbols::intern::types::Dictionary;
use ryo_table::fill_writer::interface::FillWriterServicePort;
use ryo_table::table::errors::TableError;
use ryo_table::table::schema::{ColumnNumber, Shape};
use ryo_table::table::types::{ByteSpan, Count, Offset, Position};
use ryo_table::worker_tables::interface::WorkerTablesServicePort as _;
use std::collections::HashMap;
use std::iter::Empty;
use std::path::Path;
use std::sync::Arc;

/// Shared undeclared project search scope for empty observations.
pub(crate) const UNDECLARED_SCOPE: ProjectSearchScope = ProjectSearchScope::Undeclared;

/// Project engine result alias keeping trait signatures concise.
type ProjRes = Result<Resolved, ProjectError>;

/// Empty `HostTablesServicePort`, `FileProject`, `ProjectTables`, and `ProjectEngine` double.
#[derive(Clone, Copy, Default)]
pub(crate) struct EmptyHost;
impl HostTablesServicePort for EmptyHost {
    fn shapes(&self) -> &[Shape] {
        &[]
    }
    fn columns(
        &self,
        _: HostedNumber,
    ) -> Result<impl Iterator<Item = impl ExactSizeIterator<Item = HostValue<'_>>>, FileRefusal>
    {
        Ok(std::iter::empty::<Empty<HostValue<'_>>>())
    }
}
impl FileProject for EmptyHost {
    fn entry(&self, _: &Path) -> ObservedEntryState {
        ObservedEntryState::Unknown
    }
    fn entries(&self, _: &[FilePath]) -> ObservedEntries {
        ObservedEntries::default()
    }
    fn search_scope(&self) -> &ProjectSearchScope {
        &UNDECLARED_SCOPE
    }
}
impl<K: Instruments> ProjectTables<K> for EmptyHost {
    fn reads_in_visit(&self) -> NoteRequest {
        NoteRequest::Unwanted
    }
    type Witness<'a, W>
        = EmptyHost
    where
        Self: 'a,
        W: TableFill + 'a;
    type File<'a, O, W>
        = EmptyHost
    where
        Self: 'a,
        O: FileProject + 'a,
        W: TableFill + 'a;
}
impl<T> From<(&Self, T)> for EmptyHost {
    fn from((&host, _): (&Self, T)) -> Self {
        host
    }
}
impl WitnessServicePort for EmptyHost {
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
impl FileTablesServicePort for EmptyHost {
    fn file_tables(self, _: FileTablesRequest<'_>) -> Result<ProjectFileRead, FileRefusal> {
        Ok(ProjectFileRead::default())
    }
}
impl ProjectEngine for EmptyHost {
    fn coverage(&self, _: Relation) -> Coverage {
        Coverage::Absent(AbsenceCause::NoSuchConstruct)
    }
    fn per_file_support(&self) -> PerFileSupport {
        PerFileSupport::Unsupported
    }

    fn per_file_relations(&self) -> &'static [Relation] {
        &[]
    }
    fn file_entries(&self, _: &ProjectRequest<'_>, _: FileId, _: &Bytes, _: &mut ProjectEntries) {}
    fn file_rows(
        &self,
        _: &ProjectRequest<'_>,
        _: FileId,
        _: &Bytes,
        _: &ObservedEntries,
        _: &mut Symbols,
        _: &mut ProjectFileRows,
    ) -> ProjRes {
        Err(ProjectError::Unsupported)
    }
    fn manifest_names(&self) -> &'static [ManifestName] {
        &[]
    }
    fn primary_role(&self, _: SourcePath<'_>) -> PrimaryFileRole {
        PrimaryFileRole::Source
    }
    fn project(&self, _: &ProjectRequest<'_>, _: &mut Symbols, _: &mut ProjectFileRows) -> ProjRes {
        Ok(Resolved::default())
    }
    fn project_entries(&self, _: &ProjectRequest<'_>, _: &mut ProjectEntries) {}
}

/// Generates absent filler bodies for every relation except `token_link` and `function`.
macro_rules! no_fill_except_bench {
    (token_link $($rest:tt)*) => {};
    (function $($rest:tt)*) => {};
    ($module:ident $($rest:tt)*) => { ::ryo_language::no_filler!($module $($rest)*); };
}
/// Expands `no_fill_except_bench` across the relation catalog.
macro_rules! fill_only_bench_relations {
    ( $( $group:ident { $( $variant:ident $module:ident $row:ident $column:ident ; )* } )* ) => {
        $( $( ::ryo_relations::$module!(no_fill_except_bench, $module); )* )*
    };
}

/// Per-file state `(file_id, token_links, tree, source)` held during one `ScanWalk` visit.
pub(crate) struct WalkFile<'f>(FileId, &'f [(u32, u32)], Option<&'f FileColumns>, &'f [u8]);
/// Function filler for [`ScanWalk`] emitting one [`FunctionRow`] per token in the corpus tree.
struct FunctionFill<I, D, C> {
    /// Record function fills.
    instruments: I,
    /// Intern decoded function names.
    dictionaries: D,
    /// Encode typed function columns.
    cells: C,
}
ryo_language::fills! {FunctionFill<I,D:Words,C:CellsServicePort> => Function,file<'f>(WalkFile<'f>) |file,words,rows,_kit,owner| {
            let Some(tree) = file.2 else {
                return;
            };
            let empty = Symbol::from(u32::from(owner.dictionaries.intern(words,TextBytes::from(b"".as_slice()))));
            // Corpus events never embed roots. Tokens follow all nodes.
            let summary=ryo_language::FileSummary::from(tree);
            for pos_idx in usize::from(summary.nodes)..usize::from(summary.elements) {
                let pos = Position::from(u32::try_from(pos_idx).unwrap_or(u32::MAX));

                let span = ryo_tree::tree_read::types::Element::from((tree, pos)).span;
                let start = usize::try_from(u32::from(span.start)).unwrap_or(usize::MAX);
                let end = usize::try_from(u32::from(span.end)).unwrap_or(usize::MAX);
                let name = file.3.get(start..end).map_or(empty, |slice| {
                    Symbol::from(u32::from(owner.dictionaries.intern(words,TextBytes::from(slice))))
                });
                rows.write(FunctionRow {
                    id: owner.cells.node_id(file.0, pos),
                    name,
                    file: file.0,
                    span,
                });
            }
}}

/// Token-link filler for [`ScanWalk`].
struct TokenLinkFill<I, C> {
    /// Record token link fills.
    instruments: I,
    /// Encode token edge endpoints.
    cells: C,
}
ryo_language::fills! {TokenLinkFill<I,C:CellsServicePort> => TokenLink,file<'f>(WalkFile<'f>) |file,_words,rows,_kit,owner| {
            for &(src, dst) in file.1 {
                let (source, target) = (
                    owner.cells.node_id(file.0, Position::from(src)),
                    owner.cells.node_id(file.0, Position::from(dst)),
                );
                let span = ByteSpan {
                    start: Offset::from(src),
                    end: Offset::from(dst),
                };
                rows.write(TokenLinkRow {
                    source,
                    target,
                    link_kind: Symbol::from(1),
                    file: file.0,
                    span,
                });
            }
}}

/// Fills one pooled local fake `token-link` table via `ConnectionService`.
pub(crate) fn fill_token_links(
    file: FileId,
    links: &[(u32, u32)],
    store: &mut Store,
    shape: &Shape,
    dict: &mut Dictionary,
) -> Result<TestTable, ReplayError> {
    let mut state = WalkFile(file, links, None, &[]);
    let cells = ryo_relations::cells::factory::new(Off);
    let selected = ScanWalk::from(((), Off, crate::worker::dictionaries(Off), cells.clone()));
    let facts = ryo_language::connection::concepts::facts::factory::new(
        ryo_language::connection::concepts::filler_writer::factory::new(cells, Off),
        Off,
    );
    let session = bind_facts(&facts, &selected);
    let mut source = session.open(&mut state);
    let demand = Demand::Columns(ColumnSet(Box::new([ColumnNumber::from(0)])));
    let mut sink = store.write_filled(shape);
    write_rows(&mut source, &mut sink, Relation::TokenLink, &demand, dict)?;
    FillWriterServicePort::filled(sink)
        .map(|slot| store.bound(&slot))
        .map_err(|err| ReplayError::new(err.to_string()))
}

/// Fills one pooled local fake `function` table from `tree` and `source` via `ConnectionService`.
pub(crate) fn fill_functions(
    file: FileId,
    tree: Option<&FileColumns>,
    source_bytes: &[u8],
    store: &mut Store,
    shape: &Shape,
    dict: &mut Dictionary,
) -> Result<TestTable, ReplayError> {
    let mut state = WalkFile(file, &[], tree, source_bytes);
    let cells = ryo_relations::cells::factory::new(Off);
    let selected = ScanWalk::from(((), Off, crate::worker::dictionaries(Off), cells.clone()));
    let facts = ryo_language::connection::concepts::facts::factory::new(
        ryo_language::connection::concepts::filler_writer::factory::new(cells, Off),
        Off,
    );
    let session = bind_facts(&facts, &selected);
    let mut source = session.open(&mut state);
    let demand = Demand::Columns(ColumnSet(Box::new([
        ColumnNumber::from(0),
        ColumnNumber::from(1),
        ColumnNumber::from(2),
        ColumnNumber::from(3),
    ])));
    let mut sink = store.write_filled(shape);
    write_rows(&mut source, &mut sink, Relation::Function, &demand, dict)?;
    let render_context = RenderContext::from(String::new());
    let render = source
        .render(
            RenderRequest {
                node: Position::from(0_u32),
                context: &render_context,
            },
            dict,
        )
        .map_err(|err| ReplayError::new(err.to_string()))?;
    if !matches!(render, RenderOutcome::Unsupported(_)) {
        return Err(ReplayError::new(
            "NoSyntaxRenderer facts double unexpectedly rendered position 0",
        ));
    }
    FillWriterServicePort::filled(sink)
        .map(|slot| store.bound(&slot))
        .map_err(|err| ReplayError::new(err.to_string()))
}

/// Corpus-backed [`WalkProviderServicePort`] replaying file trees, `function`, and `token-link` rows.
pub(crate) struct ScanWalk<I, D, C, Corpus = Arc<HashMap<u32, FixtureFile>>>(
    Corpus,
    FunctionFill<I, D, C>,
    TokenLinkFill<I, C>,
);
impl<I: Instruments, D: Words, C: Clone, Corpus> From<(Corpus, I, D, C)>
    for ScanWalk<I, D, C, Corpus>
{
    fn from((corpus, instruments, dictionaries, cells): (Corpus, I, D, C)) -> Self {
        Self(
            corpus,
            FunctionFill {
                instruments: instruments.clone(),
                dictionaries,
                cells: cells.clone(),
            },
            TokenLinkFill { instruments, cells },
        )
    }
}
impl<I, D: Words<Instruments = I>, C: CellsServicePort + Send + Sync + 'static, Corpus> Fillers
    for ScanWalk<I, D, C, Corpus>
where
    I: Instruments,
    Corpus: Send + Sync + 'static,
{
    type Instruments = I;
    fn instruments(&self) -> &I {
        &self.1.instruments
    }
    type File<'f> = WalkFile<'f>;
    type Renderer = NoSyntaxRenderer;
    ryo_relations::each_relation!(fill_only_bench_relations);
    fn function(
        &self,
        file: &mut Self::File<'_>,
        words: &mut Dictionary,
        demand: &Demand,
        rows: &mut impl Rows<FunctionRow>,
    ) -> Fill {
        FillDispatch::filled(
            &mut ryo_language::fills!(@bind &self.1,rows),
            file,
            words,
            demand,
        )
    }
    fn token_link(
        &self,
        file: &mut Self::File<'_>,
        words: &mut Dictionary,
        demand: &Demand,
        rows: &mut impl Rows<TokenLinkRow>,
    ) -> Fill {
        FillDispatch::filled(
            &mut ryo_language::fills!(@bind &self.2,rows),
            file,
            words,
            demand,
        )
    }
    fn completeness(&self, _: &Self::File<'_>) -> FileCompleteness {
        FileCompleteness {
            syntax: SyntaxCompleteness::Complete,
            lexical: SyntaxCompleteness::Complete,
        }
    }
    fn coverage(&self, relation: Relation) -> Coverage {
        if matches!(relation, Relation::TokenLink | Relation::Function) {
            Coverage::Answers
        } else {
            Coverage::Absent(AbsenceCause::NoSuchConstruct)
        }
    }
    fn fills_are_complete(&self, _: &Self::File<'_>) -> FillCompleteness {
        FillCompleteness::Complete
    }
    fn named<Sink>(&self) -> NamedFills<Self, Sink>
    where
        Sink: TableFill + ?Sized,
    {
        NamedFills::Unsupported
    }
    fn notes(&self) -> FileNotes<Self> {
        FileNotes::Absent
    }
    fn spells(&self, kind: KindBits) -> TextCarriage {
        if u16::from(kind) == 0 {
            TextCarriage::Omitted
        } else {
            TextCarriage::Carries
        }
    }
    fn vocabulary(&self) -> WalkVocabulary {
        let kinds = WalkKinds(vec![
            NameText::from("root"),
            NameText::from("expr"),
            NameText::from("ident"),
        ]);
        WalkVocabulary {
            kinds,
            fields: FieldNames(vec![NameText::from("")]),
            fixed: FixedNames(vec![NameText::from("token-link")]),
        }
    }
}
/// Borrows the provider, tree writer, scratch and visitor for one file.
pub(crate) struct WalkUseCaseImpl<T>(
    /// Dependencies supplied by the walk factory.
    T,
);

impl<T> From<T> for WalkUseCaseImpl<T> {
    fn from(dependencies: T) -> Self {
        Self(dependencies)
    }
}

impl<I: Instruments, C: CellsServicePort + Send + Sync + 'static, D: Words<Instruments = I>>
    WalkProviderServicePort for ScanWalk<I, D, C>
{
    type Scratch = EmptyScratchReader;
    fn parser_scratch(&self) -> Self::Scratch {
        EmptyScratchReader
    }
    type UseCase<'a, Tree: TreeRead, V: ParsedVisitServicePort<Self> + 'a> =
        WalkUseCaseImpl<(&'a Self, &'a mut Tree, &'a mut Self::Scratch, &'a mut V)>;
    const KIND_COUNT: Count = Count(512_usize);
    fn capabilities(&self) -> &'static [OptionalCapability] {
        &[]
    }
    fn configuration_identity(&self) -> ParseConfigurationIdentity<'_> {
        ParseConfigurationIdentity::from("")
    }
    fn includes_expansions(&self, _: Relation) -> Expansions {
        Expansions::Excluded
    }
    fn named_declarations(&self) -> &'static [FileRelation] {
        &[]
    }
    fn recognizes(&self, _: SourcePath<'_>) -> Recognition {
        Recognition::Reads
    }
    fn skips(&self) -> &'static [SkippedDirectory] {
        &[]
    }
    fn source_words(&self) -> SourceWords {
        SourceWords::Undeclared
    }
    fn classify_source_words(&self, texts: &[NameText<'_>], out: &mut [WordForm]) {
        for (_, slot) in texts.iter().zip(out) {
            *slot = WordForm::NotIdentifier;
        }
    }
    fn unknown_reasons(&self) -> &'static [UnknownName] {
        &[]
    }
    fn uses_project(&self) -> ProjectUse {
        ProjectUse::Ignores
    }
}

impl<
    I: Instruments,
    D: Words<Instruments = I>,
    C: CellsServicePort + Send + Sync + 'static,
    Tree: TreeRead,
    V: ParsedVisitServicePort<ScanWalk<I, D, C>>,
> WalkUseCase
    for WalkUseCaseImpl<(
        &ScanWalk<I, D, C>,
        &mut Tree,
        &mut EmptyScratchReader,
        &mut V,
    )>
{
    fn walk(&mut self, request: WalkRequest<'_>) -> Result<(), WalkError> {
        let (provider, tree, _, visit) = &mut self.0;
        let Some(rec) = provider.0.get(&u32::from(request.file)) else {
            return Err(WalkError::Unsupported);
        };
        corpus::write_file_tree(*tree, &rec.events);
        let finished = tree.finished().as_ref();
        let raw_bytes: &[u8] = request.source.into();
        let mut state = WalkFile(request.file, &rec.links, Some(finished), raw_bytes);
        visit.visit(ParsedFile {
            tree: finished,
            request,
            model: &mut state,
        });
        Ok(())
    }
}

/// Counting [`CrossFileSinkServicePort`] recording carried `(blocks, frontiers)` during `ScanReplay`.
#[derive(Default)]
pub(crate) struct CountingSink(pub u64, pub u64);
impl<K: Instruments> CrossFileSinkServicePort<Store, K> for CountingSink {
    type Writer<'a, W>
        = CountingWriter<'a>
    where
        Self: 'a,
        W: WorkerWriteServicePort<Store = Store> + 'a;
    fn frontier(&mut self, _: FileId, _: BindingPlace, _: RequestPlace, _: CutFrontier<'_>) {
        self.1 = self.1.saturating_add(1);
    }
    fn notes(&mut self, _: FileId, _: LanguageNumber, _: Bytes) {}
    fn manifest(&mut self, _: FileId, _: ManifestText) {}
}

/// Builds one [`ScanFile`] descriptor for `(idx, path, bytes)`.
pub(crate) fn mk_scan_file<'a>(
    idx: usize,
    path: &'a str,
    bytes: &'a [u8],
    enabled: &'a [EnabledRule],
    root: &'a RootPath,
) -> ScanFile<'a> {
    let perm = ExecutablePermission::NotExecutable;
    ScanFile {
        file: FileId::from(u32::try_from(idx).unwrap_or(u32::MAX)),
        path: SourcePath::from(path),
        language: FileLanguage::Claimed(LanguageNumber::from(0)),
        read: FileRead::Available {
            bytes: FileBytes::from(bytes),
            executable: perm,
        },
        rules: EnabledRules {
            selection: SelectionNumber::from(0),
            rules: enabled,
        },
        naming: LanguageNaming::Detected,
        project: ProjectNotes::Unwanted,
        executable: Ok(perm),
        root,
    }
}

/// Count transferred blocks without persisting tables.
pub(crate) struct CountingWriter<'a>(&'a mut CountingSink);
impl<'a, W> From<(&'a mut CountingSink, W)> for CountingWriter<'a> {
    fn from((sink, _): (&'a mut CountingSink, W)) -> Self {
        Self(sink)
    }
}
impl CarryWriterServicePort<Store> for CountingWriter<'_> {
    fn carry<'t>(
        self,
        _: CarrySource<'_>,
        _: FileId,
        tables: impl IntoIterator<Item = CarryTable<'t, TestTable>>,
    ) -> Result<(), TableError>
    where
        TestTable: 't,
    {
        self.0.0 = self
            .0
            .0
            .saturating_add(u64::try_from(tables.into_iter().count()).unwrap_or(0));
        Ok(())
    }
}
/// Bind one corpus provider to the measured file policy.
fn bind_facts<'a, S, W>(facts: &'a S, worker: &'a W) -> S::Session<'a, W>
where
    S: FactsServicePort<Off>,
    W: Fillers<Instruments = Off>,
{
    S::Session::from((facts, worker))
}
/// Preserve the requested table shape and verify the fill outcome.
fn write_rows<F, T>(
    source: &mut F,
    sink: &mut T,
    relation: Relation,
    demand: &Demand,
    dict: &mut Dictionary,
) -> Result<(), ReplayError>
where
    F: FileFactsServicePort,
    T: TableFill,
{
    let answer = F::Fill::from((source, sink)).fill(relation, demand, dict);
    match answer {
        FactAnswer::Answered(_) => Ok(()),
        other @ (FactAnswer::Partial(_) | FactAnswer::Refused(_)) => Err(ReplayError::new(
            format!("incomplete corpus table: {other:?}"),
        )),
    }
}
/// Share immutable files and the selected encoder with each worker.
struct ScanWalkFactory<I, D, C>(Arc<HashMap<u32, FixtureFile>>, I, D, C);
impl<I, D, C> WalkFactoryServicePort for ScanWalkFactory<I, D, C>
where
    I: Instruments,
    D: Words<Instruments = I>,
    C: CellsServicePort + Clone + Send + Sync + 'static,
{
    type Worker = ScanWalk<I, D, C>;
    fn worker(&self) -> Self::Worker {
        ScanWalk::from((
            Arc::clone(&self.0),
            self.1.clone(),
            self.2.clone(),
            self.3.clone(),
        ))
    }
}
/// Validate a corpus grammar and select the worker-local tree reader.
pub(crate) fn corpus_numbered<I, D>(
    map: Arc<HashMap<u32, FixtureFile>>,
    kit: I,
    dictionaries: D,
    trees: impl TreesServicePort,
) -> Result<impl NumberedServicePort, ReplayError>
where
    I: Instruments,
    D: Words<Instruments = I>,
{
    let cells = ryo_relations::cells::factory::new(kit.clone());
    let table = ryo_language::author::concepts::symbol_table::factory::new(
        graph::terms(kit.clone()),
        kit.clone(),
    );
    let tokens = ryo_language::author::concepts::token_words::factory::new(table, kit.clone());
    let writers =
        ryo_language::connection::concepts::filler_writer::factory::new(cells.clone(), kit.clone());
    let visits = ryo_language::connection::concepts::parsed_file_visit::factory::new(
        ryo_language::connection::concepts::facts::factory::new(writers, kit.clone()),
        kit.clone(),
    );
    let checked = CheckedVocabulary::try_from((
        ScanWalkFactory(map, kit.clone(), dictionaries.clone(), cells),
        ryo_language::author::factory::new(dictionaries, kit.clone()),
        &kit,
    ))
    .map_err(|error| ReplayError::new(error.to_string()))?;
    let catalog = graph::relations(kit.clone());
    let description = ryo_relations::description::factory::new(kit.clone());
    Ok(ryo_language::walk::concepts::numbered::factory::new(
        checked,
        ReaderParts {
            tokens,
            trees,
            visits,
        },
        kit,
        catalog,
        description,
    ))
}

/// Reject a recovered walk in the complete-file corpus before accepting certified rows.
struct CompleteFile<'a, C>(&'a mut C);
/// The borrowed consumer and facts for one checked delivery.
struct CompleteDelivery<'a, C, F>(&'a mut C, &'a mut F);
impl<'a, C, F> From<(&'a mut C, &'a mut F)> for CompleteDelivery<'a, C, F> {
    fn from((receiver, facts): (&'a mut C, &'a mut F)) -> Self {
        Self(receiver, facts)
    }
}
impl<C: NumberedConsumer> NumberedConsumer for CompleteFile<'_, C> {
    type Session<'a, F>
        = CompleteDelivery<'a, Self, F>
    where
        Self: 'a,
        F: FileFactsServicePort + 'a;
}
impl<C: NumberedConsumer, F: FileFactsServicePort> ConsumeServicePort
    for CompleteDelivery<'_, CompleteFile<'_, C>, F>
{
    fn consume(self, file: NumberedFile<'_>, symbols: &mut Symbols) {
        let Self(delivery, facts) = self;
        assert_eq!(
            file.completeness.syntax,
            SyntaxCompleteness::Complete,
            "captured file requires complete syntax data"
        );
        assert_eq!(
            file.completeness.lexical,
            SyntaxCompleteness::Complete,
            "captured file requires complete lexical data"
        );
        C::Session::from((&mut *delivery.0, facts)).consume(file, symbols);
    }
}

/// Keep the corpus grammar but open a fresh typed reader for each captured file.
pub(crate) struct FreshReaderPerFile<'s, N>(pub(crate) &'s N);
/// One downstream consumer retained across this batch.
pub(crate) struct FreshVisit<'a, N, C>(&'a N, &'a mut C);
impl<'a, N, C> From<(&'a mut FreshReaderPerFile<'_, N>, &'a mut C)> for FreshVisit<'a, N, C> {
    fn from((reader, consumer): (&'a mut FreshReaderPerFile<'_, N>, &'a mut C)) -> Self {
        Self(reader.0, consumer)
    }
}
impl<N: NumberedServicePort, C: NumberedConsumer> VisitServicePort for FreshVisit<'_, N, C> {
    fn visit(&mut self, visit: VisitRequest<'_>, symbols: &mut Symbols) -> Result<(), WalkError> {
        let mut reader = self.0.open_typed();
        let mut complete = CompleteFile(&mut *self.1);
        let mut session = <<N::Typed<'_> as TypedReader>::Session<'_, CompleteFile<'_, C>>>::from(
            (&mut reader, &mut complete),
        );
        session.visit(visit, symbols)
    }
}
impl<N: NumberedServicePort> TypedReader for FreshReaderPerFile<'_, N> {
    fn release_tree(&mut self) {}
    type Session<'a, C>
        = FreshVisit<'a, N, C>
    where
        Self: 'a,
        C: NumberedConsumer + 'a;
}
