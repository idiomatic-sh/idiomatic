//! Shared behavioral fixtures for `idiomatic-sh-ryo-sdk` integration tests: `DemoWalk`,
//! `BetaWalk` (second language at ordinal >= 1), `ObservingProjectEngine` (cross-file project
//! relation with real `observe_entry` recording), `RecordingReport`, and `RecordingInstruments`.

use instrumentation::{Instruments, MeasurementCount, Off, OutcomeName, PointName};
use ryo::query::report::{
    ReportDelivery, ReportEntryServicePort, RoundTally, SessionReportBytes, TallyDelivery,
};
use ryo::query::{
    EntryObservation, FilePath, FixedNamesError, Glob, GlobSchema, LanguageBuild,
    LanguageConnection, LanguageName, LanguageRegistrations, ObservedEntryState, ProviderWiring,
    RootPath,
};
use ryo_language::author::concepts::symbol_table::interface::SymbolTableServicePort;
use ryo_language::author::concepts::symbol_table::types::Symbols;
use ryo_language::author::types::{
    ByteSlice, Bytes, FixedNames, ManifestName, ObservedEntries, PrimaryFileRole, ProjectEntries,
    SourcePath, SyntaxCompleteness,
};
use ryo_language::connection::concepts::fill_dispatch::interface::FillDispatchServicePort as FillDispatch;
use ryo_language::connection::concepts::fillers::interface::{
    FileNotes, FillersServicePort as Fillers, NamedFills,
};
use ryo_language::connection::concepts::fillers::types::NoSyntaxRenderer;
use ryo_language::connection::concepts::manifest::interface::{
    ManifestReader, ManifestServicePort,
};
use ryo_language::connection::concepts::manifest::types::{
    PerFileSupport, ProjectRequest, Resolved, Support,
};
use ryo_language::connection::concepts::parsed_file_visit::interface::ParsedVisitServicePort;
use ryo_language::connection::concepts::parsed_file_visit::types::ParsedFile;
use ryo_language::connection::concepts::project_rows::types::ProjectFileRows;
use ryo_language::connection::concepts::source_words::types::SourceWords;
use ryo_language::connection::concepts::vocabulary::types::{
    FieldNames, ParseConfigurationIdentity, SkippedDirectory, WalkKinds, WalkVocabulary, WordForm,
};
use ryo_language::connection::concepts::walk_engine::interface::WalkEngineServicePort;
use ryo_language::connection::errors::{ProjectError, WalkError};
use ryo_language::connection::types::{
    Coverage, FileCompleteness, FileRelation, Fill, FillCompleteness, ProjectUse, Recognition,
    WalkRequest,
};
use ryo_language::project::concepts::linked::interface::LinkedServicePort;
use ryo_language::project::concepts::project_entry::interface::ProjectEntrySource;
use ryo_language::project::concepts::provider::interface::{PerFileHandle, ProviderServicePort};
use ryo_language::project::concepts::provider::types::NoPerFileReader;
use ryo_language::walk::concepts::numbered::interface::NumberedServicePort;
use ryo_language::walk::concepts::walk_provider::interface::{
    WalkProviderServicePort, WalkServicePort,
};
use ryo_language::walk::concepts::walk_provider::types::EmptyScratchReader;
use ryo_language::{
    AbsenceCause, AnalyzedSource, CellsServicePort as _, Demand, Dictionary, Element, Expansions,
    FileColumns, FilePackage, FilePackageRow, FileSummary, Function, FunctionRow,
    InternServicePort, KindBits, ManifestDiagnostic, ModuleIdentity, ModuleIdentityRow, NameText,
    Offset, OptionalCapability, PackageDependency, Position, ProjectNamespaceMembership, Relation,
    RowsServicePort as Rows, SourceDependency, Symbol, TableFillServicePort, TextBytes,
    TextCarriage, TreeReadServicePort as TreeRead, TreesServicePort, UnknownName, WorkspaceMember,
};
use ryo_query::inbound::use_cases::query::types::SessionReportSelection;
use ryo_relations::catalog::types::Provenance;
use ryo_relations::cells::types::FileId;
use ryo_relations::description::interface::DescriptionServicePort as _;
use ryo_table::table::types::Count;
use ryo_tree::tree_read::types::FieldCode;
use std::path::Path;
use std::sync::{Arc, Mutex, PoisonError};

/// Grammar kind for the demo file root.
const KIND_ROOT: u16 = 1_u16;
/// Grammar kind for a demo function token (`fn_<name>`).
const KIND_FUNC: u16 = 2_u16;
/// Field code for a function token's name.
const FIELD_NAME: u16 = 1_u16;

/// Marker token in `.demo` source text that causes `DemoWalk` to report `SyntaxCompleteness::Incomplete`.
pub(crate) const PARTIAL_SYNTAX_MARKER: &str = "SYNTAX_ERR";

/// Relative manifest path probed by [`ObservingProjectEngine`].
pub(crate) const OBSERVED_MANIFEST_PATH: &str = "pkg/manifest.cfg";

