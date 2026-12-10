//! Shared behavioral fixtures for `idiomatic-sh-ryo-sdk` integration tests: a local `WalkUseCase`
//! provider, a local counting `SchedulerPort`, and a local recording `Instruments` adapter.

use instrumentation::{Instruments, MeasurementCount, Off, OutcomeName, PointName};
use ryo::query::{
    FixedNamesError, Glob, GlobSchema, LanguageName, LanguageRegistrations, SchedulerError,
    SchedulerPort,
};
use ryo_language::author::types::RootPath;
use ryo_language::walk::interface::WalkUseCase;
use ryo_language::{
    AbsenceCause, ByteSlice, Bytes, Cells as _, CellsService, Connection as _, ConnectionService,
    Coverage, Demand, Dictionary, ElementForm, Expansions, FieldNames, FileCompleteness, FileFacts,
    FileRelation, FileRows, FileTree, FileTreeWriter, FileVisit, Fill, FillCompleteness, Fillers,
    FixedNames, Function, FunctionRow, IdentifierTest, Intern as _, KindBits, LanguageBuild,
    LanguageNaming, LanguageRegistration as _, ManifestName, NO_FIELD, NameText, NamedRequest,
    NumberedWalk, ObservedEntries, Offset, OptionalCapability, ParseConfigurationIdentity,
    Position, PrimaryFileRole, ProjectEngine, ProjectEntries, ProjectError, ProjectFileRows,
    ProjectRequest, ProjectUse, Recognition, Relation, RelationNeeds, RenderOutcome, RenderRequest,
    Resolved, Rows, SkippedDirectory, SourcePath, SourceWords, Symbol, SyntaxCompleteness,
    TableFill, TextBytes, TextCarriage, TreeRead as _, TreeWrite as _, UnknownName, WalkError,
    WalkKinds, WalkRequest, WalkVocabulary, WordForm,
};
use ryo_query::outbound::scheduler::types::{JobNumber, Spread};
use ryo_relations::{Description as _, DescriptionService, FileId, Provenance, RowWriter};
use ryo_table::Count;
use ryo_tree::FieldCode;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, PoisonError};

/// Grammar kind for the demo file root.
const KIND_ROOT: u16 = 1_u16;
/// Grammar kind for a demo function token (`fn_<name>`).
const KIND_FUNC: u16 = 2_u16;
/// Field code for a function token's name.
const FIELD_NAME: u16 = 1_u16;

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

/// Local `WalkUseCase` provider reading `.demo` files and emitting one `FunctionRow` per
/// whitespace-delimited token starting with `fn_` (or every token when `include_plain` is set).
#[derive(Clone, Copy, Debug)]
pub(crate) struct DemoWalk {
    /// Parser configuration identity distinguishing two provider configurations for cache tests.
    pub(crate) config: &'static [u8; 7],
    /// When true, emits a function row even for tokens without the `fn_` prefix.
    pub(crate) include_plain: bool,
}

impl Default for DemoWalk {
    fn default() -> Self {
        Self {
            config: b"demo-v1",
            include_plain: false,
        }
    }
}

/// Per-file state lent to `DemoWalk`'s fillers.
pub(crate) struct DemoFileState<'f> {
    /// Finished syntax tree for this file.
    tree: &'f FileTree,
    /// Stable file identifier.
    file: FileId,
    /// Raw source bytes.
    source: &'f [u8],
}

/// Filler writing `FunctionRow`s from every `KIND_FUNC` token.
struct DemoFunctionItem;

