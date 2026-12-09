// ignore: idiomatic.arch/file-length - domain-benchmarks closes benches/suites/ to one file per service, so connection holds its fills!/link!/LanguagePort harness, ConnectionReplay, and Divan growth workload together
//! Replay and synthetic growth workloads for `connection`.

use super::author::{FixtureEvent, LanguageFixture, check_operation_count, decode_capture};
use crate::store_table::open_worker;
use divan::Bencher;
use instrumentation::{Instruments, Off};
use ryo_language::connection::concepts::vocabulary::types::{
    ParseConfigurationIdentity, SkippedDirectory,
};
use ryo_language::project::interface::ProjectUseCase;
use ryo_language::walk::interface::WalkUseCase;
use ryo_language::{
    AbsenceCause, ByteSlice, Bytes, CellKind, CellWord, Cells as _, CellsService, Column,
    ColumnNumber, ColumnSet, Connection as _, ConnectionService, Coverage, Demand, DiagnosticCode,
    DiagnosticMetadata, DiagnosticPhase, FactAnswer, FactSource as _, FieldRequest, FileColumn,
    FileCompleteness, FileId, FileNote, FilePath, FileProject, FileRelation, FileRows, FileTree,
    FileTreeWriter, FileVisit, Fill, FillCompleteness, Fillers, FixedNames, FixedWord,
    GivenProjectInventory, KindBits, LanguageNaming, LanguageNumber, LanguagePort as _,
    LanguagePortService, Languages, ManifestFile, ManifestName, ManifestReader, ManifestReading,
    ManifestText, Missing, NO_FIELD, NameText, NamedRequest, NodeId, NoteRequest, ObservedEntries,
    ObservedEntryState, Offset, OptionalCapability, Position, PrimaryFileRole, ProjectEntries,
    ProjectError, ProjectFileRows, ProjectRequest, ProjectSearchScope, ProjectToRead, ProjectUse,
    Recognition, Relation, RelationNeeds, RenderContext, RenderOutcome, RenderReason,
    RenderRequest, ReportText, Repository, Resolved, RootPath, RowWriter, Rows, SourcePath,
    SourceWords, Support, Symbols, SyntaxCompleteness, SyntaxErrorRow, TableFill, TextCarriage,
    TokenLink, TokenLinkColumn, TokenLinkRow, TreeImpact, TreeWrite as _, UnknownName, WalkError,
    WalkRequest, WalkVocabulary, absent, link,
};
use ryo_language::{Expansions, Symbol};
use ryo_replay::{Capture, OperationId, OracleChecks, Preparation, ReplayCase, ReplayError};
use ryo_symbols::{Dictionary, FrozenDictionary, Intern as _, TextBytes};
use ryo_table::{Count, Shape, ShapeColumn, StoredRead as _, Tables as _};
use ryo_tree::tree_write;
use std::hint::black_box;
use std::path::Path;

/// Declared columns for the benchmark named file-scope relation.
static NAMED_COLUMNS: &[FileColumn] = &[
    FileColumn {
        name: ryo_relations::catalog::service::name_ref_literal(b"label"),
        kind: CellKind::Symbol,
    },
    FileColumn {
        name: ryo_relations::catalog::service::name_ref_literal(b"file"),
        kind: CellKind::File,
    },
    FileColumn {
        name: ryo_relations::catalog::service::name_ref_literal(b"rank"),
        kind: CellKind::Number,
    },
];

/// Benchmark named file-scope relation schema.
static NAMED_SCHEMA: FileRelation = FileRelation {
    name: ryo_relations::catalog::service::name_ref_literal(b"bench_items"),
    columns: NAMED_COLUMNS,
};

/// Manifest basename recognized by the connection benchmark's linked language.
static MANIFEST_NAMES: &[ManifestName] = &[
    ManifestName::literal(b"pyproject.toml"),
    ManifestName::literal(b"package.json"),
    ManifestName::literal(b"Cargo.toml"),
];

/// Empty `FileProject` adapter for connection benchmarks.
struct EmptyFileProject(ProjectSearchScope);

impl FileProject for EmptyFileProject {
    fn entry(&self, _path: &Path) -> ObservedEntryState {
        ObservedEntryState::Unknown
    }