/// Classifies identifier tokens for `DemoWalk::source_words`.
fn classify_demo_identifiers(texts: &[NameText<'_>], out: &mut [WordForm]) {
    for (text, slot) in texts.iter().zip(out.iter_mut()) {
        let raw = <&str>::from(*text);
        let is_ident = !raw.is_empty()
            && raw
                .bytes()
                .all(|byte| byte.is_ascii_alphanumeric() || byte == b'_');
        *slot = if is_ident {
            WordForm::Identifier
        } else {
            WordForm::NotIdentifier
        };
    }
}

/// Configuration for `DemoWalk` reading `.demo` files and emitting one `FunctionRow` per
/// whitespace-delimited token starting with `fn_` (or every non-marker token when `include_plain`
/// is set). Reports `SyntaxCompleteness::Incomplete` when the source contains [`PARTIAL_SYNTAX_MARKER`].
#[derive(Clone, Copy, Debug)]
pub(crate) struct DemoWalk<K = Off> {
    /// Measurement kit shared with the worker.
    pub(crate) kit: K,
    /// Parser configuration identity distinguishing two provider configurations for cache tests.
    pub(crate) config: &'static [u8; 7],
    /// When true, emits a function row even for tokens without the `fn_` prefix.
    pub(crate) include_plain: bool,
    /// Whether this walk participates in project-level relations (`ProjectUse::Reads`).
    pub(crate) uses_project: bool,
}

impl Default for DemoWalk<Off> {
    fn default() -> Self {
        Self::new(Off)
    }
}

impl<K> DemoWalk<K> {
    /// Binds the fixture to the registering edge's kit.
    pub(crate) fn new(kit: K) -> Self {
        Self {
            kit,
            config: b"demo-v1",
            include_plain: false,
            uses_project: false,
        }
    }
}

/// Per-file state lent to `DemoWalk`'s fillers.
pub(crate) struct DemoFileState<'f> {
    /// Finished syntax tree for this file.
    tree: &'f FileColumns,
    /// Stable file identifier.
    file: FileId,
    /// Raw source bytes.
    source: &'f [u8],
    /// Whether the file contained a syntax error marker.
    has_syntax_error: bool,
}

/// Filler writing `FunctionRow`s from every `KIND_FUNC` token.
#[derive(Clone)]
pub(crate) struct DemoFunctionItem<I, Words> {
    /// Measurement kit.
    pub(crate) instruments: I,
    /// Shared dictionary service.
    pub(crate) dictionaries: Words,
}

ryo_language::fills! {
    DemoFunctionItem<I, Words: InternServicePort> => Function, file<'f>(DemoFileState<'f>) |file, words, rows, kit, worker| {
        let summary = FileSummary::from(file.tree);
        let cells = ryo_relations::cells::factory::new(kit.clone());
        for idx in usize::from(summary.nodes)..usize::from(summary.elements) {
            let at = Position::from(u32::try_from(idx).unwrap_or(u32::MAX));
            let element = Element::from((file.tree, at));
            if element.kind == KindBits::from(KIND_FUNC) {
                let span = element.span;
                let start = usize::try_from(u32::from(span.start)).unwrap_or(0_usize);
                let end = usize::try_from(u32::from(span.end)).unwrap_or(start);
                let text = file.source.get(start..end).unwrap_or(&[]);
                let sym = Symbol::from(u32::from(worker.dictionaries.intern(words, TextBytes::from(text))));
                rows.write(FunctionRow {
                    id: cells.node_id(file.file, at),
                    name: sym,
                    file: file.file,
                    span,
                });
            }
        }
    }
}

/// Callback invoked per walked file during same-pool reentrancy testing.
#[derive(Clone)]
pub(crate) struct WalkHook(pub(crate) Arc<dyn Fn(&str) + Send + Sync>);

/// Test provider bound to the same dictionary service as the query workers.
#[derive(Clone)]
pub(crate) struct DemoWorker<K, Words> {
    /// Registered language settings and kit.
    pub(crate) walk: DemoWalk<K>,
    /// Function relation filler.
    pub(crate) function: DemoFunctionItem<K, Words>,
    /// Optional per-file walk callback for same-pool reentrancy testing.
    pub(crate) on_walk: Option<WalkHook>,
}

macro_rules! all_but_demo_entry {
    (function $row:ident) => {};
    ($module:ident $row:ident) => {
        ryo_language::no_fillers!(@entry $module $row);
    };
}

macro_rules! all_but_demo {
    ( $( $group:ident { $( $variant:ident $module:ident $row:ident $column:ident ; )* } )* ) => {
        $( $( all_but_demo_entry!($module $row); )* )*
    };
}

impl<K: Instruments, Words: InternServicePort<Instruments = K>> Fillers for DemoWorker<K, Words> {
    type Instruments = K;
    fn instruments(&self) -> &Self::Instruments {
        &self.walk.kit
    }
    type File<'f> = DemoFileState<'f>;
    type Renderer = NoSyntaxRenderer;
    ryo_relations::each_relation!(all_but_demo);

    fn function(
        &self,
        file: &mut Self::File<'_>,
        words: &mut Dictionary,
        demand: &Demand,
        rows: &mut impl Rows<FunctionRow>,
    ) -> Fill {
        FillDispatch::filled(
            &mut ryo_language::fills!(@bind &self.function, rows),
            file,
            words,
            demand,
        )
    }

    fn completeness(&self, file: &Self::File<'_>) -> FileCompleteness {
        let syntax = if file.has_syntax_error {
            SyntaxCompleteness::Incomplete
        } else {
            SyntaxCompleteness::Complete
        };
        FileCompleteness {
            syntax,
            lexical: SyntaxCompleteness::Complete,
        }
    }

    fn coverage(&self, relation: Relation) -> Coverage {
        if relation == Relation::Function
            || ryo_relations::description::factory::new(self.walk.kit.clone())
                .provenance_of(relation)
                == Provenance::Engine
        {
            Coverage::Answers
        } else if relation == Relation::ModuleIdentity || relation == Relation::FilePackage {
            Coverage::Elsewhere
        } else {
            Coverage::Absent(AbsenceCause::NoSuchConstruct)
        }
    }

    fn fills_are_complete(&self, _file: &Self::File<'_>) -> FillCompleteness {
        FillCompleteness::Complete
    }

    fn named<Sink>(&self) -> NamedFills<Self, Sink>
    where
        Sink: TableFillServicePort + ?Sized,
    {
        NamedFills::Unsupported
    }

    fn notes(&self) -> FileNotes<Self> {
        FileNotes::FromFile(|_, _, out| {
            *out = Bytes::default();
        })
    }

    fn spells(&self, kind: KindBits) -> TextCarriage {
        if kind == KindBits::from(KIND_FUNC) {
            TextCarriage::Carries
        } else {
            TextCarriage::Omitted
        }
    }