ryo_language::fills! {
    DemoFunctionItem => Function, walk(DemoWalk) |file, words, rows| {
        for idx in 0_usize..usize::from(file.tree.element_count()) {
            let at = Position::from(u32::try_from(idx).unwrap_or(u32::MAX));
            if file.tree.form_of(at) == ElementForm::Token
                && file.tree.kind_of(at) == KindBits::from(KIND_FUNC)
            {
                let span = file.tree.span_of(at);
                let start = usize::try_from(u32::from(span.start)).unwrap_or(0_usize);
                let end = usize::try_from(u32::from(span.end)).unwrap_or(start);
                let text = file.source.get(start..end).unwrap_or(&[]);
                let sym = Symbol::from(u32::from(words.intern(TextBytes::from(text))));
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

impl Fillers for DemoWalk {
    type File<'f> = DemoFileState<'f>;
    ryo_language::each_relation!(all_but_demo);

    fn function(
        file: &mut Self::File<'_>,
        words: &mut Dictionary,
        demand: &Demand,
        rows: &mut impl Rows<FunctionRow>,
    ) -> Fill {
        ConnectionService.filled::<DemoFunctionItem>(file, words, demand, rows)
    }

    fn completeness(_file: &Self::File<'_>) -> FileCompleteness {
        FileCompleteness {
            syntax: SyntaxCompleteness::Complete,
            lexical: SyntaxCompleteness::Complete,
        }
    }

    fn coverage(relation: Relation) -> Coverage {
        if relation == Relation::Function
            || DescriptionService.provenance_of(relation) == Provenance::Engine
        {
            Coverage::Answers
        } else {
            Coverage::Absent(AbsenceCause::NoSuchConstruct)
        }
    }

    fn fills_are_complete(_file: &mut Self::File<'_>) -> FillCompleteness {
        FillCompleteness::Complete
    }

    fn named(
        _file: &mut Self::File<'_>,
        request: NamedRequest<'_, '_>,
        _out: &mut [&mut dyn TableFill],
    ) -> Vec<Result<FileRows, WalkError>> {
        request
            .relations
            .iter()
            .map(|_| Err(WalkError::Unsupported))
            .collect()
    }

    fn notes(
        _file: &mut Self::File<'_>,
        _tree: &FileTree,
        _source: ByteSlice<'_>,
        out: &mut Bytes,
    ) {
        *out = Bytes::default();
    }

    fn render(
        _file: &mut Self::File<'_>,
        _request: RenderRequest<'_>,
        _words: &mut Dictionary,
    ) -> Result<RenderOutcome, WalkError> {
        Ok(RenderOutcome::NotApplicable)
    }

    fn spells(kind: KindBits) -> TextCarriage {
        if kind == KindBits::from(KIND_FUNC) {
            TextCarriage::Carries
        } else {
            TextCarriage::Omitted
        }
    }

    fn vocabulary() -> WalkVocabulary {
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

impl WalkUseCase for DemoWalk {
    type Scratch = ();
    const KIND_COUNT: Count = ryo_table::table::service::count_from_le_bytes(3_usize.to_le_bytes());

    fn capabilities(&self) -> &'static [OptionalCapability] {
        &[]
    }

    fn configuration_identity(&self) -> ParseConfigurationIdentity<'_> {
        ParseConfigurationIdentity::literal(self.config)
    }

    fn includes_expansions(&self, _relation: Relation) -> Expansions {
        Expansions::Excluded
    }

    fn named_declarations(&self) -> &'static [FileRelation] {
        &[]
    }

    fn recognizes(&self, path: SourcePath<'_>, _naming: LanguageNaming) -> Recognition {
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
            identifier: &DEMO_IDENTIFIERS,
            columns: &[],
        }
    }

    fn unknown_reasons(&self) -> &'static [UnknownName] {
        &[]
    }

    fn uses_project(&self) -> ProjectUse {
        ProjectUse::Ignores
    }

    fn walk(
        &self,
        request: WalkRequest<'_>,
        _needs: RelationNeeds<'_>,
        tree: &mut FileTreeWriter<'_>,
        _scratch: &mut Self::Scratch,
        visit: &mut impl FileVisit,
    ) -> Result<(), WalkError> {
        let raw: &[u8] = request.source.into();
        let end = Offset::from(u32::try_from(raw.len()).unwrap_or(u32::MAX));
        tree.enter_node(KindBits::from(KIND_ROOT), NO_FIELD, Offset::from(0_u32));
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
                && (self.include_plain || token.starts_with(b"fn_"))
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
        let finished = ryo_tree::tree_write::service::finished(tree);
        let mut state = DemoFileState {
            tree: finished,
            file: request.file,
            source: raw,
        };
        let mut facts = ConnectionService.file_source::<Self, Off>(&mut state, &Off);
        visit.visit(FileFacts {
            file: request.file,
            path: request.path,
            tree: finished,
            source: request.source,
            facts: &mut facts,
        });
        Ok(())
    }
}

/// No-op [`ProjectEngine`] paired with [`DemoWalk`] for integration testing.
struct NoopProjectEngine;

impl ProjectEngine for NoopProjectEngine {
    fn coverage(&self, _relation: Relation) -> Coverage {
        Coverage::Absent(AbsenceCause::NoSuchConstruct)
    }

    fn file_entries(
        &self,
        _request: &ProjectRequest,
        _file: FileId,
        _bytes: &Bytes,
        _entries: &mut ProjectEntries,
    ) {
    }

    fn file_rows(
        &self,
        _request: &ProjectRequest,
        _file: FileId,
        _bytes: &Bytes,
        _observed: &ObservedEntries,
        _symbols: &mut ryo_language::Symbols,
        _rows: &mut ProjectFileRows,
    ) -> Result<Resolved, ProjectError> {
        Ok(Resolved::default())
    }

    fn manifest_names(&self) -> &'static [ManifestName] {
        &[]
    }

    fn primary_role(&self, _path: SourcePath<'_>) -> PrimaryFileRole {
        PrimaryFileRole::Source
    }

    fn project(
        &self,
        _request: &ProjectRequest,
        _symbols: &mut ryo_language::Symbols,
        _out: &mut dyn RowWriter,
    ) -> Result<Resolved, ProjectError> {
        Ok(Resolved::default())
    }

    fn project_entries(&self, _request: &ProjectRequest, _entries: &mut ProjectEntries) {}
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
    walk: DemoWalk,
) -> Result<LanguageRegistrations<K>, FixedNamesError>
where
    K: Instruments,
{
    let mut bundle = LanguageRegistrations::<K>::default();
    let numbered = NumberedWalk::new(walk, Off)?;
    let _ordinal = bundle.register(
        LanguageName::from(String::from("demo")),
        LanguageBuild::from(String::from("0.1.0")),
        numbered,
        NoopProjectEngine,
    );
    Ok(bundle)
}