    fn entries(&self, _paths: &[FilePath]) -> ObservedEntries {
        ObservedEntries::default()
    }

    fn search_scope(&self) -> &ProjectSearchScope {
        &self.0
    }
}

/// Per-file state lent to `ConnectionService::file_source` during connection benchmarks.
struct ConnFileState {
    /// Numeric file identifier.
    file: FileId,
    /// Token-link `(source, target)` position pairs to emit.
    links: Vec<(u32, u32)>,
    /// Number of named relation rows to write per schema.
    named_rows: usize,
}

/// Benchmark `Fillers` + `WalkUseCase` exercising `fills!`, `named`, `render`, and `link!`.
struct ConnWalk;

/// Keyed `TokenLink` filler declared via `ryo_language::fills!`.
struct ConnTokenLinkFill;

ryo_language::fills! {
    ConnTokenLinkFill => TokenLink, walk(ConnWalk) |file, _words, rows| {
        for &(src, dst) in &file.links {
            rows.write(TokenLinkRow {
                source: CellsService.node_id(file.file, Position::from(src)),
                target: CellsService.node_id(file.file, Position::from(dst)),
                link_kind: Symbol::from(1_u32),
                file: file.file,
                span: ryo_language::ByteSpan {
                    start: Offset::from(src),
                    end: Offset::from(dst),
                },
            });
        }
    }
    key(Column::TokenLink(TokenLinkColumn::Source)) |file, _words, key, rows| {
        let wanted = u32::from(CellsService.node_position(NodeId::from(u64::from(key))));
        for &(src, dst) in &file.links {
            if src == wanted {
                rows.write(TokenLinkRow {
                    source: CellsService.node_id(file.file, Position::from(src)),
                    target: CellsService.node_id(file.file, Position::from(dst)),
                    link_kind: Symbol::from(1_u32),
                    file: file.file,
                    span: ryo_language::ByteSpan {
                        start: Offset::from(src),
                        end: Offset::from(dst),
                    },
                });
            }
        }
    }
}

/// Generates absent filler bodies for every relation except `token_link`.
macro_rules! conn_no_filler_unless_token_link {
    (token_link $($rest:tt)*) => {};
    ($module:ident $($rest:tt)*) => {
        ::ryo_language::no_filler!($module $($rest)*);
    };
}

/// Expands `conn_no_filler_unless_token_link` across the full relation catalog.
macro_rules! conn_no_fillers_except_token_link {
    ( $( $group:ident { $( $variant:ident $module:ident $row:ident $column:ident ; )* } )* ) => {
        $( $( ::ryo_relations::$module!(conn_no_filler_unless_token_link, $module); )* )*
    };
}

impl Fillers for ConnWalk {
    type File<'f> = ConnFileState;

    ryo_relations::each_relation!(conn_no_fillers_except_token_link);

    fn token_link(
        file: &mut Self::File<'_>,
        words: &mut Dictionary,
        demand: &Demand,
        rows: &mut impl Rows<TokenLinkRow>,
    ) -> Fill {
        ConnectionService.filled_keyed::<ConnTokenLinkFill>(file, words, demand, rows)
    }

    fn completeness(_file: &Self::File<'_>) -> FileCompleteness {
        FileCompleteness {
            syntax: SyntaxCompleteness::Complete,
            lexical: SyntaxCompleteness::Complete,
        }
    }

    fn coverage(relation: Relation) -> Coverage {
        if relation == Relation::TokenLink {
            Coverage::Answers
        } else {
            Coverage::Absent(AbsenceCause::NoSuchConstruct)
        }
    }

    fn fills_are_complete(_file: &mut Self::File<'_>) -> FillCompleteness {
        FillCompleteness::Complete
    }