    fn vocabulary(&self) -> WalkVocabulary {
        WalkVocabulary {
            kinds: WalkKinds(vec![
                NameText::from("blank"),
                NameText::from("root"),
                NameText::from("function"),
            ]),
            fields: FieldNames(vec![NameText::from(""), NameText::from("name")]),
            fixed: FixedNames(vec![NameText::from("fn")]),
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

impl<K: Instruments, Words: InternServicePort<Instruments = K>> WalkProviderServicePort
    for DemoWorker<K, Words>
{
    type Scratch = EmptyScratchReader;
    fn parser_scratch(&self) -> Self::Scratch {
        EmptyScratchReader
    }
    type UseCase<'a, Tree: TreeRead, V: ParsedVisitServicePort<Self> + 'a> =
        WalkUseCaseImpl<(&'a Self, &'a mut Tree, &'a mut Self::Scratch, &'a mut V)>;
    const KIND_COUNT: Count = Count(3_usize);

    fn capabilities(&self) -> &'static [OptionalCapability] {
        &[]
    }

    fn configuration_identity(&self) -> ParseConfigurationIdentity<'_> {
        ParseConfigurationIdentity::literal(self.walk.config)
    }

    fn includes_expansions(&self, _relation: Relation) -> Expansions {
        Expansions::Excluded
    }

    fn named_declarations(&self) -> &'static [FileRelation] {
        &[]
    }

    fn recognizes(&self, path: SourcePath<'_>) -> Recognition {
        if Path::new(path.as_ref())
            .extension()
            .is_some_and(|ext| ext.eq_ignore_ascii_case("demo"))
        {
            Recognition::Reads
        } else {
            Recognition::Declines
        }
    }

    fn skips(&self) -> &'static [SkippedDirectory] {
        &[]
    }

    fn source_words(&self) -> SourceWords {
        SourceWords::Declared { columns: &[] }
    }

    fn classify_source_words(&self, texts: &[NameText<'_>], out: &mut [WordForm]) {
        classify_demo_identifiers(texts, out);
    }

    fn unknown_reasons(&self) -> &'static [UnknownName] {
        &[]
    }

    fn uses_project(&self) -> ProjectUse {
        if self.walk.uses_project {
            ProjectUse::Reads
        } else {
            ProjectUse::Ignores
        }
    }
}

impl<
    K: Instruments,
    Words: InternServicePort<Instruments = K>,
    Tree: TreeRead,
    V: ParsedVisitServicePort<DemoWorker<K, Words>>,
> WalkServicePort
    for WalkUseCaseImpl<(
        &DemoWorker<K, Words>,
        &mut Tree,
        &mut EmptyScratchReader,
        &mut V,
    )>
{
    fn walk(&mut self, request: WalkRequest<'_>) -> Result<(), WalkError> {
        let (provider, tree, _, visit) = &mut self.0;
        if let Some(hook) = &provider.on_walk {
            (hook.0)(request.path.as_ref());
        }
        let raw: &[u8] = request.source.into();
        let end = Offset::from(u32::try_from(raw.len()).unwrap_or(u32::MAX));
        let mut has_syntax_error = false;
        tree.enter_node(
            KindBits::from(KIND_ROOT),
            FieldCode::NO_FIELD,
            Offset::from(0_u32),
        );
        let mut idx = 0_usize;
        while idx < raw.len() {
            while raw.get(idx).is_some_and(u8::is_ascii_whitespace) {
                idx += 1_usize;
            }
            let start = idx;
            while raw.get(idx).is_some_and(|byte| !byte.is_ascii_whitespace()) {
                idx += 1_usize;
            }
            if let Some(token) = raw.get(start..idx)
                && !token.is_empty()
            {
                if token == PARTIAL_SYNTAX_MARKER.as_bytes() {
                    has_syntax_error = true;
                } else if provider.walk.include_plain || token.starts_with(b"fn_") {
                    tree.token(
                        KindBits::from(KIND_FUNC),
                        FieldCode::from(FIELD_NAME),
                        Offset::from(u32::try_from(start).unwrap_or(u32::MAX)),
                        Offset::from(u32::try_from(idx).unwrap_or(u32::MAX)),
                    );
                } else {
                    // Ignored non-function token.
                }
            }
        }
        tree.leave_node(end);
        let finished = tree.finished().as_ref();
        let mut state = DemoFileState {
            tree: finished,
            file: request.file,
            source: raw,
            has_syntax_error,
        };
        visit.visit(ParsedFile {
            tree: finished,
            request,
            model: &mut state,
        });
        Ok(())
    }
}

/// Per-file state for [`BetaWalk`].
pub(crate) struct BetaFileState<'f> {
    /// Finished syntax tree.
    tree: &'f FileColumns,
    /// Stable file identifier.
    file: FileId,
    /// Raw source bytes.
    source: &'f [u8],
}

/// Filler emitting `FunctionRow`s for [`BetaWalk`].
#[derive(Clone)]
struct BetaFunctionItem<I, Words> {
    /// Measurement kit.
    instruments: I,
    /// Shared dictionary service.
    dictionaries: Words,
}

ryo_language::fills! {
    BetaFunctionItem<I, Words: InternServicePort> => Function, file<'f>(BetaFileState<'f>) |file, words, rows, kit, worker| {
        let summary = FileSummary::from(file.tree);
        let cells = ryo_relations::cells::factory::new(kit.clone());
        for idx in usize::from(summary.nodes)..usize::from(summary.elements) {
            let at = Position::from(u32::try_from(idx).unwrap_or(u32::MAX));
            let element = Element::from((file.tree, at));
            if element.kind == KindBits::from(KIND_FUNC) {
                let span = element.span;
                let start = usize::try_from(u32::from(span.start)).unwrap_or(0_usize);
                let end = usize::try_from(u32::from(span.end)).unwrap_or(start);
                let text = file.source.get(start..end).unwrap_or(&[]);
                let sym = Symbol::from(u32::from(worker.dictionaries.intern(words, TextBytes::from(text))));
                rows.write(FunctionRow {
                    id: cells.node_id(file.file, at),
                    name: sym,
                    file: file.file,
                    span,
                });
            }
        }
    }
}

