//! engine's walk workload.

use crate::corpus::{FixtureFile, write_file_tree};
use crate::fake_store::{Store, TestTable};
use instrumentation::{Instruments, Off};
use ryo_engine::{
    BindingPlace, CarrySource, CarryTable, CrossFileSink, CutFrontier, EnabledRule, EnabledRules,
    ExecutablePermission, FileBytes, FileLanguage, FileRead, FileRefusal, FileTablesRequest,
    HostTables, ProjectFileRead, ProjectNotes, ProjectTables, RequestPlace, ScanFile,
    SelectionNumber, WitnessAvailability,
};
use ryo_language::connection::concepts::vocabulary::types::{
    FieldNames, ParseConfigurationIdentity, SkippedDirectory, WalkKinds,
};
use ryo_language::walk::interface::{WalkProviderServicePort, WalkUseCase};
use ryo_language::{
    AbsenceCause, Bytes, Cells as _, CellsService, Coverage, Demand, ElementForm, Expansions,
    FactSource as _, FileCompleteness, FilePath, FileProject, FileRelation, FileTree,
    FileTreeWriter, Fill, FillCompleteness, FillItem, Fillers, FixedNames, Function, FunctionRow,
    KindBits, LanguageNaming, LanguageNumber, ManifestName, ManifestText, NameText, NoteRequest,
    ObservedEntries, ObservedEntryState, OptionalCapability, PrimaryFileRole, ProjectEngine,
    ProjectEntries, ProjectError, ProjectFileRows, ProjectRequest, ProjectSearchScope, ProjectUse,
    Recognition, Relation, RenderContext, RenderRequest, Resolved, RootPath, Rows, SourcePath,
    SourceWords, Symbol, Symbols, SyntaxCompleteness, TableFill, TextBytes, TextCarriage,
    TokenLink, TokenLinkRow, TreeRead as _, UnknownName, WalkError, WalkRequest, WalkVocabulary,
};
use ryo_operators::{ColumnSet, FileBuffers, HostedNumber};
use ryo_relations::cells::types::FileId;
use ryo_replay::ReplayError;
use ryo_symbols::intern::interface::InternServicePort as Words;
use ryo_symbols::intern::types::Dictionary;
use ryo_table::{table::{types::{ByteSpan, Count, Offset, Position}, schema::{ColumnNumber, Shape}, errors::TableError}, worker_tables::interface::WorkerTablesServicePort as _};
use ryo_tree::tree_write;
use std::collections::HashMap;
use std::path::Path;
use std::sync::Arc;

/// Shared undeclared project search scope for empty observations.
pub(crate) const UNDECLARED_SCOPE: ProjectSearchScope = ProjectSearchScope::Undeclared;

/// Project engine result alias keeping trait signatures concise.
type ProjRes = Result<Resolved, ProjectError>;