    fn named(
        file: &mut Self::File<'_>,
        request: NamedRequest<'_, '_>,
        out: &mut [&mut dyn TableFill],
    ) -> Vec<Result<FileRows, WalkError>> {
        let mut replies = Vec::with_capacity(request.relations.len());
        let file_word = CellWord::from(u64::from(u32::from(request.request.file)));
        for (schema, sink) in request.relations.iter().zip(out.iter_mut()) {
            let label_word = request
                .words
                .intern(TextBytes::from(<&str>::from(schema.name).as_bytes()));
            let label_cell = CellWord::from(u64::from(u32::from(label_word)));
            for column in schema.columns {
                let mut cells = sink.take();
                cells.clear();
                cells.reserve(file.named_rows);
                for row_idx in 0_usize..file.named_rows {
                    let cell = match column.kind {
                        CellKind::Symbol => label_cell,
                        CellKind::File => file_word,
                        CellKind::Number | CellKind::Node | CellKind::Span | CellKind::Flag => {
                            CellWord::from(u64::try_from(row_idx).unwrap_or(u64::MAX))
                        }
                    };
                    cells.push(cell);
                }
                sink.column(cells);
            }
            replies.push(Ok(FileRows::Complete));
        }
        replies
    }

    fn notes(
        _file: &mut Self::File<'_>,
        _tree: &FileTree,
        _bytes: ByteSlice<'_>,
        _out: &mut Bytes,
    ) {
    }

    fn render(
        _file: &mut Self::File<'_>,
        request: RenderRequest<'_>,
        words: &mut Dictionary,
    ) -> Result<RenderOutcome, WalkError> {
        if u32::from(request.node).is_multiple_of(2_u32) {
            let text = words.intern(TextBytes::from(&b"rendered-expr"[..]));
            Ok(RenderOutcome::Rendered(text))
        } else {
            Ok(RenderOutcome::Unsupported(RenderReason::from(1_u8)))
        }
    }

    fn spells(_kind: KindBits) -> TextCarriage {
        TextCarriage::Carries
    }

    fn vocabulary() -> WalkVocabulary {
        WalkVocabulary::default()
    }
}

impl WalkUseCase for ConnWalk {
    type Scratch = ();

    const KIND_COUNT: Count = ryo_table::table::service::count_from_le_bytes(4_usize.to_le_bytes());

    fn capabilities(&self) -> &'static [OptionalCapability] {
        &[]
    }

    fn configuration_identity(&self) -> ParseConfigurationIdentity<'_> {
        ParseConfigurationIdentity::from("")
    }

    fn includes_expansions(&self, _relation: Relation) -> Expansions {
        Expansions::Excluded
    }

    fn named_declarations(&self) -> &'static [FileRelation] {
        std::slice::from_ref(&NAMED_SCHEMA)
    }

    fn recognizes(&self, _path: SourcePath<'_>, _naming: LanguageNaming) -> Recognition {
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

    fn walk(
        &self,
        _request: WalkRequest<'_>,
        _needs: RelationNeeds<'_>,
        _tree: &mut FileTreeWriter<'_>,
        _scratch: &mut Self::Scratch,
        _visit: &mut impl FileVisit,
    ) -> Result<(), WalkError> {
        Ok(())
    }
}

/// Minimal `ProjectUseCase` linked alongside `ConnWalk` to exercise `LanguagePort` dispatch.
struct ConnProject;

impl ProjectUseCase for ConnProject {
    type Derived = ();

    fn file_entries(
        &self,
        _request: &ProjectRequest,
        _file: FileId,
        _bytes: &Bytes,
        _out: &mut ProjectEntries,
    ) {
    }

    fn file_rows(
        &self,
        _request: &ProjectRequest,
        _file: FileId,
        _bytes: &Bytes,
        _observed: &ObservedEntries,
        _symbols: &mut Symbols,
        _rows: &mut impl RowWriter,
    ) -> Result<Resolved, ProjectError> {
        Err(ProjectError::Unsupported)
    }