/// Second language walk (`beta`) recognizing `.beta` files and emitting one `FunctionRow` per
/// `beta_<name>` token, verifying multi-language registration (ordinal >= 1) in `RegisteredOpeners`.
#[derive(Clone)]
pub(crate) struct BetaWalk<Words> {
    /// Function relation filler.
    function: BetaFunctionItem<Off, Words>,
}

impl<Words: InternServicePort<Instruments = Off>> Fillers for BetaWalk<Words> {
    type Instruments = Off;
    fn instruments(&self) -> &Self::Instruments {
        &Off
    }
    type File<'f> = BetaFileState<'f>;
    type Renderer = NoSyntaxRenderer;
    ryo_relations::each_relation!(all_but_demo);

    fn function(
        &self,
        file: &mut Self::File<'_>,
        words: &mut Dictionary,
        demand: &Demand,
        rows: &mut impl Rows<FunctionRow>,
    ) -> Fill {
        FillDispatch::filled(
            &mut ryo_language::fills!(@bind &self.function, rows),
            file,
            words,
            demand,
        )
    }

    fn completeness(&self, _file: &Self::File<'_>) -> FileCompleteness {
        FileCompleteness {
            syntax: SyntaxCompleteness::Complete,
            lexical: SyntaxCompleteness::Complete,
        }
    }

    fn coverage(&self, relation: Relation) -> Coverage {
        if relation == Relation::Function
            || ryo_relations::description::factory::new(Off).provenance_of(relation)
                == Provenance::Engine
        {
            Coverage::Answers
        } else if relation == Relation::ModuleIdentity || relation == Relation::FilePackage {
            Coverage::Elsewhere
        } else {
            Coverage::Absent(AbsenceCause::NoSuchConstruct)
        }
    }

    fn fills_are_complete(&self, _file: &Self::File<'_>) -> FillCompleteness {
        FillCompleteness::Complete
    }

    fn named<Sink>(&self) -> NamedFills<Self, Sink>
    where
        Sink: TableFillServicePort + ?Sized,
    {
        NamedFills::Unsupported
    }

    fn notes(&self) -> FileNotes<Self> {
        FileNotes::FromFile(|_, _, out| {
            *out = Bytes::default();
        })
    }

    fn spells(&self, kind: KindBits) -> TextCarriage {
        if kind == KindBits::from(KIND_FUNC) {
            TextCarriage::Carries
        } else {
            TextCarriage::Omitted
        }
    }

    fn vocabulary(&self) -> WalkVocabulary {
        WalkVocabulary {
            kinds: WalkKinds(vec![
                NameText::from("blank"),
                NameText::from("root"),
                NameText::from("function"),
            ]),
            fields: FieldNames(vec![NameText::from(""), NameText::from("name")]),
            fixed: FixedNames(vec![NameText::from("beta")]),
        }
    }
}

impl<Words: InternServicePort<Instruments = Off>> WalkProviderServicePort for BetaWalk<Words> {
    type Scratch = EmptyScratchReader;
    fn parser_scratch(&self) -> Self::Scratch {
        EmptyScratchReader
    }
    type UseCase<'a, Tree: TreeRead, V: ParsedVisitServicePort<Self> + 'a> =
        WalkUseCaseImpl<(&'a Self, &'a mut Tree, &'a mut Self::Scratch, &'a mut V)>;
    const KIND_COUNT: Count = Count(3_usize);

    fn capabilities(&self) -> &'static [OptionalCapability] {
        &[]
    }

    fn configuration_identity(&self) -> ParseConfigurationIdentity<'_> {
        ParseConfigurationIdentity::literal(b"beta-v1")
    }

    fn includes_expansions(&self, _relation: Relation) -> Expansions {
        Expansions::Excluded
    }

    fn named_declarations(&self) -> &'static [FileRelation] {
        &[]
    }

    fn recognizes(&self, path: SourcePath<'_>) -> Recognition {
        if Path::new(path.as_ref())
            .extension()
            .is_some_and(|ext| ext.eq_ignore_ascii_case("beta"))
        {
            Recognition::Reads
        } else {
            Recognition::Declines
        }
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
    Words: InternServicePort<Instruments = Off>,
    Tree: TreeRead,
    V: ParsedVisitServicePort<BetaWalk<Words>>,
> WalkServicePort
    for WalkUseCaseImpl<(&BetaWalk<Words>, &mut Tree, &mut EmptyScratchReader, &mut V)>
{
    fn walk(&mut self, request: WalkRequest<'_>) -> Result<(), WalkError> {
        let (_, tree, _, visit) = &mut self.0;
        let raw: &[u8] = request.source.into();
        let end = Offset::from(u32::try_from(raw.len()).unwrap_or(u32::MAX));
        tree.enter_node(
            KindBits::from(KIND_ROOT),
            FieldCode::NO_FIELD,
            Offset::from(0_u32),
        );
        let mut idx = 0_usize;
        while idx < raw.len() {
            while raw.get(idx).is_some_and(u8::is_ascii_whitespace) {
                idx += 1_usize;
            }
            let start = idx;
            while raw.get(idx).is_some_and(|byte| !byte.is_ascii_whitespace()) {
                idx += 1_usize;
            }
            if let Some(token) = raw.get(start..idx)
                && token.starts_with(b"beta_")
            {
                tree.token(
                    KindBits::from(KIND_FUNC),
                    FieldCode::from(FIELD_NAME),
                    Offset::from(u32::try_from(start).unwrap_or(u32::MAX)),
                    Offset::from(u32::try_from(idx).unwrap_or(u32::MAX)),
                );
            }
        }
        tree.leave_node(end);
        let finished = tree.finished().as_ref();
        let mut state = BetaFileState {
            tree: finished,
            file: request.file,
            source: raw,
        };
        visit.visit(ParsedFile {
            tree: finished,
            request,
            model: &mut state,
        });
        Ok(())
    }
}

/// No-op [`LinkedServicePort`] paired with [`DemoWalk`] for file-local integration testing.
pub(crate) struct NoopProjectEngine;

impl LinkedServicePort for NoopProjectEngine {
    fn coverage(&self, _relation: Relation) -> Coverage {
        Coverage::Absent(AbsenceCause::NoSuchConstruct)
    }

    fn per_file_support(&self) -> PerFileSupport {
        PerFileSupport::Unsupported
    }

    fn per_file_relations(&self) -> &'static [Relation] {
        &[]
    }

    fn file_entries(
        &self,
        _request: &ProjectRequest<'_>,
        _file: FileId,
        _bytes: &Bytes,
        _entries: &mut ProjectEntries,
    ) {
    }

    fn file_rows(
        &self,
        _request: &ProjectRequest<'_>,
        _file: FileId,
        _bytes: &Bytes,
        _observed: &ObservedEntries,
        _symbols: &mut Symbols,
        _rows: &mut ProjectFileRows,
    ) -> Result<Resolved, ProjectError> {
        Err(ProjectError::Unsupported)
    }

    fn manifest_names(&self) -> &'static [ManifestName] {
        &[]
    }

    fn primary_role(&self, _path: SourcePath<'_>) -> PrimaryFileRole {
        PrimaryFileRole::Source
    }

    fn project(
        &self,
        _request: &ProjectRequest<'_>,
        _symbols: &mut Symbols,
        _out: &mut ProjectFileRows,
    ) -> Result<Resolved, ProjectError> {
        Ok(Resolved::default())
    }

    fn project_entries(&self, _request: &ProjectRequest<'_>, _entries: &mut ProjectEntries) {}
}

