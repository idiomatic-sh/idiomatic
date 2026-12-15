//! Shared behavioral fixtures for `idiomatic-sh-ryo-sdk` integration tests: `DemoWalk`,
//! `BetaWalk` (second language at ordinal >= 1), `ObservingProjectEngine` (cross-file project
//! relation with real `observe_entry` recording), `CountingScheduler`, `RecordingReport`, and
//! `RecordingInstruments`.

use instrumentation::{Instruments, MeasurementCount, Off, OutcomeName, PointName};
use ryo::query::report::{RoundTally, SessionReportOutboundPort};
use ryo::query::{
    EntryObservation, FilePath, Glob, LanguageName, LanguageRegistrations, ObservedEntryState,
    SchedulerError, SchedulerOutboundPort,
};
use ryo_language::author::types::RootPath;
use ryo_language::walk::interface::{WalkProviderServicePort, WalkUseCase};
use ryo_language::{
    AbsenceCause, ByteSlice, Bytes, Cells as _, CellsService, Coverage, Demand, Dictionary,
    Element, Expansions, FieldNames, FileColumns, FileCompleteness, FilePackageRow, FileRelation,
    FileSummary, Fill, FillCompleteness, Fillers, FixedNames, Function, FunctionRow,
    IdentifierTest, KindBits, LanguageBuild, ManifestName, NameText, ObservedEntries, Offset,
    OptionalCapability, ParseConfigurationIdentity, Position, PrimaryFileRole, ProjectEngine,
    ProjectEntries, ProjectError, ProjectFileRows, ProjectRequest, ProjectUse, Recognition,
    Relation, Resolved, Rows, SkippedDirectory, SourcePath, SourceWords, Symbol,
    SyntaxCompleteness, TextBytes, TextCarriage, TreeRead, UnknownName, WalkError, WalkKinds,
    WalkRequest, WalkVocabulary, WordForm,
};
use ryo_query::GlobSchema;
use ryo_query::outbound::scheduler::types::{JobCount, JobNumber, Spread};
use ryo_relations::{
    DescriptionService, catalog::types::Provenance, cells::types::FileId,
    description::interface::Description as _,
};
use ryo_table::table::types::Count;
use ryo_tree::tree_read::types::FieldCode;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, PoisonError};

/// Grammar kind for the demo file root.
const KIND_ROOT: u16 = 1_u16;
/// Grammar kind for a demo function token (`fn_<name>`).
const KIND_FUNC: u16 = 2_u16;
/// Field code for a function token's name.
const FIELD_NAME: u16 = 1_u16;

/// Marker token in `.demo` source text that causes `DemoWalk` to report `SyntaxCompleteness::Partial`.
pub(crate) const PARTIAL_SYNTAX_MARKER: &str = "SYNTAX_ERR";

/// Relative manifest path probed by [`ObservingProjectEngine`].
pub(crate) const OBSERVED_MANIFEST_PATH: &str = "pkg/manifest.cfg";

/// Minimal identifier character classifier for `DemoWalk`.
struct DemoIdentifiers;