    fn manifests(&self) -> &'static [ManifestName] {
        MANIFEST_NAMES
    }

    fn primary_role(&self, path: SourcePath<'_>) -> PrimaryFileRole {
        if MANIFEST_NAMES
            .iter()
            .any(|name| path.as_ref().ends_with(<&str>::from(*name)))
        {
            PrimaryFileRole::Configuration
        } else {
            PrimaryFileRole::Source
        }
    }

    fn project_entries(&self, request: &ProjectRequest, out: &mut ProjectEntries) {
        for manifest in &request.manifests {
            out.0.push(manifest.path.clone());
        }
    }

    fn resolve(&self, request: &ProjectRequest) -> Result<Resolved<Self::Derived>, ProjectError> {
        Ok(Resolved {
            refused: Vec::new(),
            unlisted: Vec::new(),
            consulted: Vec::new(),
            observed_entries: request.observed_entries.as_slice().to_vec(),
            derived: (),
        })
    }

    fn package_dependency(
        &self,
    ) -> Support<ManifestReader<ryo_language::PackageDependency, Self::Derived>> {
        absent(AbsenceCause::NoManifests)
    }

    fn workspace_member(
        &self,
    ) -> Support<ManifestReader<ryo_language::WorkspaceMember, Self::Derived>> {
        absent(AbsenceCause::NoManifests)
    }

    fn source_dependency(
        &self,
    ) -> Support<ManifestReader<ryo_language::SourceDependency, Self::Derived>> {
        absent(AbsenceCause::NoManifests)
    }

    fn analyzed_source(
        &self,
    ) -> Support<ManifestReader<ryo_language::AnalyzedSource, Self::Derived>> {
        absent(AbsenceCause::NoManifests)
    }

    fn file_package(&self) -> Support<ManifestReader<ryo_language::FilePackage, Self::Derived>> {
        absent(AbsenceCause::NoManifests)
    }

    fn module_identity(
        &self,
    ) -> Support<ManifestReader<ryo_language::ModuleIdentity, Self::Derived>> {
        absent(AbsenceCause::NoManifests)
    }

    fn project_namespace_membership(
        &self,
    ) -> Support<ManifestReader<ryo_language::ProjectNamespaceMembership, Self::Derived>> {
        absent(AbsenceCause::NoManifests)
    }

    fn manifest_diagnostic(
        &self,
    ) -> Support<ManifestReader<ryo_language::ManifestDiagnostic, Self::Derived>> {
        absent(AbsenceCause::NoManifests)
    }
}

/// Sink counting `SyntaxErrorRow` emissions from `ConnectionService::syntax_error_rows`.
#[derive(Default)]
struct SyntaxErrorCounter {
    /// Total diagnostic rows written.
    count: u64,
}

impl Rows<SyntaxErrorRow> for SyntaxErrorCounter {
    fn write(&mut self, _row: SyntaxErrorRow) {
        self.count = self.count.saturating_add(1_u64);
    }