/// Cross-file [`LinkedServicePort`] that observes [`OBSERVED_MANIFEST_PATH`] on disk and emits one
/// `FilePackageRow` per `.demo` file if and only if that manifest file exists.
pub(crate) struct ObservingProjectEngine;

impl LinkedServicePort for ObservingProjectEngine {
    fn coverage(&self, relation: Relation) -> Coverage {
        if relation == Relation::FilePackage {
            Coverage::Answers
        } else {
            Coverage::Absent(AbsenceCause::NoSuchConstruct)
        }
    }

    fn per_file_support(&self) -> PerFileSupport {
        PerFileSupport::Unsupported
    }

    fn per_file_relations(&self) -> &'static [Relation] {
        &[]
    }

    fn file_entries(
        &self,
        _request: &ProjectRequest<'_>,
        _file: FileId,
        _bytes: &Bytes,
        _entries: &mut ProjectEntries,
    ) {
    }

    fn file_rows(
        &self,
        _request: &ProjectRequest<'_>,
        _file: FileId,
        _bytes: &Bytes,
        _observed: &ObservedEntries,
        _symbols: &mut Symbols,
        _rows: &mut ProjectFileRows,
    ) -> Result<Resolved, ProjectError> {
        Err(ProjectError::Unsupported)
    }

    fn manifest_names(&self) -> &'static [ManifestName] {
        &[]
    }

    fn primary_role(&self, _path: SourcePath<'_>) -> PrimaryFileRole {
        PrimaryFileRole::Source
    }

    fn project(
        &self,
        request: &ProjectRequest<'_>,
        _symbols: &mut Symbols,
        out: &mut ProjectFileRows,
    ) -> Result<Resolved, ProjectError> {
        let receipt: Vec<EntryObservation> = request.observed_entries.as_ref().to_vec();
        let manifest_present = receipt.iter().any(|obs| {
            obs.path.as_ref() == OBSERVED_MANIFEST_PATH && obs.state == ObservedEntryState::File
        });
        if manifest_present {
            for (idx, path) in request.files.iter().enumerate() {
                if Path::new(path.as_ref())
                    .extension()
                    .is_some_and(|ext| ext.eq_ignore_ascii_case("demo"))
                {
                    let file_id = FileId::from(u32::try_from(idx).unwrap_or(u32::MAX));
                    Rows::<FilePackageRow>::write(
                        out,
                        FilePackageRow {
                            path: file_id,
                            package: FileId::from(0_u32),
                        },
                    );
                }
            }
        }
        Ok(Resolved {
            observed_entries: receipt,
            ..Resolved::default()
        })
    }

    fn project_entries(&self, _request: &ProjectRequest<'_>, entries: &mut ProjectEntries) {
        entries
            .0
            .push(FilePath::from(String::from(OBSERVED_MANIFEST_PATH)));
    }
}

/// Builds a `Glob` from raw pattern text.
pub(crate) fn glob_of(pattern: &str) -> Result<Glob, String> {
    Glob::try_from(GlobSchema::from(String::from(pattern))).map_err(|err| err.to_string())
}

/// Converts a filesystem path into a [`RootPath`] for cache skip tests.
pub(crate) fn root_path(path: &Path) -> RootPath {
    RootPath::from(path.to_string_lossy().into_owned())
}

/// Registers `DemoWalk` into a fresh [`LanguageRegistrations`] bundle.
pub(crate) fn demo_registrations<K>(
    walk: DemoWalk<K>,
) -> Result<
    LanguageRegistrations<
        K,
        impl InternServicePort<Instruments = K>,
        impl TreesServicePort,
        impl SymbolTableServicePort + Clone + Send + Sync + 'static,
        impl WalkEngineServicePort + 'static,
        impl LinkedServicePort + 'static,
    >,
    String,
>
where
    K: Instruments,
{
    demo_registrations_inner(walk, None)
}

/// Registers `DemoWalk` with a per-file walk hook for same-Rayon-pool reentrancy testing.
pub(crate) fn demo_registrations_with_hook<K, H>(
    walk: DemoWalk<K>,
    hook: H,
) -> Result<
    LanguageRegistrations<
        K,
        impl InternServicePort<Instruments = K>,
        impl TreesServicePort,
        impl SymbolTableServicePort + Clone + Send + Sync + 'static,
        impl WalkEngineServicePort + 'static,
        impl LinkedServicePort + 'static,
    >,
    String,