/// Local counting [`SchedulerPort`] running every job inline while tallying spreads and owner calls.
#[derive(Clone, Default)]
pub(crate) struct CountingScheduler {
    /// Total jobs executed through `spread`.
    pub(crate) jobs: Arc<AtomicUsize>,
    /// Total callbacks executed through `on_owner`.
    pub(crate) owner_calls: Arc<AtomicUsize>,
}

impl SchedulerPort for CountingScheduler {
    fn spread<J, T, F>(&self, jobs: Vec<J>, work: F) -> Result<Spread<T>, SchedulerError>
    where
        J: Send,
        T: Send,
        F: Fn(JobNumber, J) -> T + Sync,
    {
        let mut values = Vec::with_capacity(jobs.len());
        for (idx, job) in jobs.into_iter().enumerate() {
            let _prev = self.jobs.fetch_add(1_usize, Ordering::Relaxed);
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
}

/// Local recording measurement kit capturing completed points and outcomes.
#[derive(Clone, Default)]
pub(crate) struct RecordingInstruments {
    /// Recorded completed point names.
    pub(crate) completed: Arc<Mutex<Vec<String>>>,
    /// Recorded `(point, outcome)` pairs.
    pub(crate) outcomes: Arc<Mutex<Vec<(String, String)>>>,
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