    fn partial(&mut self, _report: ReportText<'_>, _missing: Missing) {}

    fn partial_at(&mut self, _file: FileId, _report: ReportText<'_>, _missing: Missing) {}
}

/// Builds the 5-column shape matching `TokenLinkRow`.
fn token_link_shape() -> Shape {
    Shape::from(vec![
        ShapeColumn {
            name: "source".to_owned().into(),
            kind: CellKind::Node,
        },
        ShapeColumn {
            name: "target".to_owned().into(),
            kind: CellKind::Node,
        },
        ShapeColumn {
            name: "link_kind".to_owned().into(),
            kind: CellKind::Symbol,
        },
        ShapeColumn {
            name: "file".to_owned().into(),
            kind: CellKind::File,
        },
        ShapeColumn {
            name: "span".to_owned().into(),
            kind: CellKind::Span,
        },
    ])
}

/// Builds the 3-column shape matching `NAMED_SCHEMA`.
fn named_shape() -> Shape {
    Shape::from(vec![
        ShapeColumn {
            name: "label".to_owned().into(),
            kind: CellKind::Symbol,
        },
        ShapeColumn {
            name: "file".to_owned().into(),
            kind: CellKind::File,
        },
        ShapeColumn {
            name: "rank".to_owned().into(),
            kind: CellKind::Number,
        },
    ])
}

/// Builds a `FileTree` holding all diagnostics recorded in `events`.
fn build_diagnostic_tree(events: &[FixtureEvent], vocab_kinds: u16) -> FileTree {
    let mut tree = FileTree::default();
    let kind_count = usize::from(vocab_kinds).max(2_usize);
    let mut writer = tree_write::service::writer(&mut tree, Count::from(kind_count));
    writer.enter_node(KindBits::from(0_u16), NO_FIELD, Offset::from(0_u32));
    for event in events {
        if let FixtureEvent::Diagnose {
            start,
            end,
            message,
        } = event
        {
            writer.diagnose_with_metadata(
                Offset::from(*start),
                Offset::from(*end),
                NameText::from(message.as_str()),
                DiagnosticMetadata {
                    phase: DiagnosticPhase::Parse,
                    impact: TreeImpact::Incomplete,
                    code: DiagnosticCode::from("P001"),
                },
            );
        }
    }
    writer.leave_node(Offset::from(1_u32));
    let _finished = tree_write::service::finished(&mut writer);
    tree
}

/// Prepared state for one `ConnectionReplay` iteration.
pub(crate) struct ConnectionPrepared<I> {
    /// Decoded corpus fixture.
    fixture: LanguageFixture,
    /// Measuring kit injected into `ConnectionService::file_source`, `link!`, and `linked`.
    kit: I,
}

/// Observed totals from one `ConnectionReplay` run.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct ConnectionObserved {
    /// Total whole-relation `token-link` rows filled into the local pooled table mock.
    filled_rows: u64,
    /// Total keyed `token-link` rows filled via `Demand::Key`.
    keyed_rows: u64,
    /// Total named-relation rows filled into the local pooled table mock.
    named_rows: u64,
    /// Total `syntax-error` rows emitted by `ConnectionService::syntax_error_rows`.
    syntax_errors: u64,
    /// Total `RenderOutcome::Rendered` replies observed.
    rendered: u64,
    /// Number of linked languages exposed by `LanguagePort`.
    linked_count: u64,
    /// Fixed-word roundtrip checks passed.
    fixed_checked: u64,
}

/// Replay `ConnectionService`, `FactSource`, `fills!`, `link!`, and `LanguagePort` across all four corpora.
pub(crate) struct ConnectionReplay;

impl<I: Instruments> ReplayCase<I> for ConnectionReplay {
    const OPERATION: OperationId = OperationId::new("language.connection.fill_and_read");
    type Prepared = ConnectionPrepared<I>;
    type Expected = ConnectionObserved;
    type Output<'a> = ConnectionObserved;

    fn prepare(
        capture: &Capture,
        kit: I,
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        let fixture = decode_capture(capture)?;
        check_operation_count(
            capture,
            <Self as ReplayCase<I>>::OPERATION,
            fixture.files.len(),
        )?;
        let (filled_rows, keyed_rows, named_rows, syntax_errors, rendered) =
            fixture.expected.connection();
        let expected = ConnectionObserved {
            filled_rows,
            keyed_rows,
            named_rows,
            syntax_errors,
            rendered,
            linked_count: 1_u64,
            fixed_checked: u64::try_from(fixture.fixed_names.len().min(STATIC_FIXED_NAMES.len()))
                .unwrap_or(u64::MAX),
        };
        Ok(Preparation {
            prepared: ConnectionPrepared { fixture, kit },
            expected,
        })
    }

    fn run(state: &mut Self::Prepared) -> Self::Output<'_> {
        let fixture = &state.fixture;
        let kit = state.kit.clone();
        std::thread::scope(|scope| {
            scope
                .spawn(move || run_connection_batch(fixture, &kit))
                .join()
                .unwrap_or_default()
        })
    }

    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        checks.check(
            "filled-rows",
            (actual.filled_rows == expected.filled_rows)
                .then_some(())
                .ok_or_else(|| {
                    ReplayError::new(format!(
                        "connection filled_rows mismatch: expected {}, observed {}",
                        expected.filled_rows, actual.filled_rows
                    ))
                }),
        );
        checks.check(
            "keyed-rows",
            (actual.keyed_rows == expected.keyed_rows)
                .then_some(())
                .ok_or_else(|| {
                    ReplayError::new(format!(
                        "connection keyed_rows mismatch: expected {}, observed {}",
                        expected.keyed_rows, actual.keyed_rows
                    ))
                }),
        );
        checks.check(
            "named-rows",
            (actual.named_rows == expected.named_rows)
                .then_some(())
                .ok_or_else(|| {
                    ReplayError::new(format!(
                        "connection named_rows mismatch: expected {}, observed {}",
                        expected.named_rows, actual.named_rows
                    ))
                }),
        );
        checks.check(
            "syntax-errors",
            (actual.syntax_errors == expected.syntax_errors)
                .then_some(())
                .ok_or_else(|| {
                    ReplayError::new(format!(
                        "connection syntax_errors mismatch: expected {}, observed {}",
                        expected.syntax_errors, actual.syntax_errors
                    ))
                }),
        );
        checks.check(
            "rendered",
            (actual.rendered == expected.rendered)
                .then_some(())
                .ok_or_else(|| {
                    ReplayError::new(format!(
                        "connection rendered mismatch: expected {}, observed {}",
                        expected.rendered, actual.rendered
                    ))
                }),
        );
        checks.check(
            "linked-count",
            (actual.linked_count == expected.linked_count)
                .then_some(())
                .ok_or_else(|| ReplayError::new("linked language count mismatch")),
        );
        checks.check(
            "fixed-words",
            (actual.fixed_checked == expected.fixed_checked)
                .then_some(())
                .ok_or_else(|| ReplayError::new("fixed word check count mismatch")),
        );
    }
}