>
where
    K: Instruments,
    H: Fn(&str) + Send + Sync + 'static,
{
    demo_registrations_inner(walk, Some(WalkHook(Arc::new(hook))))
}

/// Shared registration helper for `DemoWalk` with an optional walk callback.
fn demo_registrations_inner<K>(
    walk: DemoWalk<K>,
    on_walk: Option<WalkHook>,
) -> Result<
    LanguageRegistrations<
        K,
        impl InternServicePort<Instruments = K>,
        impl TreesServicePort,
        impl SymbolTableServicePort + Clone + Send + Sync + 'static,
        impl WalkEngineServicePort + 'static,
        impl LinkedServicePort + 'static,
    >,
    String,
>
where
    K: Instruments,
{
    let DemoWalk {
        kit,
        config,
        include_plain,
        uses_project,
    } = walk;
    let (bundle, _ordinal) = LanguageRegistrations::instrumented(kit)
        .with_walk(
            LanguageName::from(String::from("demo")),
            LanguageBuild::from(String::from("0.1.0")),
            move |worker_kit, dictionaries| {
                let worker_kit = worker_kit.clone();
                let words = dictionaries.clone();
                let hook = on_walk.clone();
                move || DemoWorker {
                    walk: DemoWalk {
                        kit: worker_kit.clone(),
                        config,
                        include_plain,
                        uses_project,
                    },
                    function: DemoFunctionItem {
                        instruments: worker_kit.clone(),
                        dictionaries: words.clone(),
                    },
                    on_walk: hook.clone(),
                }
            },
            |_| NoopProjectEngine,
        )
        .map_err(|err| err.to_string())?;
    Ok(bundle)
}

/// Cross-file [`LinkedServicePort`] emitting per-file `ModuleIdentityRow`s (`BadMod` vs `good_mod`)
/// to prove `BindingSlice::FileSlice` executes 100% inside `Scan` with zero cross-file handover.
pub(crate) struct ModuleIdProjectEngine;

impl LinkedServicePort for ModuleIdProjectEngine {
    fn coverage(&self, relation: Relation) -> Coverage {
        if relation == Relation::ModuleIdentity {
            Coverage::Answers
        } else {
            Coverage::Absent(AbsenceCause::NoSuchConstruct)
        }
    }

    fn per_file_support(&self) -> PerFileSupport {
        PerFileSupport::Unsupported
    }

    fn per_file_relations(&self) -> &'static [Relation] {
        &[]
    }

    fn file_entries(
        &self,
        _request: &ProjectRequest<'_>,
        _file: FileId,
        _bytes: &Bytes,
        _entries: &mut ProjectEntries,
    ) {
    }

    fn file_rows(
        &self,
        _request: &ProjectRequest<'_>,
        _file: FileId,
        _bytes: &Bytes,
        _observed: &ObservedEntries,
        _symbols: &mut Symbols,
        _rows: &mut ProjectFileRows,
    ) -> Result<Resolved, ProjectError> {
        Err(ProjectError::Unsupported)
    }

    fn manifest_names(&self) -> &'static [ManifestName] {
        &[]
    }

    fn primary_role(&self, _path: SourcePath<'_>) -> PrimaryFileRole {
        PrimaryFileRole::Source
    }

    fn project(
        &self,
        request: &ProjectRequest<'_>,
        symbols: &mut Symbols,
        out: &mut ProjectFileRows,
    ) -> Result<Resolved, ProjectError> {
        let terms = ryo_relations::terms::factory::new(
            Off,
            ryo_relations::terms::collections::vocabularies::declaration_kind::factory::new(Off),
            ryo_relations::terms::collections::vocabularies::parameter_kind::factory::new(Off),
            ryo_relations::terms::collections::vocabularies::value_kind::factory::new(Off),
            ryo_relations::terms::collections::vocabularies::mapping_kind::factory::new(Off),
            ryo_relations::terms::collections::vocabularies::dependency_kind::factory::new(Off),
            ryo_relations::terms::collections::vocabularies::dependency_origin::factory::new(Off),
        );
        let sym_table = ryo_language::author::concepts::symbol_table::factory::new(terms, Off);
        for (idx, path) in request.files.iter().enumerate() {
            if Path::new(path.as_ref())
                .extension()
                .is_some_and(|ext| ext.eq_ignore_ascii_case("demo"))
            {
                let mod_name = if path.as_ref().contains("bad") {
                    "BadMod"
                } else {
                    "good_mod"
                };
                let intern = |tbl: &mut Symbols, text: &str| {
                    sym_table.intern_derived(tbl, ByteSlice::from(&[][..]), NameText::from(text))
                };
                Rows::<ModuleIdentityRow>::write(
                    out,
                    ModuleIdentityRow {
                        file: FileId::from(u32::try_from(idx).unwrap_or(u32::MAX)),
                        path: intern(symbols, path.as_ref()),
                        module_name: intern(symbols, mod_name),
                        package_name: intern(symbols, "pkg"),
                        package_root_name: intern(symbols, "pkg"),
                    },
                );
            }
        }
        Ok(Resolved::default())
    }

    fn project_entries(&self, _request: &ProjectRequest<'_>, _entries: &mut ProjectEntries) {}
}

/// Registers `DemoWalk` paired with [`ObservingProjectEngine`] for cross-file & B1 tests.
pub(crate) fn observing_demo_registrations<K>(
    kit: K,
) -> Result<
    LanguageRegistrations<
        K,
        impl InternServicePort<Instruments = K>,
        impl TreesServicePort,
        impl SymbolTableServicePort + Clone + Send + Sync + 'static,
        impl WalkEngineServicePort + 'static,
        impl LinkedServicePort + 'static,
    >,
    String,