impl IdentifierTest for DemoIdentifiers {
    fn classify(&self, texts: &[NameText<'_>], out: &mut [WordForm]) {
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
}

/// Static identifier classifier referenced by `DemoWalk::source_words`.
static DEMO_IDENTIFIERS: DemoIdentifiers = DemoIdentifiers;

/// Local `WalkProviderServicePort` reading `.demo` files and emitting one `FunctionRow` per
/// whitespace-delimited token starting with `fn_` (or every non-marker token when `include_plain`
/// is set). Reports `SyntaxCompleteness::Partial` when the source contains [`PARTIAL_SYNTAX_MARKER`].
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

/// Test provider bound to the same dictionary service as the query workers.
pub(crate) struct DemoWorker<K, Words> {
    /// Registered language settings and kit.
    pub(crate) walk: DemoWalk<K>,
    /// Interns the function names emitted by this worker.
    pub(crate) dictionaries: Words,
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
struct DemoFunctionItem<'a, K, Words> {
    instruments: &'a K,
    dictionaries: &'a Words,
}

impl<K: Instruments, Words: ryo_language::Dictionaries<Instruments = K>> ryo_language::FillItem
    for DemoFunctionItem<'_, K, Words>
{
    type Instruments = K;
    type Relation = Function;
    type File<'f> = <DemoWorker<K, Words> as Fillers>::File<'f>;

    ryo_language::fills! {
        method DemoFunctionItem, self, instruments = self.instruments;
        fn fill(
            file: &mut Self::File<'_>,
            words: &mut Dictionary,
            rows: &mut impl Rows<FunctionRow>,
        ) {
        // These fixtures publish one segment, with all tokens following the nodes.
        let summary = FileSummary::from(file.tree);
        for idx in usize::from(summary.nodes)..usize::from(summary.elements) {
            let at = Position::from(u32::try_from(idx).unwrap_or(u32::MAX));
            let element = Element::from((file.tree, at));
            if element.kind == KindBits::from(KIND_FUNC)
            {
                let span = element.span;
                let start = usize::try_from(u32::from(span.start)).unwrap_or(0_usize);
                let end = usize::try_from(u32::from(span.end)).unwrap_or(start);
                let text = file.source.get(start..end).unwrap_or(&[]);
                let sym = Symbol::from(u32::from(self.dictionaries.intern(words, TextBytes::from(text))));
                rows.write(FunctionRow {
                    id: CellsService.node_id(file.file, at),
                    name: sym,
                    file: file.file,
                    span,
                });
            }
        }
        }
    }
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

impl<K: Instruments, Words: ryo_language::Dictionaries<Instruments = K>> Fillers
    for DemoWorker<K, Words>
{
    type Instruments = K;
    fn instruments(&self) -> &Self::Instruments {
        &self.walk.kit
    }
    type File<'f> = DemoFileState<'f>;
    type Renderer = ryo_language::NoSyntaxRenderer;
    ryo_language::each_relation!(all_but_demo);

    fn function(
        &self,
        file: &mut Self::File<'_>,
        words: &mut Dictionary,
        demand: &Demand,
        rows: &mut impl Rows<FunctionRow>,
    ) -> Fill {
        ryo_language::FillDispatch::filled(
            &DemoFunctionItem {
                dictionaries: &self.dictionaries,
                instruments: &self.walk.kit,
            },
            file,
            words,
            demand,
            rows,
        )
    }

    fn completeness(file: &Self::File<'_>) -> FileCompleteness {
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
            || DescriptionService.provenance_of(relation) == Provenance::Engine
        {
            Coverage::Answers
        } else if relation == Relation::ModuleIdentity || relation == Relation::FilePackage {
            Coverage::Elsewhere
        } else {
            Coverage::Absent(AbsenceCause::NoSuchConstruct)
        }
    }

    fn fills_are_complete(_file: &Self::File<'_>) -> FillCompleteness {
        FillCompleteness::Complete
    }

    fn named<Sink>() -> ryo_language::NamedFills<Self, Sink>
    where
        Sink: ryo_language::TableFill + ?Sized,
    {
        ryo_language::NamedFills::Unsupported
    }

    fn notes() -> ryo_language::FileNotes<Self> {
        ryo_language::FileNotes::FromFile(|_, out| {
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

impl<K: Instruments, Words: ryo_language::Dictionaries<Instruments = K>> WalkProviderServicePort
    for DemoWorker<K, Words>
{
    type Scratch = ();
    type UseCase<'a, Tree: TreeRead, V: ryo_language::ParsedVisitServicePort<Self> + 'a> =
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
        if std::path::Path::new(path.as_ref())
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
        SourceWords::Declared {
            identifier: |texts, out| DEMO_IDENTIFIERS.classify(texts, out),
            columns: &[],
        }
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
    Words: ryo_language::Dictionaries<Instruments = K>,
    Tree: TreeRead,
    V: ryo_language::ParsedVisitServicePort<DemoWorker<K, Words>>,
> WalkUseCase for WalkUseCaseImpl<(&DemoWorker<K, Words>, &mut Tree, &mut (), &mut V)>
{
    fn walk(&mut self, request: WalkRequest<'_>) -> Result<(), WalkError> {
        let (provider, tree, (), visit) = &mut self.0;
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
        visit.visit(ryo_language::ParsedFile {
            tree: finished,
            request,
            model: &mut state,
        });
        Ok(())
    }
}

/// Second language walk (`beta`) recognizing `.beta` files and emitting one `FunctionRow` per
/// `beta_<name>` token, verifying multi-language registration (ordinal >= 1) in `RegisteredOpeners`.
#[derive(Clone, Copy, Default)]
pub(crate) struct BetaWalk<Words>(Words);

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
struct BetaFunctionItem<'a, Words> {
    instruments: &'a Off,
    dictionaries: &'a Words,
}

impl<Words: ryo_language::Dictionaries<Instruments = Off>> ryo_language::FillItem
    for BetaFunctionItem<'_, Words>
{
    type Instruments = Off;
    type Relation = Function;
    type File<'f> = <BetaWalk<Words> as Fillers>::File<'f>;

    ryo_language::fills! {
        method BetaFunctionItem, self, instruments = self.instruments;
        fn fill(
            file: &mut Self::File<'_>,
            words: &mut Dictionary,
            rows: &mut impl Rows<FunctionRow>,
        ) {
        // These fixtures publish one segment, with all tokens following the nodes.
        let summary = FileSummary::from(file.tree);
        for idx in usize::from(summary.nodes)..usize::from(summary.elements) {
            let at = Position::from(u32::try_from(idx).unwrap_or(u32::MAX));
            let element = Element::from((file.tree, at));
            if element.kind == KindBits::from(KIND_FUNC)
            {
                let span = element.span;
                let start = usize::try_from(u32::from(span.start)).unwrap_or(0_usize);
                let end = usize::try_from(u32::from(span.end)).unwrap_or(start);
                let text = file.source.get(start..end).unwrap_or(&[]);
                let sym = Symbol::from(u32::from(self.dictionaries.intern(words, TextBytes::from(text))));
                rows.write(FunctionRow {
                    id: CellsService.node_id(file.file, at),
                    name: sym,
                    file: file.file,
                    span,
                });
            }
        }
        }
    }
}

impl<Words: ryo_language::Dictionaries<Instruments = Off>> Fillers for BetaWalk<Words> {
    type Instruments = Off;
    fn instruments(&self) -> &Self::Instruments {
        &Off
    }
    type File<'f> = BetaFileState<'f>;
    type Renderer = ryo_language::NoSyntaxRenderer;
    ryo_language::each_relation!(all_but_demo);

    fn function(
        &self,
        file: &mut Self::File<'_>,
        words: &mut Dictionary,
        demand: &Demand,
        rows: &mut impl Rows<FunctionRow>,
    ) -> Fill {
        ryo_language::FillDispatch::filled(
            &BetaFunctionItem {
                dictionaries: &self.0,
                instruments: &Off,
            },
            file,
            words,
            demand,
            rows,
        )
    }

    fn completeness(_file: &Self::File<'_>) -> FileCompleteness {
        FileCompleteness {
            syntax: SyntaxCompleteness::Complete,
            lexical: SyntaxCompleteness::Complete,
        }
    }

    fn coverage(&self, relation: Relation) -> Coverage {
        if relation == Relation::Function
            || DescriptionService.provenance_of(relation) == Provenance::Engine
        {
            Coverage::Answers
        } else if relation == Relation::ModuleIdentity || relation == Relation::FilePackage {
            Coverage::Elsewhere
        } else {
            Coverage::Absent(AbsenceCause::NoSuchConstruct)
        }
    }

    fn fills_are_complete(_file: &Self::File<'_>) -> FillCompleteness {
        FillCompleteness::Complete
    }

    fn named<Sink>() -> ryo_language::NamedFills<Self, Sink>
    where
        Sink: ryo_language::TableFill + ?Sized,
    {
        ryo_language::NamedFills::Unsupported
    }

    fn notes() -> ryo_language::FileNotes<Self> {
        ryo_language::FileNotes::FromFile(|_, out| {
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

impl<Words: ryo_language::Dictionaries<Instruments = Off>> WalkProviderServicePort
    for BetaWalk<Words>
{
    type Scratch = ();
    type UseCase<'a, Tree: TreeRead, V: ryo_language::ParsedVisitServicePort<Self> + 'a> =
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
        if std::path::Path::new(path.as_ref())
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

    fn unknown_reasons(&self) -> &'static [UnknownName] {
        &[]
    }

    fn uses_project(&self) -> ProjectUse {
        ProjectUse::Ignores
    }
}

impl<
    Words: ryo_language::Dictionaries<Instruments = Off>,
    Tree: TreeRead,
    V: ryo_language::ParsedVisitServicePort<BetaWalk<Words>>,
> WalkUseCase for WalkUseCaseImpl<(&BetaWalk<Words>, &mut Tree, &mut (), &mut V)>
{
    fn walk(&mut self, request: WalkRequest<'_>) -> Result<(), WalkError> {
        let (_, tree, (), visit) = &mut self.0;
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
        visit.visit(ryo_language::ParsedFile {
            tree: finished,
            request,
            model: &mut state,
        });
        Ok(())
    }
}

/// No-op [`ProjectEngine`] paired with [`DemoWalk`] for file-local integration testing.
pub(crate) struct NoopProjectEngine;

impl ProjectEngine for NoopProjectEngine {
    fn coverage(&self, _relation: Relation) -> Coverage {
        Coverage::Absent(AbsenceCause::NoSuchConstruct)
    }

    fn per_file_support(&self) -> ryo_language::PerFileSupport {
        ryo_language::PerFileSupport::Unsupported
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
        _symbols: &mut ryo_language::Symbols,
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
        _symbols: &mut ryo_language::Symbols,
        _out: &mut ProjectFileRows,
    ) -> Result<Resolved, ProjectError> {
        Ok(Resolved::default())
    }

    fn project_entries(&self, _request: &ProjectRequest<'_>, _entries: &mut ProjectEntries) {}
}

/// Cross-file [`ProjectEngine`] that observes [`OBSERVED_MANIFEST_PATH`] on disk and emits one
/// `FilePackageRow` per `.demo` file if and only if that manifest file exists.
pub(crate) struct ObservingProjectEngine;

impl ProjectEngine for ObservingProjectEngine {
    fn coverage(&self, relation: Relation) -> Coverage {
        if relation == Relation::FilePackage {
            Coverage::Answers
        } else {
            Coverage::Absent(AbsenceCause::NoSuchConstruct)
        }
    }

    fn per_file_support(&self) -> ryo_language::PerFileSupport {
        ryo_language::PerFileSupport::Unsupported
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
        _symbols: &mut ryo_language::Symbols,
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
        _symbols: &mut ryo_language::Symbols,
        out: &mut ProjectFileRows,
    ) -> Result<Resolved, ProjectError> {
        let receipt: Vec<EntryObservation> = request.observed_entries.as_slice().to_vec();
        let manifest_present = receipt.iter().any(|obs| {
            obs.path.as_ref() == OBSERVED_MANIFEST_PATH && obs.state == ObservedEntryState::File
        });
        if manifest_present {
            for (idx, path) in request.files.iter().enumerate() {
                if std::path::Path::new(path.as_ref())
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
pub(crate) fn root_path(path: &std::path::Path) -> RootPath {
    RootPath::from(path.to_string_lossy().into_owned())
}

/// Registers `DemoWalk` into a fresh [`LanguageRegistrations`] bundle.
pub(crate) fn demo_registrations<K>(
    walk: DemoWalk<K>,
) -> Result<
    LanguageRegistrations<
        K,
        impl ryo_language::Dictionaries<Instruments = K>,
        impl ryo_tree::trees::interface::TreesServicePort,
    >,
    String,
>
where
    K: Instruments,
{
    let mut bundle = LanguageRegistrations::instrumented(walk.kit);
    let _ordinal = bundle
        .register_walk(
            LanguageName::from(String::from("demo")),
            LanguageBuild::from(String::from("0.1.0")),
            |kit, dictionaries| {
                move || DemoWorker {
                    dictionaries: dictionaries.clone(),
                    walk: DemoWalk {
                        kit: kit.clone(),
                        ..walk
                    },
                }
            },
            |_| NoopProjectEngine,
        )
        .map_err(|err| err.to_string())?;
    Ok(bundle)
}

/// Cross-file [`ProjectEngine`] emitting per-file `ModuleIdentityRow`s (`BadMod` vs `good_mod`)
/// to prove `BindingSlice::FileSlice` executes 100% inside `Scan` with zero cross-file handover.
pub(crate) struct ModuleIdProjectEngine;

impl ProjectEngine for ModuleIdProjectEngine {
    fn coverage(&self, relation: Relation) -> Coverage {
        if relation == Relation::ModuleIdentity {
            Coverage::Answers
        } else {
            Coverage::Absent(AbsenceCause::NoSuchConstruct)
        }
    }

    fn per_file_support(&self) -> ryo_language::PerFileSupport {
        ryo_language::PerFileSupport::Unsupported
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
        _symbols: &mut ryo_language::Symbols,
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
        symbols: &mut ryo_language::Symbols,
        out: &mut ProjectFileRows,
    ) -> Result<Resolved, ProjectError> {
        use ryo_language::{ModuleIdentityRow, SymbolTable as _, SymbolTableService};

        for (idx, path) in request.files.iter().enumerate() {
            if std::path::Path::new(path.as_ref())
                .extension()
                .is_some_and(|ext| ext.eq_ignore_ascii_case("demo"))
            {
                let mod_name = if path.as_ref().contains("bad") {
                    "BadMod"
                } else {
                    "good_mod"
                };
                let intern = |tbl: &mut ryo_language::Symbols, text: &str| {
                    SymbolTableService.intern_derived(
                        tbl,
                        ByteSlice::from(&[][..]),
                        NameText::from(text),
                    )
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
        impl ryo_language::Dictionaries<Instruments = K>,
        impl ryo_tree::trees::interface::TreesServicePort,
    >,
    String,
>
where
    K: Instruments,
{
    let walk = DemoWalk {
        uses_project: true,
        ..DemoWalk::new(kit)
    };
    let mut bundle = LanguageRegistrations::instrumented(walk.kit);
    let _ordinal = bundle
        .register_walk(
            LanguageName::from(String::from("demo")),
            LanguageBuild::from(String::from("0.1.0")),
            |worker_kit, dictionaries| {
                move || DemoWorker {
                    dictionaries: dictionaries.clone(),
                    walk: DemoWalk {
                        kit: worker_kit.clone(),
                        ..walk
                    },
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
        impl ryo_language::Dictionaries<Instruments = K>,
        impl ryo_tree::trees::interface::TreesServicePort,
    >,
    String,
>
where
    K: Instruments,
{
    let walk = DemoWalk {
        uses_project: true,
        ..DemoWalk::new(kit)
    };
    let mut bundle = LanguageRegistrations::instrumented(walk.kit);
    let _ordinal = bundle
        .register_walk(
            LanguageName::from(String::from("demo")),
            LanguageBuild::from(String::from("0.1.0")),
            |worker_kit, dictionaries| {
                move || DemoWorker {
                    dictionaries: dictionaries.clone(),
                    walk: DemoWalk {
                        kit: worker_kit.clone(),
                        ..walk
                    },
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
        impl ryo_language::Dictionaries<Instruments = Off>,
        impl ryo_tree::trees::interface::TreesServicePort,
    >,
    String,
> {
    let mut bundle = LanguageRegistrations::instrumented(Off);
    let demo_ord = bundle
        .register_walk(
            LanguageName::from(String::from("demo")),
            LanguageBuild::from(String::from("0.1.0")),
            |_, dictionaries| {
                move || DemoWorker {
                    dictionaries: dictionaries.clone(),
                    walk: DemoWalk::default(),
                }
            },
            |_| NoopProjectEngine,
        )
        .map_err(|err| err.to_string())?;
    let beta_ord = bundle
        .register_walk(
            LanguageName::from(String::from("beta")),
            LanguageBuild::from(String::from("0.1.0")),
            |_, dictionaries| move || BetaWalk(dictionaries.clone()),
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

/// Local counting [`SchedulerOutboundPort`] running every job inline while tallying spreads and owner calls.
#[derive(Clone, Default)]
pub(crate) struct CountingScheduler {
    /// Total jobs executed through `spread`.
    pub(crate) jobs: Arc<AtomicUsize>,
    /// Total `spread` calls invoked.
    pub(crate) spread_calls: Arc<AtomicUsize>,
    /// Total callbacks executed through `on_owner`.
    pub(crate) owner_calls: Arc<AtomicUsize>,
}

impl SchedulerOutboundPort for CountingScheduler {
    fn spread<J, T, F>(&self, jobs: Vec<J>, work: F) -> Result<Spread<T>, SchedulerError>
    where
        J: Send,
        T: Send,
        F: Fn(JobNumber, J) -> T + Sync,
    {
        let _prev_spread = self.spread_calls.fetch_add(1_usize, Ordering::Relaxed);
        let mut values = Vec::with_capacity(jobs.len());
        for (idx, job) in jobs.into_iter().enumerate() {
            let _prev_jobs = self.jobs.fetch_add(1_usize, Ordering::Relaxed);
            let num = JobNumber::from(u32::try_from(idx).unwrap_or(u32::MAX));
            values.push(work(num, job));
        }
        Ok(Spread { values })
    }

    fn on_owner<T, F>(&self, work: F) -> Result<T, SchedulerError>
    where
        T: Send,
        F: FnOnce() -> T + Send,
    {
        let _prev = self.owner_calls.fetch_add(1_usize, Ordering::Relaxed);
        Ok(work())
    }

    fn spread_workers<T, F>(&self, limit: JobCount, work: F) -> Result<Spread<T>, SchedulerError>
    where
        T: Send,
        F: Fn(JobNumber, JobCount) -> T + Sync,
    {
        let active = u32::from(limit).min(1_u32);
        let share = JobCount::from(active);
        let slots = vec![share; usize::try_from(active).unwrap_or(0_usize)];
        self.spread(slots, work)
    }
}

/// Local recording [`SessionReportOutboundPort`] capturing every [`RoundTally`] delivered per round.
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

impl SessionReportOutboundPort for RecordingReport {
    fn round(&self, tally: &RoundTally) {
        self.rounds
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push(tally.clone());
    }
}

/// Local recording measurement kit capturing completed points and `(point, outcome)` pairs.
#[derive(Clone, Default)]
pub(crate) struct RecordingInstruments {
    /// Recorded completed point names.
    pub(crate) completed: Arc<Mutex<Vec<String>>>,
    /// Recorded `(point, outcome)` pairs.
    pub(crate) outcomes: Arc<Mutex<Vec<(String, String)>>>,
}

impl RecordingInstruments {
    /// Drains and returns all recorded `(point, outcome)` pairs so far.
    pub(crate) fn take_outcomes(&self) -> Vec<(String, String)> {
        let mut guard = self.outcomes.lock().unwrap_or_else(PoisonError::into_inner);
        std::mem::take(&mut *guard)
    }
}

impl Instruments for RecordingInstruments {
    type Start = PointName;

    fn enter(&self, point: PointName) -> Self::Start {
        point
    }

    fn leave(&self, start: Self::Start, _counts: &[MeasurementCount]) {
        self.completed
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push(String::from(<&str>::from(start)));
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