/// Static fixed vocabulary spellings exercised through `ConnectionService::fixed`.
const STATIC_FIXED_NAMES: [&str; 32] = [
    "self",
    "cls",
    "super",
    "return",
    "yield",
    "import",
    "from",
    "class",
    "def",
    "async",
    "await",
    "try",
    "except",
    "finally",
    "with",
    "raise",
    "match",
    "case",
    "type",
    "interface",
    "export",
    "const",
    "let",
    "var",
    "function",
    "struct",
    "enum",
    "trait",
    "impl",
    "pub",
    "mod",
    "use",
];

/// Verifies `ConnectionService::fixed` across the first `count` static fixed names.
fn check_fixed_names(count: usize) -> u64 {
    let fixed_len = count.min(STATIC_FIXED_NAMES.len());
    let fixed_refs: Vec<NameText<'static>> = STATIC_FIXED_NAMES
        .iter()
        .take(fixed_len)
        .map(|&name| NameText::from(name))
        .collect();
    let fixed_names = FixedNames(fixed_refs);
    let mut fixed_checked = 0_u64;
    for idx in 0_usize..fixed_len {
        let place = u32::try_from(idx).unwrap_or(u32::MAX);
        let text_id = ConnectionService.fixed(&fixed_names, FixedWord::from(place));
        if u32::from(text_id) == place.saturating_add(1_u32) {
            fixed_checked = fixed_checked.saturating_add(1_u64);
        }
    }
    fixed_checked
}