>
where
    K: Instruments,
{
    let DemoWalk {
        kit,
        config,
        include_plain,
        uses_project,
    } = DemoWalk {
        uses_project: true,
        ..DemoWalk::new(kit)
    };
    let (bundle, _ordinal) = LanguageRegistrations::instrumented(kit)
        .with_walk(
            LanguageName::from(String::from("demo")),
            LanguageBuild::from(String::from("0.1.0")),
            move |worker_kit, dictionaries| {
                let kit_inner = worker_kit.clone();
                let words = dictionaries.clone();
                move || DemoWorker {
                    walk: DemoWalk {
                        kit: kit_inner.clone(),
                        config,
                        include_plain,
                        uses_project,
                    },
                    function: DemoFunctionItem {
                        instruments: kit_inner.clone(),
                        dictionaries: words.clone(),
                    },
                    on_walk: None,
                }
            },
            |_| ObservingProjectEngine,
        )
        .map_err(|err| err.to_string())?;
    Ok(bundle)
}

/// Registers `DemoWalk` paired with [`ModuleIdProjectEngine`] for `FileSlice` per-file proof tests.
pub(crate) fn module_id_demo_registrations<K>(
    kit: K,
) -> Result<
    LanguageRegistrations<
        K,
        impl InternServicePort<Instruments = K>,
        impl TreesServicePort,
        impl SymbolTableServicePort + Clone + Send + Sync + 'static,
        impl WalkEngineServicePort + 'static,
        impl LinkedServicePort + 'static,
    >,
    String,
>
where
    K: Instruments,
{
    let DemoWalk {
        kit,
        config,
        include_plain,
        uses_project,
    } = DemoWalk {
        uses_project: true,
        ..DemoWalk::new(kit)
    };
    let (bundle, _ordinal) = LanguageRegistrations::instrumented(kit)
        .with_walk(
            LanguageName::from(String::from("demo")),
            LanguageBuild::from(String::from("0.1.0")),
            move |worker_kit, dictionaries| {
                let kit_inner = worker_kit.clone();
                let words = dictionaries.clone();
                move || DemoWorker {
                    walk: DemoWalk {
                        kit: kit_inner.clone(),
                        config,
                        include_plain,
                        uses_project,
                    },
                    function: DemoFunctionItem {
                        instruments: kit_inner.clone(),
                        dictionaries: words.clone(),
                    },
                    on_walk: None,
                }
            },
            |_| ModuleIdProjectEngine,
        )
        .map_err(|err| err.to_string())?;
    Ok(bundle)
}

/// Registers both `demo` (ordinal 0) and `beta` (ordinal 1) into one [`LanguageRegistrations`]
/// bundle.
pub(crate) fn multi_language_registrations() -> Result<
    LanguageRegistrations<
        Off,
        impl InternServicePort<Instruments = Off>,
        impl TreesServicePort,
        impl SymbolTableServicePort + Clone + Send + Sync + 'static,
        impl WalkEngineServicePort + 'static,
        impl LinkedServicePort + 'static,
    >,
    String,
> {
    let (bundle, demo_ord) = LanguageRegistrations::instrumented(Off)
        .with_walk(
            LanguageName::from(String::from("demo")),
            LanguageBuild::from(String::from("0.1.0")),
            |_, dictionaries| {
                let words = dictionaries.clone();
                move || DemoWorker {
                    walk: DemoWalk::default(),
                    function: DemoFunctionItem {
                        instruments: Off,
                        dictionaries: words.clone(),
                    },
                    on_walk: None,
                }
            },
            |_| NoopProjectEngine,
        )
        .map_err(|err| err.to_string())?;
    let (bundle, beta_ord) = bundle
        .with_walk(
            LanguageName::from(String::from("beta")),
            LanguageBuild::from(String::from("0.1.0")),
            |_, dictionaries| {
                let words = dictionaries.clone();
                move || BetaWalk {
                    function: BetaFunctionItem {
                        instruments: Off,
                        dictionaries: words.clone(),
                    },
                }
            },
            |_| NoopProjectEngine,
        )
        .map_err(|err| err.to_string())?;
    assert_eq!(
        u32::from(demo_ord),
        0_u32,
        "first language ordinal must be 0"
    );
    assert_eq!(
        u32::from(beta_ord),
        1_u32,
        "second language ordinal must be 1"
    );
    Ok(bundle)
}

/// Local recording [`ReportEntryServicePort`] capturing every [`RoundTally`] delivered per round.
#[derive(Clone, Default)]
pub(crate) struct RecordingReport {
    /// Ordered list of recorded round tallies.
    pub(crate) rounds: Arc<Mutex<Vec<RoundTally>>>,
}

impl RecordingReport {
    /// Returns a snapshot of all recorded rounds.
    pub(crate) fn snapshot(&self) -> Vec<RoundTally> {
        self.rounds
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }
}

impl ReportEntryServicePort for RecordingReport {
    fn report(&self, tally: &RoundTally) -> ReportDelivery {
        self.rounds
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push(tally.clone());
        ReportDelivery::Forwarded
    }

    fn render_lines(&self) -> SessionReportBytes {
        SessionReportBytes::default()
    }

    fn session_report_selection(&self) -> SessionReportSelection {
        SessionReportSelection::Off
    }

    fn tally_delivery(&self) -> TallyDelivery {
        TallyDelivery::Deliver
    }
}

/// Local recording measurement kit capturing completed points and `(point, outcome)` pairs.
#[derive(Clone, Default)]
pub(crate) struct RecordingInstruments {
    /// Recorded completed point names.
    pub(crate) completed: Arc<Mutex<Vec<String>>>,
    /// Recorded `(point, outcome)` pairs.
    pub(crate) outcomes: Arc<Mutex<Vec<(String, String)>>>,
    /// Recorded `(point, count_name, value)` measurements.
    pub(crate) counts: Arc<Mutex<Vec<(String, String, u64)>>>,
}

impl RecordingInstruments {
    /// Drains and returns all recorded `(point, outcome)` pairs so far.
    pub(crate) fn take_outcomes(&self) -> Vec<(String, String)> {
        let mut guard = self.outcomes.lock().unwrap_or_else(PoisonError::into_inner);
        std::mem::take(&mut *guard)
    }

    /// Counts occurrences of completed `point` name so far.
    pub(crate) fn count_completed(&self, point: &str) -> usize {
        self.completed
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .iter()
            .filter(|name| name.as_str() == point)
            .count()
    }