/// Empty `HostTables`, `FileProject`, `ProjectTables`, and `ProjectEngine` double.
#[derive(Clone, Copy, Default)]
pub(crate) struct EmptyHost;
impl HostTables for EmptyHost {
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
    fn witness<W>(
        &self,
        _: Relation,
        _: SourcePath<'_>,
        _: FileId,
        _: &mut Dictionary,
        _: &mut W,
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
impl ProjectEngine for EmptyHost {
    fn coverage(&self, _: Relation) -> Coverage {
        Coverage::Absent(AbsenceCause::NoSuchConstruct)
    }
    fn per_file_support(&self) -> ryo_language::PerFileSupport {
        ryo_language::PerFileSupport::Unsupported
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
pub(crate) struct WalkFile<'f, I>(FileId, &'f [(u32, u32)], Option<&'f FileTree<I>>, &'f [u8]);
/// Function filler for [`ScanWalk`] emitting one [`FunctionRow`] per token in the corpus tree.
struct FunctionFill<'a, I, D>(&'a I, &'a D);
impl<I: Instruments, D: Words<Instruments = I>> FillItem for FunctionFill<'_, I, D> {
    type Instruments = I;
    type File<'f> = WalkFile<'f, I>;
    type Relation = Function;
    ryo_language::fills! {
        method FunctionFill, self, kit = self.0;
        fn fill(
            file: &mut Self::File<'_>,
            words: &mut Dictionary,
            rows: &mut impl Rows<FunctionRow>,
        ) {
            let Some(tree) = file.2 else {
                return;
            };
            let empty = Symbol::from(u32::from(self.1.intern(words,TextBytes::from(b"".as_slice()))));
            let count = usize::from(ryo_tree::tree_read::types::FileSummary::from(tree).elements);
            for pos_idx in 0_usize..count {
                let pos = Position::from(u32::try_from(pos_idx).unwrap_or(u32::MAX));
                if tree.form_of(pos) != ElementForm::Token {
                    continue;
                }
                let span = ryo_tree::tree_read::types::Element::from((tree, pos)).span;
                let start = usize::try_from(u32::from(span.start)).unwrap_or(usize::MAX);
                let end = usize::try_from(u32::from(span.end)).unwrap_or(usize::MAX);
                let name = file.3.get(start..end).map_or(empty, |slice| {
                    Symbol::from(u32::from(self.1.intern(words,TextBytes::from(slice))))
                });
                rows.write(FunctionRow {
                    id: CellsService.node_id(file.0, pos),
                    name,
                    file: file.0,
                    span,
                });
            }
        }
    }
}
/// Token-link filler for [`ScanWalk`].
struct TokenLinkFill<'a, I>(&'a I);
impl<I: Instruments> FillItem for TokenLinkFill<'_, I> {
    type Instruments = I;
    type File<'f> = WalkFile<'f, I>;
    type Relation = TokenLink;
    ryo_language::fills! {
        method TokenLinkFill, self, kit = self.0;
        fn fill(
            file: &mut Self::File<'_>,
            _words: &mut Dictionary,
            rows: &mut impl Rows<TokenLinkRow>,
        ) {
            for &(src, dst) in file.1 {
                let (source, target) = (
                    CellsService.node_id(file.0, Position::from(src)),
                    CellsService.node_id(file.0, Position::from(dst)),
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
        }
    }
}

/// Fills one pooled local fake `token-link` table via `ConnectionService`.
pub(crate) fn fill_token_links(
    file: FileId,
    links: &[(u32, u32)],
    store: &mut Store,
    shape: &Shape,
    dict: &mut Dictionary,
) -> Result<TestTable, ReplayError> {
    let mut state = WalkFile(file, links, None, &[]);
    let selected = ScanWalk((), Off, ryo_symbols::factory::new(Off));
    let mut source = ryo_language::connection::factory::new(&selected, &mut state);
    let demand = Demand::Columns(ColumnSet(Box::new([ColumnNumber::from(0)])));
    let mut sink = store.write_filled(shape);
    let _answer = source.fill(Relation::TokenLink, &demand, dict, &mut sink);
    store
        .filled(sink)
        .map(|slot| store.bound(&slot))
        .map_err(|err| ReplayError::new(err.to_string()))
}

/// Fills one pooled local fake `function` table from `tree` and `source` via `ConnectionService`.
pub(crate) fn fill_functions(
    file: FileId,
    tree: Option<&FileTree<Off>>,
    source_bytes: &[u8],
    store: &mut Store,
    shape: &Shape,
    dict: &mut Dictionary,
) -> Result<TestTable, ReplayError> {
    let mut state = WalkFile(file, &[], tree, source_bytes);
    let selected = ScanWalk((), Off, ryo_symbols::factory::new(Off));
    let mut source = ryo_language::connection::factory::new(&selected, &mut state);
    let demand = Demand::Columns(ColumnSet(Box::new([
        ColumnNumber::from(0),
        ColumnNumber::from(1),
        ColumnNumber::from(2),
        ColumnNumber::from(3),
    ])));
    let mut sink = store.write_filled(shape);
    let _answer = source.fill(Relation::Function, &demand, dict, &mut sink);
    let render_context = RenderContext::from(String::new());
    let _render = source.render(
        RenderRequest {
            node: Position::from(0_u32),
            context: &render_context,
        },
        dict,
    );
    store
        .filled(sink)
        .map(|slot| store.bound(&slot))
        .map_err(|err| ReplayError::new(err.to_string()))
}

/// Corpus-backed [`WalkProviderServicePort`] replaying file trees, `function`, and `token-link` rows.
#[derive(Clone)]
pub(crate) struct ScanWalk<I, D, Corpus = Arc<HashMap<u32, FixtureFile>>>(pub Corpus, pub I, pub D);
impl<I, D: Words<Instruments = I>, Corpus> Fillers for ScanWalk<I, D, Corpus>
where
    I: Instruments,
    Corpus: Send + Sync + 'static,
{
    type Instruments = I;
    fn instruments(&self) -> &Self::Instruments {
        &self.1
    }
    type File<'f> = WalkFile<'f, I>;
    type Renderer = ryo_language::NoSyntaxRenderer;
    ryo_relations::each_relation!(fill_only_bench_relations);
    fn function(
        &self,
        file: &mut Self::File<'_>,
        words: &mut Dictionary,
        demand: &Demand,
        rows: &mut impl Rows<FunctionRow>,
    ) -> Fill {
        ryo_language::FillDispatch::filled(
            &FunctionFill(self.instruments(), &self.2),
            file,
            words,
            demand,
            rows,
        )
    }
    fn token_link(
        &self,
        file: &mut Self::File<'_>,
        words: &mut Dictionary,
        demand: &Demand,
        rows: &mut impl Rows<TokenLinkRow>,
    ) -> Fill {
        ryo_language::FillDispatch::filled(
            &TokenLinkFill(self.instruments()),
            file,
            words,
            demand,
            rows,
        )
    }
    fn completeness(_: &Self::File<'_>) -> FileCompleteness {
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
    fn fills_are_complete(_: &Self::File<'_>) -> FillCompleteness {
        FillCompleteness::Complete
    }
    fn named<Sink>() -> ryo_language::NamedFills<Self, Sink>
    where
        Sink: TableFill + ?Sized,
    {
        ryo_language::NamedFills::Unsupported
    }
    fn notes() -> ryo_language::FileNotes<Self> {
        ryo_language::FileNotes::Absent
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

impl<I: Instruments, D: Words<Instruments = I>> WalkProviderServicePort for ScanWalk<I, D> {
    type Scratch = ();
    type UseCase<'a, 'tree: 'a, V: ryo_language::ParsedVisitServicePort<Self> + 'a> =
        WalkUseCaseImpl<(
            &'a Self,
            &'a mut FileTreeWriter<'tree, I>,
            &'a mut Self::Scratch,
            &'a mut V,
        )>;
    const KIND_COUNT: Count =
        ryo_table::table::types::wrap_count(512_usize);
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
    V: ryo_language::ParsedVisitServicePort<ScanWalk<I, D>>,
> WalkUseCase for WalkUseCaseImpl<(&ScanWalk<I, D>, &mut FileTreeWriter<'_, I>, &mut (), &mut V)>
{
    fn walk(&mut self, request: WalkRequest<'_>) -> Result<(), WalkError> {
        let (provider, tree, (), visit) = &mut self.0;
        let Some(rec) = provider.0.get(&u32::from(request.file)) else {
            return Err(WalkError::Unsupported);
        };
        write_file_tree(tree, &rec.events);
        let finished = tree_write::service::finished(tree);
        let raw_bytes: &[u8] = request.source.into();
        let mut state = WalkFile(request.file, &rec.links, Some(finished), raw_bytes);
        visit.visit(ryo_language::ParsedFile {
            tree: finished,
            request,
            model: &mut state,
        });
        Ok(())
    }
}

/// Counting [`CrossFileSink`] recording carried `(blocks, frontiers)` during `ScanReplay`.
#[derive(Default)]
pub(crate) struct CountingSink(pub u64, pub u64);
impl<K: Instruments> CrossFileSink<Store, K> for CountingSink {
    fn carry<'t>(
        &mut self,
        _: CarrySource<'_>,
        _: &mut FileBuffers<Store>,
        _: FileId,
        tables: impl IntoIterator<Item = CarryTable<'t, TestTable>>,
    ) -> Result<(), TableError>
    where
        TestTable: 't,
    {
        self.0 = self
            .0
            .saturating_add(u64::try_from(tables.into_iter().count()).unwrap_or(0));
        Ok(())
    }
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
    obs: &'a EmptyHost,
    root: &'a RootPath,
) -> ScanFile<'a, EmptyHost, EmptyHost> {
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
        observe: obs,
        project_tables: &[],
        project: ProjectNotes::Unwanted,
        executable: Ok(perm),
        root,
    }
}