/// Runs the full connection workload on a fresh worker thread with local pooled mock tables.
fn run_connection_batch<I>(fixture: &LanguageFixture, kit: &I) -> ConnectionObserved
where
    I: Instruments,
{
    let mut store = open_worker(Off);
    let link_shape = store.prepare(&token_link_shape());
    let named_prepared = store.prepare(&named_shape());

    let mut observed = ConnectionObserved {
        fixed_checked: check_fixed_names(fixture.fixed_names.len()),
        ..ConnectionObserved::default()
    };

    let subset = Demand::Columns(ColumnSet(Box::new([ColumnNumber::from(0_u32)])));
    let context = RenderContext::from("expr".to_owned());
    let project = EmptyFileProject(ProjectSearchScope::Undeclared);
    let mut words = ryo_symbols::intern::service::layer(&FrozenDictionary::default());
    let mut named_words = ryo_symbols::intern::service::layer(&FrozenDictionary::default());
    let mut symbols = Symbols::default();
    let mut diag_counter = SyntaxErrorCounter::default();

    for (idx, file) in fixture.files.iter().enumerate() {
        let file_id = FileId::from(u32::try_from(idx).unwrap_or(u32::MAX));
        let tree = build_diagnostic_tree(&file.events, fixture.vocab_kinds);
        ConnectionService.syntax_error_rows(&tree, file_id, &mut words, &mut diag_counter);

        let mut state = ConnFileState {
            file: file_id,
            links: file.links.clone(),
            named_rows: file.links.len(),
        };
        let mut source = ConnectionService.file_source::<ConnWalk, I>(&mut state, kit);

        let mut sink = store.write_filled(&link_shape);
        let answer = source.fill(Relation::TokenLink, &subset, &mut words, &mut sink);
        if matches!(answer, FactAnswer::Answered(_))
            && let Ok(slot) = store.filled(sink)
        {
            let table = store.bound(&slot);
            let rows = u64::try_from(usize::from(store.read(&table).rows())).unwrap_or(u64::MAX);
            observed.filled_rows = observed.filled_rows.saturating_add(rows);
        }

        if let Some(&(first_src, _)) = file.links.first() {
            let mut keyed_sink = store.write_filled(&link_shape);
            let key_demand = Demand::Key {
                column: ColumnNumber::from(0_u32),
                key: CellWord::from(u64::from(
                    CellsService.node_id(file_id, Position::from(first_src)),
                )),
            };
            let keyed_answer = source.fill(
                Relation::TokenLink,
                &key_demand,
                &mut words,
                &mut keyed_sink,
            );
            if matches!(keyed_answer, FactAnswer::Answered(_))
                && let Ok(slot) = store.filled(keyed_sink)
            {
                let table = store.bound(&slot);
                let rows =
                    u64::try_from(usize::from(store.read(&table).rows())).unwrap_or(u64::MAX);
                observed.keyed_rows = observed.keyed_rows.saturating_add(rows);
            }
        }

        let mut named_sink = store.write_filled(&named_prepared);
        let named_req = NamedRequest {
            tree: &tree,
            relations: &[&NAMED_SCHEMA],
            request: WalkRequest {
                path: SourcePath::from(file.path.as_str()),
                file: file_id,
                source: ByteSlice::from(file.source.as_slice()),
                naming: LanguageNaming::Detected,
                notes: NoteRequest::Unwanted,
                fields: FieldRequest::Unwanted,
            },
            project: &project,
            words: &mut named_words,
            symbols: &mut symbols,
        };
        let replies = source.named(named_req, &mut [&mut named_sink]);
        if replies.first() == Some(&Ok(FileRows::Complete))
            && let Ok(slot) = store.filled(named_sink)
        {
            let table = store.bound(&slot);
            let rows = u64::try_from(usize::from(store.read(&table).rows())).unwrap_or(u64::MAX);
            observed.named_rows = observed.named_rows.saturating_add(rows);
        }

        for node_idx in 0_u32..2_u32 {
            let render_req = RenderRequest {
                node: Position::from(node_idx),
                context: &context,
            };
            if matches!(
                source.render(render_req, &mut words),
                Ok(RenderOutcome::Rendered(_))
            ) {
                observed.rendered = observed.rendered.saturating_add(1_u64);
            }
        }
    }
    observed.syntax_errors = diag_counter.count;
    observed.linked_count = run_linked_port_dispatch(fixture, kit, &mut symbols);
    observed
}