    /// Sums recorded measurement values for `(point, count_name)` so far.
    pub(crate) fn sum_count(&self, point: &str, count_name: &str) -> u64 {
        self.counts
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .iter()
            .filter(|(pt, cname, _)| pt.as_str() == point && cname.as_str() == count_name)
            .map(|(_, _, val)| *val)
            .sum()
    }
}

impl Instruments for RecordingInstruments {
    type Start = PointName;

    fn enter(&self, point: PointName) -> Self::Start {
        point
    }

    fn leave(&self, start: Self::Start, counts: &[MeasurementCount]) {
        let pt = String::from(<&str>::from(start));
        if !counts.is_empty() {
            let mut guard = self.counts.lock().unwrap_or_else(PoisonError::into_inner);
            for count in counts {
                guard.push((
                    pt.clone(),
                    String::from(<&str>::from(count.name)),
                    u64::from(count.value),
                ));
            }
        }
        self.completed
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push(pt);
    }

    fn outcome(&self, point: PointName, outcome: OutcomeName) {
        self.outcomes
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push((
                String::from(<&str>::from(point)),
                String::from(<&str>::from(outcome)),
            ));
    }
}

/// Minimal no-manifest [`ProviderServicePort`] for exercising `ryo_language::link!` through
/// [`ProviderWiring`].
struct NoopProjectProvider;

impl ProviderServicePort for NoopProjectProvider {
    type Derived = ();
    type PerFile = NoPerFileReader;

    fn per_file(&self) -> PerFileHandle<'_, Self::PerFile> {
        PerFileHandle::Unsupported
    }

    fn receipt<'a>(&'a self, _observed: &'a ObservedEntries) -> &'a [EntryObservation] {
        &[]
    }

    fn manifests(&self) -> &'static [ManifestName] {
        &[]
    }

    fn primary_role(&self, _path: SourcePath<'_>) -> PrimaryFileRole {
        PrimaryFileRole::Source
    }

    fn entry_source(&self) -> ProjectEntrySource<'_, Self> {
        ProjectEntrySource::Absent
    }

    fn resolve(
        &self,
        _request: &ProjectRequest<'_>,
    ) -> Result<Resolved<Self::Derived>, ProjectError> {
        Ok(Resolved {
            observed_entries: Vec::new(),
            refused: Vec::new(),
            unlisted: Vec::new(),
            consulted: Vec::new(),
            derived: (),
        })
    }

    fn package_dependency<Worker>(
        &self,
    ) -> Support<ManifestReader<PackageDependency, Self::Derived, Worker>>
    where
        Worker: ManifestServicePort,
    {
        Support::from(AbsenceCause::NoManifests)
    }

    fn workspace_member<Worker>(
        &self,
    ) -> Support<ManifestReader<WorkspaceMember, Self::Derived, Worker>>
    where
        Worker: ManifestServicePort,
    {
        Support::from(AbsenceCause::NoManifests)
    }

    fn file_package<Worker>(&self) -> Support<ManifestReader<FilePackage, Self::Derived, Worker>>
    where
        Worker: ManifestServicePort,
    {
        Support::from(AbsenceCause::NoManifests)
    }

    fn analyzed_source<Worker>(
        &self,
    ) -> Support<ManifestReader<AnalyzedSource, Self::Derived, Worker>>
    where
        Worker: ManifestServicePort,
    {
        Support::from(AbsenceCause::NoManifests)
    }

    fn manifest_diagnostic<Worker>(
        &self,
    ) -> Support<ManifestReader<ManifestDiagnostic, Self::Derived, Worker>>
    where
        Worker: ManifestServicePort,
    {
        Support::from(AbsenceCause::NoManifests)
    }

    fn module_identity<Worker>(
        &self,
    ) -> Support<ManifestReader<ModuleIdentity, Self::Derived, Worker>>
    where
        Worker: ManifestServicePort,
    {
        Support::from(AbsenceCause::NoManifests)
    }

    fn source_dependency<Worker>(
        &self,
    ) -> Support<ManifestReader<SourceDependency, Self::Derived, Worker>>
    where
        Worker: ManifestServicePort,
    {
        Support::from(AbsenceCause::NoManifests)
    }

    fn project_namespace_membership<Worker>(
        &self,
    ) -> Support<ManifestReader<ProjectNamespaceMembership, Self::Derived, Worker>>
    where
        Worker: ManifestServicePort,
    {
        Support::from(AbsenceCause::NoManifests)
    }
}

/// Builds a real `DemoWorker` [`LanguageConnection`] through `ryo_language::link!` and the public
/// [`ProviderWiring`] API (matching how external callers wire official `ryo_<lang>::factory::new`).
pub(crate) fn build_demo_connection<K, Words, Trees, Syms>(
    wiring: &ProviderWiring<K, Words, Trees, Syms>,
    name: &str,
) -> Result<
    LanguageConnection<
        impl NumberedServicePort + 'static + use<K, Words, Trees, Syms>,
        impl LinkedServicePort + 'static + use<K, Words, Trees, Syms>,
    >,
    FixedNamesError,
>
where
    K: Instruments,
    Words: InternServicePort<Instruments = K>,
    Trees: TreesServicePort,
    Syms: SymbolTableServicePort + Clone + Send + Sync + 'static,
{
    let registrar = wiring.registrar();
    let kit = wiring.kit().clone();
    let words = wiring.dictionaries().clone();
    let make_worker = move || DemoWorker {
        walk: DemoWalk::new(kit.clone()),
        function: DemoFunctionItem {
            instruments: kit.clone(),
            dictionaries: words.clone(),
        },
        on_walk: None,
    };
    ryo_language::link!(
        name,
        walk: make_worker,
        project: NoopProjectProvider,
        dictionaries: wiring.dictionaries().clone(),
        cells: wiring.cells(),
        catalog: wiring.catalog(),
        description: wiring.description(),
        instruments: wiring.kit().clone(),
        register: &registrar,
    )
}