/// Exercises `link!` and `LanguagePortService` (`LanguagePort`) over the corpus manifest inventory.
fn run_linked_port_dispatch<I>(fixture: &LanguageFixture, kit: &I, symbols: &mut Symbols) -> u64
where
    I: Instruments,
{
    let Ok(connection) = link!(
        "bench-lang",
        walk: ConnWalk,
        project: ConnProject,
        instruments: kit.clone(),
    ) else {
        return 0_u64;
    };
    let port = LanguagePortService::new(Languages(vec![connection]), kit.clone());
    assert_eq!(
        port.connections().len(),
        1_usize,
        "linked port exposes the registered connection"
    );
    let linked_count = u64::try_from(port.linked().0.len()).unwrap_or(u64::MAX);
    assert_eq!(linked_count, 1_u64, "linked language list has one entry");
    let vocabs = port.kind_vocabularies();
    assert_eq!(
        vocabs.0.len(),
        1_usize,
        "kind_vocabularies matches registered language count"
    );
    let manifests: Vec<ManifestFile> = fixture
        .manifests
        .iter()
        .map(|manifest| ManifestFile {
            path: FilePath::from(manifest.path.clone()),
            text: ManifestText::from(String::new()),
        })
        .collect();
    let files: Vec<FilePath> = fixture
        .files
        .iter()
        .map(|file| FilePath::from(file.path.clone()))
        .collect();
    let notes: Vec<FileNote> = fixture
        .files
        .iter()
        .map(|_| FileNote::Written {
            language: LanguageNumber::from(0_u32),
            notes: Bytes::default(),
        })
        .collect();
    if let Some(first_manifest) = manifests.first() {
        let reading: ManifestReading = port.reads_manifest(&first_manifest.path);
        let expected_reading = if MANIFEST_NAMES
            .iter()
            .any(|name| first_manifest.path.as_ref().ends_with(<&str>::from(*name)))
        {
            ManifestReading::Read
        } else {
            ManifestReading::NotRead
        };
        assert_eq!(
            reading, expected_reading,
            "reads_manifest agrees with declared MANIFEST_NAMES"
        );
    }
    let scope = ProjectSearchScope::Undeclared;
    let given = GivenProjectInventory::default();
    let observed_entries = ObservedEntries::default();
    let root = RootPath::from("/repo".to_owned());
    let to_read = ProjectToRead {
        root: &root,
        repository: Repository::Given,
        search_scope: &scope,
        given_inventory: &given,
        observed_entries: &observed_entries,
        manifests: &manifests,
        files: &files,
        notes: &notes,
        wanted: &[],
    };
    let entries = port.project_entries(&to_read);
    assert_eq!(
        entries.0.len(),
        manifests.len(),
        "project_entries collects every corpus manifest"
    );
    let mut row_sink = ProjectFileRows::new();
    let answer = port.project(&to_read, symbols, &mut row_sink);
    assert!(
        matches!(answer, Ok(resolved) if resolved.refused.is_empty()),
        "linked port project resolves cleanly without refusals"
    );
    linked_count
}

/// Divan growth workload timing `ConnectionService::file_source` `fill` + `named` over `count` rows
/// backed by local pooled mock tables.
pub(crate) fn fill_and_read(bencher: Bencher<'_, '_>, count: u32) {
    let mut store = open_worker(Off);
    let link_shape = store.prepare(&token_link_shape());
    let named_prepared = store.prepare(&named_shape());
    let row_count = usize::try_from(count).unwrap_or(usize::MAX);
    let links: Vec<(u32, u32)> = (0_u32..count)
        .map(|idx| (idx, idx.saturating_add(1_u32)))
        .collect();
    let subset = Demand::Columns(ColumnSet(Box::new([ColumnNumber::from(0_u32)])));
    let tree = FileTree::default();
    let project = EmptyFileProject(ProjectSearchScope::Undeclared);
    let mut words = ryo_symbols::intern::service::layer(&FrozenDictionary::default());
    let mut named_words = ryo_symbols::intern::service::layer(&FrozenDictionary::default());
    let mut symbols = Symbols::default();
    let mut state = ConnFileState {
        file: FileId::from(1_u32),
        links,
        named_rows: row_count,
    };

    bencher.bench_local(|| {
        ryo_symbols::intern::service::clear(&mut words);
        ryo_symbols::intern::service::clear(&mut named_words);
        let mut source = ConnectionService.file_source::<ConnWalk, Off>(&mut state, &Off);

        let mut sink = store.write_filled(&link_shape);
        let _ans = source.fill(Relation::TokenLink, &subset, &mut words, &mut sink);
        let filled = store.filled(sink).map_or(0_usize, |slot| {
            let table = store.bound(&slot);
            usize::from(store.read(&table).rows())
        });

        let mut named_sink = store.write_filled(&named_prepared);
        let req = NamedRequest {
            tree: &tree,
            relations: &[&NAMED_SCHEMA],
            request: WalkRequest {
                path: SourcePath::from("bench/file.py"),
                file: FileId::from(1_u32),
                source: ByteSlice::from(&b"alpha beta"[..]),
                naming: LanguageNaming::Detected,
                notes: NoteRequest::Unwanted,
                fields: FieldRequest::Unwanted,
            },
            project: &project,
            words: &mut named_words,
            symbols: &mut symbols,
        };
        let _replies = source.named(req, &mut [&mut named_sink]);
        let named = store.filled(named_sink).map_or(0_usize, |slot| {
            let table = store.bound(&slot);
            usize::from(store.read(&table).rows())
        });
        let _observed = black_box((filled, named));
    });
}
