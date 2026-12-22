//! Verifies that the instrumented provider enters and leaves
//! every Rust point in pairs.
use super::contract;
use super::contract::QuietKit;
use super::observe::Observe as _;
use super::tables_fake::CheckFile;
use super::tables_fake::ColumnSink;
use ryo_language::CatalogServicePort as _;
use ryo_language::CellsServicePort;
use ryo_language::Element;
use ryo_language::FieldCode;
use ryo_language::FileColumns;
use ryo_language::FileId;
use ryo_language::Instruments;
use ryo_language::MeasurementCount;
use ryo_language::OutcomeName;
use ryo_language::PointName;
use ryo_language::Relation;
use ryo_language::author::concepts::symbol_table::types::Symbols;
use ryo_language::author::types::ByteSlice;
use ryo_language::author::types::Bytes;
use ryo_language::author::types::FilePath;
use ryo_language::author::types::GivenProjectInventory;
use ryo_language::author::types::ObservedEntries;
use ryo_language::author::types::PrimaryFileRole;
use ryo_language::author::types::ProjectSearchScope;
use ryo_language::author::types::Repository;
use ryo_language::author::types::RootPath;
use ryo_language::author::types::SourcePath;
use ryo_language::connection::concepts::facts::interface::FileFactsServicePort;
use ryo_language::connection::concepts::manifest::types::ManifestFile;
use ryo_language::connection::concepts::manifest::types::ManifestText;
use ryo_language::connection::concepts::manifest::types::ProjectRequest;
use ryo_language::connection::concepts::project_rows::types::Delivery;
use ryo_language::connection::concepts::project_rows::types::ProjectFileRows;
use ryo_language::connection::concepts::typed_reader::types::NumberedFile;
use ryo_language::connection::concepts::walk_engine::interface::NumberedReaderServicePort as NumberedReader;
use ryo_language::connection::concepts::walk_engine::interface::WalkEngineServicePort as _;
use ryo_language::connection::types::FactAnswer;
use ryo_language::connection::types::FillExtent;
use ryo_language::connection::types::LanguageNaming;
use ryo_language::connection::types::NoteRequest;
use ryo_language::connection::types::VisitRequest;
use ryo_language::connection::types::WalkRequest;
use ryo_language::connection::types::WordRequest;
use ryo_language::connection::types::{FieldRequest, FillDemand};
use ryo_language::project::concepts::linked::interface::LinkedServicePort as _;
use ryo_language::{
    ElementForm, EmbeddedSpans, FileSummary, Position, TreeLookupServicePort as _,
    TreesServicePort as _,
};
use ryo_provider_fixtures::Collect;
use std::collections::BTreeSet;
use std::panic::{self, AssertUnwindSafe};
use std::sync::{Arc, Mutex};

/// Each relation must keep its worker's file view open until the item returns.
const FILE_VIEW: &str = "ryo_rust::domain::file_view::service::FileViewService.fill_relation";

/// Expected Rust measurement point names.
const EXPECTED_POINTS: &[&str] = &[
    "rust.walk.syntax",
    "rust.walk.tree",
    "rust.walk.finished",
    "rust.project.spread",
];

/// One recorded enter or leave event.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Event {
    /// Entered `point`.
    Enter(&'static str),
    /// Left `point` with recorded count total.
    Leave(&'static str, usize),
}

/// Thread-safe `Instruments` recorder capturing point enter/leave events.
#[derive(Clone, Debug, Default)]
struct PointLog {
    /// Shared event log.
    events: Arc<Mutex<Vec<Event>>>,
}

impl PointLog {
    /// Returns a snapshot of recorded events.
    fn snapshot(&self) -> Result<Vec<Event>, String> {
        self.events
            .lock()
            .map(|guard| guard.clone())
            .map_err(|err| format!("point log poisoned: {err}"))
    }

    /// Ordered events attributable to the selected operations in one request.
    fn selected(
        &self,
        offset: usize,
        include: impl Fn(&str) -> bool,
    ) -> Result<Vec<Event>, String> {
        Ok(self
            .snapshot()?
            .into_iter()
            .skip(offset)
            .filter(|event| {
                let (Event::Enter(name) | Event::Leave(name, _)) = event;
                include(name)
            })
            .collect())
    }
}

/// Selected leaf that must be nested in the declaration writer's span.
const REFINEMENT: &str =
    "ryo_rust::domain::refinements::service::RefinementsService.refinement_name";

impl Instruments for PointLog {
    type Start = &'static str;

    fn enter(&self, point: PointName) -> Self::Start {
        let name = <&str>::from(point);
        if let Ok(mut guard) = self.events.lock() {
            guard.push(Event::Enter(name));
        }
        name
    }

    fn leave(&self, start: Self::Start, counts: &[MeasurementCount]) {
        if let Ok(mut guard) = self.events.lock() {
            guard.push(Event::Leave(start, counts.len()));
        }
    }

    fn outcome(&self, _point: PointName, _outcome: OutcomeName) {}

    fn measure_leaf<T>(&self, point: PointName, operation: impl FnOnce() -> T) -> T {
        if <&str>::from(point) != REFINEMENT {
            return operation();
        }
        let start = self.enter(point);
        let value = operation();
        self.leave(start, &[]);
        value
    }
}

/// Verifies that every Rust point was entered and left in balanced pairs.
fn assert_all_points_paired(events: &[Event]) {
    for &name in EXPECTED_POINTS {
        let enters = events
            .iter()
            .filter(|ev| matches!(ev, Event::Enter(recorded) if *recorded == name))
            .count();
        let leaves = events
            .iter()
            .filter(|ev| {
                matches!(ev, Event::Leave(recorded, count) if *recorded == name && *count < usize::MAX)
            })
            .count();
        assert!(
            enters > 0,
            "expected point {name} to be entered at least once"
        );
        assert_eq!(
            enters, leaves,
            "point {name} had {enters} enters vs {leaves} leaves"
        );
    }
    // Four source notes feed two trees, one each for the library and binary roots.
    for (point, expected) in [
        (
            "ryo_rust::domain::fact_notes::service::FactNotesService.facts_of",
            4,
        ),
        (
            "ryo_rust::domain::module_tree::service::TreeBuilder.tree",
            2,
        ),
    ] {
        let starts = events
            .iter()
            .filter(|event| matches!(event, Event::Enter(name) if *name == point))
            .count();
        let finishes = events
            .iter()
            .filter(|event| matches!(event, Event::Leave(name, 0) if *name == point))
            .count();
        assert_eq!(starts, expected, "incorrect number of starts for {point}");
        assert_eq!(
            finishes, expected,
            "incorrect number of completions for {point}"
        );
    }
}

/// Verifies that a declined/error walk path leaves zero unbalanced instrument spans.
fn check_declined_walk_balanced<R>(
    reader: &mut R,

    symbols: &mut Symbols,
    log: &PointLog,
) -> Result<(), String>
where
    R: NumberedReader,
{
    let bad_visit = VisitRequest {
        request: WalkRequest {
            path: SourcePath::from("unsupported.py"),
            file: FileId::from(99_u32),
            source: ByteSlice::from(&b"def f(): pass\n"[..]),
            fields: FieldRequest::Unwanted,
            fills: FillDemand::Unwanted,
        },
        naming: LanguageNaming::Detected,
        notes: NoteRequest::Unwanted,
        words: WordRequest::Unwanted,
    };
    let declined = reader.visit(bad_visit, symbols, &mut |_file, _syms| {});
    assert!(declined.is_err(), "non-Rust file must return Err from walk");
    let after_error = log.snapshot()?;
    assert_all_points_paired(&after_error);
    Ok(())
}

/// Runs the Rust instrumentation check across both walk and project phases.
pub(super) fn run(_manifest_dir: &str) -> Result<(), String> {
    check_field_names()?;
    check_field_classification()?;

    check_manifest_roles()?;
    check_direct_readers()?;
    check_relation_writers()?;
    check_line_index_lifetime()?;
    let log = PointLog::default();
    let linked = contract::provider(log.clone())
        .map_err(|err| format!("ryo_rust::factory::new failed: {err}"))?;

    let mut reader = linked.as_ref().walk.as_ref().open();

    let mut symbols = Symbols::default();
    // Project path lookup uses binary search. Walk files in the same sorted order.
    let sources: [(&str, &[u8]); 4] = [
        (
            "src/a.rs",
            b"use crate::b::value;\npub fn run() -> u32 { value() }\n",
        ),
        ("src/b.rs", b"pub fn value() -> u32 { 1 }\n"),
        ("src/lib.rs", b"mod a;\nmod b;\n"),
        ("src/main.rs", b"fn main() {}\n"),
    ];
    let mut notes = Vec::with_capacity(sources.len() + 1);
    notes.push(Bytes::default());
    for (idx, (path, bytes)) in sources.iter().enumerate() {
        let visit = VisitRequest {
            request: WalkRequest {
                path: SourcePath::from(*path),
                file: FileId::from(u32::try_from(idx + 1).unwrap_or(u32::MAX)),
                source: ByteSlice::from(*bytes),
                fields: FieldRequest::Wanted,
                fills: FillDemand::Unwanted,
            },
            naming: LanguageNaming::Detected,
            notes: NoteRequest::Wanted,
            words: WordRequest::Unwanted,
        };
        let mut captured = Bytes::default();
        reader
            .visit(visit, &mut symbols, &mut |file, _syms| {
                captured = file.notes.clone();
            })
            .map_err(|err| format!("walk of {path} failed: {err:?}"))?;
        notes.push(captured);
    }

    let dir = tempfile::tempdir().map_err(|err| format!("tempdir failed: {err}"))?;
    let manifest_text = "[package]\nname = \"demo\"\nversion = \"0.1.0\"\nedition = \"2024\"\n";
    let src_dir = dir.path().join("src");
    std::fs::create_dir_all(&src_dir).map_err(|err| format!("mkdir src: {err}"))?;
    std::fs::write(dir.path().join("Cargo.toml"), manifest_text)
        .map_err(|err| format!("write Cargo.toml: {err}"))?;
    for (path, bytes) in &sources {
        std::fs::write(dir.path().join(path), bytes)
            .map_err(|err| format!("write {path}: {err}"))?;
    }

    let root = RootPath::from(dir.path().to_string_lossy().into_owned());
    let search_scope = ProjectSearchScope::default();
    let given_inventory = GivenProjectInventory::default();
    let observed_entries = ObservedEntries::default();
    let manifests = [ManifestFile {
        path: FilePath::from("Cargo.toml".to_owned()),
        text: ManifestText::from(manifest_text.to_owned()),
    }];
    let files = project_files(&sources);
    let note_slices: Vec<ByteSlice<'_>> = notes.iter().map(ByteSlice::from).collect();
    let wanted = [
        Relation::SourceDependency,
        Relation::FilePackage,
        Relation::AnalyzedSource,
    ];
    let req = ProjectRequest {
        root: &root,
        repository: Repository::Disk,
        search_scope: &search_scope,
        given_inventory: &given_inventory,
        observed_entries: &observed_entries,
        manifests: &manifests,
        files: &files,
        notes: &note_slices,
        wanted: &wanted,
    };
    check_project_selection(req)?;
    let mut proj_symbols = Symbols::default();
    let mut rows = ProjectFileRows::default();
    let mut out = ryo_provider_fixtures::collect(log.clone());
    let resolved = linked
        .as_ref()
        .project
        .as_ref()
        .project(&req, &mut proj_symbols, &mut rows)
        .map_err(|err| format!("project spread failed: {err}"))?;
    let Delivery = Delivery::from((&mut rows, &mut out));
    assert!(
        resolved.refused.is_empty(),
        "demo workspace manifest must not be refused: {:?}",
        resolved.refused
    );

    assert_project_link(&out);
    let events = log.snapshot()?;
    assert_all_points_paired(&events);
    check_declined_walk_balanced(&mut reader, &mut symbols, &log)?;
    Ok(())
}

/// A cold read and a repeated read each stream a single nested batch, even with no matching nodes.
fn check_reference_batches() -> Result<(), String> {
    let writers = [
        (
            Relation::Reference,
            "ryo_rust::domain::relations::collections::relations::reference::item::ReferenceItem.fill",
            "ryo_rust::domain::references::service::ReferenceWriter.reference_rows",
        ),
        (
            Relation::StaticCall,
            "ryo_rust::domain::relations::collections::relations::static_call::item::StaticCallItem.fill",
            "ryo_rust::domain::references::service::ReferenceWriter.static_call_rows",
        ),
        (
            Relation::CallArgument,
            "ryo_rust::domain::relations::collections::relations::call_argument::item::CallArgumentItem.fill",
            "ryo_rust::domain::references::service::ReferenceWriter.call_argument_rows",
        ),
        (
            Relation::Decorates,
            "ryo_rust::domain::relations::collections::relations::decorates::item::DecoratesItem.fill",
            "ryo_rust::domain::references::service::ReferenceWriter.decorates_rows",
        ),
    ];
    check_writer_batches(
        writers,
        [
            (
                "#[inline] fn run() { f(x); y.g(z); }",
                [5, 2, 3, 1],
                [5, 1, 4, 1],
            ),
            ("fn run() {}", [0; 4], [0; 4]),
        ],
    )
}

/// Compare repeated rows and the exact nested owner sequence on both inputs.
fn check_writer_batches<const N: usize>(
    writers: [(Relation, &'static str, &'static str); N],
    cases: [(&str, [usize; N], [usize; N]); 2],
) -> Result<(), String> {
    check_writer_cases(
        writers,
        cases.map(|(source, counts, tokens)| (source, counts, tokens, 0)),
    )
}

/// Include the expected cold implementation index builds for each source.
fn check_writer_cases<const N: usize, const M: usize>(
    writers: [(Relation, &'static str, &'static str); N],
    cases: [(&str, [usize; N], [usize; N], usize); M],
) -> Result<(), String> {
    const INDEX: &str = "ryo_rust::domain::implementations::service::ImplementationNames.index";
    const TOKEN: &str = "ryo_rust::domain::rust_columns::service::RustColumnsService.first_token";
    for (source, counts, tokens, builds) in cases {
        let log = PointLog::default();
        let linked =
            contract::provider(log.clone()).map_err(|err| format!("writer link: {err}"))?;
        let request = VisitRequest {
            request: WalkRequest {
                path: SourcePath::from("src/lib.rs"),
                file: FileId::from(1_u32),
                source: ByteSlice::from(source.as_bytes()),
                fields: FieldRequest::Wanted,
                fills: FillDemand::Unwanted,
            },
            naming: LanguageNaming::Detected,
            notes: NoteRequest::Unwanted,
            words: WordRequest::Unwanted,
        };
        super::tables_fake::check_file(
            &mut linked.as_ref().walk.open(),
            request,
            &mut Symbols::default(),
            Writers { writers, counts },
        )
        .map_err(|err| format!("writer walk failed: {err:?}"))?;
        let actual = log.selected(0, |name| {
            matches!(name, FILE_VIEW | INDEX | REFINEMENT)
                || name == TOKEN
                || writers
                    .iter()
                    .any(|(_, item, point)| name == *item || name == *point)
        })?;
        let mut expected = Vec::new();
        for (((relation, item, point), count), reads) in writers.into_iter().zip(counts).zip(tokens)
        {
            for attempt in 0..2 {
                expected.extend([
                    Event::Enter(FILE_VIEW),
                    Event::Enter(item),
                    Event::Enter(point),
                ]);
                if relation == Relation::Defines {
                    for _ in 0..count {
                        expected.extend([Event::Enter(REFINEMENT), Event::Leave(REFINEMENT, 0)]);
                    }
                }
                for _ in 0..reads {
                    expected.extend([Event::Enter(TOKEN), Event::Leave(TOKEN, 0)]);
                }
                // Only the first inheritance fill indexes the fixture's single struct.
                if relation == Relation::Inherits && attempt < builds {
                    expected.extend([Event::Enter(INDEX), Event::Leave(INDEX, 1)]);
                }
                expected.extend([
                    Event::Leave(point, 0),
                    Event::Leave(item, 0),
                    Event::Leave(FILE_VIEW, 0),
                ]);
            }
        }
        assert_eq!(actual, expected, "one batch per request for {source}");
    }
    Ok(())
}

/// Exercise repeated declaration requests with and without matching syntax.
fn check_declaration_batches() -> Result<(), String> {
    let writers = [
        (
            Relation::AttributePath,
            "ryo_rust::domain::relations::collections::relations::attribute_path::item::AttributePathItem.fill",
            "ryo_rust::domain::attribute_paths::service::AttributePathsService.attribute_path_rows",
        ),
        (
            Relation::Visibility,
            "ryo_rust::domain::relations::collections::relations::visibility::item::VisibilityItem.fill",
            "ryo_rust::domain::visibilities::service::VisibilitiesService.visibility_rows",
        ),
        (
            Relation::StaticImport,
            "ryo_rust::domain::relations::collections::relations::static_import::item::StaticImportItem.fill",
            "ryo_rust::domain::imports::service::ImportsService.static_import_rows",
        ),
        (
            Relation::Resolves,
            "ryo_rust::domain::relations::collections::relations::resolves::item::ResolvesItem.fill",
            "ryo_rust::domain::resolutions::service::ResolutionsService.resolves_rows",
        ),
    ];
    check_writer_batches(
        writers,
        [
            (
                "#[inline] pub fn run(x: T) {} struct T; use a::{b,c};",
                [1, 1, 2, 1],
                [0, 0, 8, 1],
            ),
            ("fn run() {}", [0; 4], [0; 4]),
        ],
    )
}

/// Exercise repeated literal requests with and without matching syntax.
fn check_literal_batches() -> Result<(), String> {
    let writers = [
        (
            Relation::NumericLiteral,
            "ryo_rust::domain::relations::collections::relations::numeric_literal::item::NumericLiteralItem.fill",
            "ryo_rust::domain::numeric_literals::service::NumberWriter.numeric_literal_rows",
        ),
        (
            Relation::StringLiteral,
            "ryo_rust::domain::relations::collections::relations::string_literal::item::StringLiteralItem.fill",
            "ryo_rust::domain::string_literals::service::StringLiteralsService.string_literal_rows",
        ),
    ];
    check_writer_batches(
        writers,
        [
            (
                r#"fn run() { consume(123, 4.5, "ok", ""); }"#,
                [2, 2],
                [0; 2],
            ),
            ("fn run() {}", [0; 2], [0; 2]),
        ],
    )
}

/// Exercise repeated scope requests with populated and empty files.
fn check_scope_batches() -> Result<(), String> {
    let writers = [
        (
            Relation::Scope,
            "ryo_rust::domain::relations::collections::relations::scope::item::ScopeItem.fill",
            "ryo_rust::domain::scopes::service::ScopeWriter.scope_rows",
        ),
        (
            Relation::Function,
            "ryo_rust::domain::relations::collections::relations::function::item::FunctionItem.fill",
            "ryo_rust::domain::scopes::service::ScopeWriter.function_rows",
        ),
    ];
    check_writer_batches(
        writers,
        [
            ("mod demo { fn run() {} }", [3, 1], [0, 1]),
            ("", [1, 0], [0; 2]),
        ],
    )
}

/// Exercise repeated binding requests with populated and empty files.
fn check_binding_batches() -> Result<(), String> {
    let writers = [
        (
            Relation::Parameter,
            "ryo_rust::domain::relations::collections::relations::parameter::item::ParameterItem.fill",
            "ryo_rust::domain::bindings::service::BindingWriter.parameter_rows",
        ),
        (
            Relation::Annotates,
            "ryo_rust::domain::relations::collections::relations::annotates::item::AnnotatesItem.fill",
            "ryo_rust::domain::bindings::service::BindingWriter.annotates_rows",
        ),
        (
            Relation::Assigns,
            "ryo_rust::domain::relations::collections::relations::assigns::item::AssignsItem.fill",
            "ryo_rust::domain::bindings::service::BindingWriter.assigns_rows",
        ),
    ];
    check_writer_batches(
        writers,
        [
            (
                r#"fn f(a: T, b: T) { let x: T = "one"; }"#,
                [2, 3, 1],
                [0; 3],
            ),
            ("", [0, 0, 0], [0; 3]),
        ],
    )
}

/// Exercise repeated definition requests with populated and empty files.
fn check_definition_batches() -> Result<(), String> {
    let writers = [
        (
            Relation::Defines,
            "ryo_rust::domain::relations::collections::relations::defines::item::DefinesItem.fill",
            "ryo_rust::domain::declarations::service::DeclarationWriter.defines_rows",
        ),
        (
            Relation::Inherits,
            "ryo_rust::domain::relations::collections::relations::inherits::item::InheritsItem.fill",
            "ryo_rust::domain::declarations::service::DeclarationWriter.inherits_rows",
        ),
    ];
    check_writer_cases(
        writers,
        [
            (
                "trait Parent {} trait Child: Parent {} struct S; impl Parent for S {}",
                [4, 2],
                [0, 3],
                1,
            ),
            ("struct S; impl S {}", [2, 0], [0; 2], 0),
            ("struct S;", [1, 0], [0; 2], 0),
            ("", [0, 0], [0; 2], 0),
        ],
    )
}

/// Direct item readers must enter inside the registered worker's file-view span.
fn check_direct_readers() -> Result<(), String> {
    const SHAPES: &str = "ryo_rust::domain::rust_shapes::service::RustShapesService.prepare";
    const LINES: &str = "ryo_rust::domain::model::service::RustLineIndex.line_starts";
    let cases = [
        (
            Relation::Comment,
            "comment/input.rs",
            include_bytes!("../fixtures/relations/comment/input.rs").as_slice(),
            "ryo_rust::domain::relations::collections::relations::comment::item::CommentItem.fill",
            None,
        ),
        (
            Relation::ExpressionShape,
            "expression_shape/input.rs",
            include_bytes!("../fixtures/relations/expression_shape/input.rs").as_slice(),
            "ryo_rust::domain::relations::collections::relations::expression_shape::item::ExpressionShapeItem.fill",
            Some(SHAPES),
        ),
        (
            Relation::SyntaxError,
            "syntax_error/input.rs",
            include_bytes!("../fixtures/relations/syntax_error/input.rs").as_slice(),
            "ryo_rust::domain::relations::collections::relations::syntax_error::item::SyntaxErrorItem.fill",
            None,
        ),
        (
            Relation::SourceLocation,
            "source_location/input.rs",
            include_bytes!("../fixtures/relations/source_location/input.rs").as_slice(),
            "ryo_rust::domain::relations::collections::relations::source_location::item::SourceLocationItem.fill",
            Some(LINES),
        ),
    ];
    let log = PointLog::default();
    let linked =
        contract::provider(log.clone()).map_err(|error| format!("link direct readers: {error}"))?;
    let fixtures = super::relations::catalog_fixtures();
    for (relation, shown, source, item, child) in cases {
        let offset = log.snapshot()?.len();
        let rows = super::conformance::read_catalog_fixture(
            &linked,
            relation,
            shown,
            source,
            &mut BTreeSet::new(),
        )?;
        let fixture = fixtures
            .iter()
            .find(|case| case.relation == relation)
            .ok_or_else(|| format!("no typed fixture for {relation:?}"))?;
        assert_eq!(rows, fixture.expected.reading, "{relation:?}");
        let actual = log.selected(offset, |name| {
            matches!(name, FILE_VIEW | SHAPES | LINES) || name.ends_with("Item.fill")
        })?;
        let mut expected = vec![Event::Enter(FILE_VIEW), Event::Enter(item)];
        if let Some(child) = child {
            expected.extend([Event::Enter(child), Event::Leave(child, 0)]);
        }
        expected.extend([Event::Leave(item, 0), Event::Leave(FILE_VIEW, 0)]);
        assert_eq!(actual, expected, "registered recorder for {relation:?}");
    }
    Ok(())
}

/// Exercise every measured row writer on both the cold and repeated request.
fn check_relation_writers() -> Result<(), String> {
    check_declaration_batches()?;
    check_literal_batches()?;
    check_scope_batches()?;
    check_binding_batches()?;
    check_definition_batches()?;
    check_reference_batches()
}

/// One worker reuses its buffers across files but builds the line index only on the first request.
fn check_line_index_lifetime() -> Result<(), String> {
    const EXPAND: &str = "ryo_rust::outbound::syntax::adapters::ra_ap_syntax::passes::arguments::RustPassesReader.expand_arguments";
    const INDEX: &str = "ryo_rust::domain::model::service::RustLineIndex.line_starts";
    const ITEM: &str = "ryo_rust::domain::relations::collections::relations::source_location::item::SourceLocationItem.fill";
    check_interrupted_visit()?;
    let log = PointLog::default();
    let linked =
        contract::provider(log.clone()).map_err(|err| format!("line reader link: {err}"))?;
    let mut reader = linked.as_ref().walk.as_ref().open();

    let mut symbols = Symbols::default();
    let mut expected = Vec::new();
    for (id, source, relation) in [
        (1_u32, "fn unused() {}", Relation::Function),
        (2, "fn f() {}\r\n", Relation::SourceLocation),
        (3, "", Relation::SourceLocation),
        (4, "m!(inner!(a)); n!(b);", Relation::SourceLocation),
    ] {
        let request = VisitRequest {
            request: WalkRequest {
                path: SourcePath::from("src/lib.rs"),
                file: FileId::from(id),
                source: ByteSlice::from(source.as_bytes()),
                fields: FieldRequest::Wanted,
                fills: FillDemand::Unwanted,
            },
            naming: LanguageNaming::Detected,
            notes: NoteRequest::Unwanted,
            words: WordRequest::Unwanted,
        };
        super::tables_fake::check_file(
            &mut reader,
            request,
            &mut symbols,
            Repeat {
                relation,
                segments: if id == 4 { 3 } else { 0 },
            },
        )
        .map_err(|err| format!("line index walk: {err:?}"))?;
        // The three hosts share one parser pass, before either fill.
        if id == 4 {
            expected.extend([(EXPAND, true), (EXPAND, false)]);
        }
        if relation == Relation::SourceLocation {
            expected.extend([
                (ITEM, true),
                (INDEX, true),
                (INDEX, false),
                (ITEM, false),
                (ITEM, true),
                (ITEM, false),
            ]);
        }
        let actual: Vec<_> = log
            .snapshot()?
            .iter()
            .map(|event| match event {
                Event::Enter(name) => (*name, true),
                Event::Leave(name, _) => (*name, false),
            })
            .filter(|(name, _)| matches!(*name, ITEM | INDEX | EXPAND))
            .collect();
        assert_eq!(actual, expected, "file {id}");
    }
    Ok(())
}

/// The manifest occupies index zero. Keep every source in the same order as its note.
fn project_files(sources: &[(&str, &[u8])]) -> Vec<FilePath> {
    std::iter::once(FilePath::from("Cargo.toml".to_owned()))
        .chain(
            sources
                .iter()
                .map(|(path, _)| FilePath::from((*path).to_owned())),
        )
        .collect()
}

/// The import and call in src/a.rs target src/b.rs in the sorted file table.
fn assert_project_link(out: &Collect<impl CellsServicePort>) {
    let links = out.rows().get(&Relation::SourceDependency);
    assert!(
        links.is_some_and(|rows| !rows.is_empty() && rows.iter().all(|row| row.starts_with(&[1, 2]))),
        "expected a link from src/a.rs to src/b.rs, got {links:?}"
    );
}

/// An absent manifest skips linking demand. Otherwise validate demand before workspace discovery.
fn check_project_selection(request: ProjectRequest<'_>) -> Result<(), String> {
    const ROOTS: &str = "ryo_rust::domain::rust_targets::service::TargetBatch.visit_roots";
    const EXTERNS: &str = "ryo_rust::domain::dependencies::service::DependencyBatch.visit_externs";
    const LOCATED: &str = "ryo_rust::domain::link_state::service::LinkStateService.located_of";
    const CONDITIONS: &str = "ryo_rust::domain::conditions::service::ConditionsService.pending";
    const CANDIDATES: &str = "ryo_rust::domain::workspaces::service::WorkspaceInputs.candidates";
    const SUPPLY: &str = "ryo_rust::domain::paths::service::PathsService.supply_of";
    const LINKING: &str = "ryo_rust::domain::paths::service::PathsService.linking_of";
    const INDEX: &str = "ryo_rust::domain::package_index::service::PackageIndexBuilder.build";
    let conditional = [conditional_manifest()];
    let mut batch = ProjectFileRows::default();
    for (manifests, wanted, expected, answer) in [
        (
            &conditional[..],
            &[Relation::PackageDependency][..],
            &[SUPPLY, LINKING, CANDIDATES, CONDITIONS, LOCATED][..],
            Some(Relation::PackageDependency),
        ),
        (
            request.manifests,
            &[Relation::WorkspaceMember][..],
            &[SUPPLY, LINKING, CANDIDATES, LOCATED][..],
            Some(Relation::WorkspaceMember),
        ),
        (&[][..], request.wanted, &[SUPPLY][..], None),
        (
            request.manifests,
            &[Relation::FilePackage][..],
            &[SUPPLY, LINKING, CANDIDATES, INDEX, LOCATED][..],
            Some(Relation::FilePackage),
        ),
        (
            request.manifests,
            request.wanted,
            &[SUPPLY, LINKING, CANDIDATES, INDEX, EXTERNS, LOCATED][..],
            Some(Relation::SourceDependency),
        ),
    ] {
        let log = PointLog::default();
        let linked =
            contract::provider(log.clone()).map_err(|err| format!("project selector: {err}"))?;
        let req = ProjectRequest {
            manifests,
            wanted,
            ..request
        };
        let mut out = ryo_provider_fixtures::collect(log.clone());
        let result = linked
            .as_ref()
            .project
            .as_ref()
            .project(&req, &mut Symbols::default(), &mut batch)
            .map_err(|err| format!("select project phases: {err}"))?;
        let Delivery = Delivery::from((&mut batch, &mut out));
        assert!(
            result.refused.is_empty(),
            "unexpected refusal: {:?}",
            result.refused
        );
        match answer {
            None => assert!(
                out.rows().values().all(Vec::is_empty),
                "unexpected rows without a manifest"
            ),
            Some(relation) => assert!(
                out.rows()
                    .get(&relation)
                    .is_some_and(|rows| !rows.is_empty()),
                "empty {relation:?} rows {out:?}"
            ),
        }
        let actual: Vec<_> = log
            .snapshot()?
            .iter()
            .map(|event| match event {
                Event::Enter(name) => (*name, true),
                Event::Leave(name, _) => (*name, false),
            })
            .filter(|(name, _)| {
                matches!(
                    *name,
                    SUPPLY | CANDIDATES | CONDITIONS | LINKING | INDEX | LOCATED | EXTERNS | ROOTS
                )
            })
            .collect();
        let ordered: Vec<_> = expected
            .iter()
            .flat_map(|name| {
                let roots = (*name == INDEX).then_some([(ROOTS, true), (ROOTS, false)]);
                std::iter::once((*name, true))
                    .chain(roots.into_iter().flatten())
                    .chain(std::iter::once((*name, false)))
            })
            .collect();
        assert_eq!(actual, ordered, "project selection for {wanted:?}");
    }
    Ok(())
}

/// A manifest that selects platform evaluation during dependency resolution.
fn conditional_manifest() -> ManifestFile {
    ManifestFile {
        path: FilePath::from("Cargo.toml".to_owned()),
        text: ManifestText::from(
            concat!(
                "[package]\nname='demo'\nversion='0.1.0'\n",
                "[target.'cfg(unix)'.dependencies]\nunix-lib='1'\n",
            )
            .to_owned(),
        ),
    }
}

/// Check both explicit roles and the matching worker entry and exit.
fn check_manifest_roles() -> Result<(), String> {
    const POINT: &str = "ryo_rust::domain::manifests::service::ManifestsService.primary_role";
    const FILES: &str =
        "ryo_language::author::concepts::files::service::FilesService.primary_role_from_manifests";
    let log = PointLog::default();
    let linked = contract::provider(log.clone()).map_err(|err| err.to_string())?;
    for (path, expected) in [
        ("app/Cargo.toml", PrimaryFileRole::Configuration),
        ("src/main.rs", PrimaryFileRole::Source),
    ] {
        let offset = log.snapshot()?.len();
        assert_eq!(
            linked
                .as_ref()
                .project
                .as_ref()
                .primary_role(SourcePath::from(path)),
            expected,
            "role for {path}"
        );
        let observed = log.selected(offset, |name| name == POINT || name == FILES)?;
        assert_eq!(
            observed,
            [
                Event::Enter(POINT),
                Event::Enter(FILES),
                Event::Leave(FILES, 0),
                Event::Leave(POINT, 0),
            ],
            "{path}"
        );
    }
    Ok(())
}

/// Each vocabulary request gets exactly one ordered, complete field batch after its kind batch.
fn check_field_names() -> Result<(), String> {
    const KINDS: &str = "ryo_rust::domain::syntax::service::kind_names";
    const FIELDS: &str = "ryo_rust::domain::labels::service::OrderedLabels.names";
    let log = PointLog::default();
    let linked = contract::provider(log.clone()).map_err(|err| err.to_string())?;
    for _ in 0_usize..2 {
        let offset = log.snapshot()?.len();
        let names = linked.as_ref().walk.as_ref().vocabulary().fields;
        let expected: Vec<_> = include_str!("../fixtures/field_names/expected.txt")
            .lines()
            .collect();
        let actual: Vec<_> = names.0.into_iter().map(<&str>::from).collect();
        assert_eq!(actual, expected, "ordered Rust field names");
        let selected = log.selected(offset, |name| matches!(name, KINDS | FIELDS))?;
        if selected
            != [
                Event::Enter(KINDS),
                Event::Leave(KINDS, 0),
                Event::Enter(FIELDS),
                Event::Leave(FIELDS, 0),
            ]
        {
            return Err(format!("unexpected Rust grammar sequence {selected:?}"));
        }
    }
    Ok(())
}

/// A single worker pass classifies function names, sibling expressions and operator tokens.
fn check_field_classification() -> Result<(), String> {
    const WALK: &str = "rust.walk.tree";
    const FIELDS: &str = "ryo_rust::domain::fields::service::FieldClassifier.classify";
    const SOURCE: &[u8] = b"impl Collect for Store {} impl Reader {} fn main() { if yes { a(); } else { b(); } while ready { c(); } for n in ns { d(); } items[3..=5]; 1 + 2 }";
    check_node_fields()?;
    let log = PointLog::default();
    let linked = contract::provider(log.clone()).map_err(|err| err.to_string())?;
    let mut reader = linked.as_ref().walk.as_ref().open();

    let mut symbols = Symbols::default();
    for fields in [
        FieldRequest::Wanted,
        FieldRequest::Unwanted,
        FieldRequest::Wanted,
    ] {
        let offset = log.snapshot()?.len();
        let mut spans = Ok(());
        reader
            .visit(
                VisitRequest {
                    request: WalkRequest {
                        path: SourcePath::from("src/main.rs"),
                        file: FileId::from(1_u32),
                        source: ByteSlice::from(SOURCE),
                        fields,
                        fills: FillDemand::Unwanted,
                    },
                    naming: LanguageNaming::Detected,
                    notes: NoteRequest::Unwanted,
                    words: WordRequest::Unwanted,
                },
                &mut symbols,
                &mut |file, _| {
                    if fields == FieldRequest::Wanted {
                        spans = check_field_spans(file.tree, SOURCE);
                    }
                },
            )
            .map_err(|err| format!("field walk: {err:?}"))?;
        let events = log.selected(offset, |name| matches!(name, WALK | FIELDS))?;
        if fields == FieldRequest::Unwanted {
            assert_eq!(
                events,
                [Event::Enter(WALK), Event::Leave(WALK, 1)],
                "unrequested fields must not start a pass"
            );
            continue;
        }
        assert_eq!(
            events,
            [
                Event::Enter(WALK),
                Event::Enter(FIELDS),
                Event::Leave(FIELDS, 0),
                Event::Leave(WALK, 1)
            ],
            "one classification span inside the worker walk"
        );
        spans?;
    }
    Ok(())
}

/// Exact spellings and source order for the nested expressions in the walk fixture.
fn check_field_spans(tree: &FileColumns, source: &[u8]) -> Result<(), String> {
    for (role, expected) in [
        ("name", &["main", "n"][..]),
        ("lhs", &["1"][..]),
        ("op", &["..=", "+"][..]),
        ("rhs", &["2"][..]),
        ("base", &["items"][..]),
        ("index", &["3..=5"][..]),
        ("start", &["3"][..]),
        ("end", &["5"][..]),
        ("tail-expr", &["1 + 2"][..]),
        ("condition", &["yes", "ready"][..]),
        ("then-branch", &["{ a(); }"][..]),
        ("else-branch", &["{ b(); }"][..]),
        ("loop-body", &["{ c(); }", "{ d(); }"][..]),
        ("iterable", &["ns"][..]),
        ("trait", &["Collect"][..]),
        ("self-ty", &["Store", "Reader"][..]),
    ] {
        let code = include_str!("../fixtures/field_names/expected.txt")
            .lines()
            .position(|spelling| spelling == role)
            .ok_or_else(|| format!("unknown fixture field {role}"))?;
        let field = FieldCode(u16::try_from(code).map_err(|error| error.to_string())?);
        let found = tree[field]
            .iter()
            .map(|at| {
                let span = Element::from((tree, *at)).span;
                source.get(
                    usize::try_from(u32::from(span.start)).ok()?
                        ..usize::try_from(u32::from(span.end)).ok()?,
                )
            })
            .collect::<Vec<_>>();
        assert_eq!(
            found,
            expected
                .iter()
                .map(|word| Some(word.as_bytes()))
                .collect::<Vec<_>>(),
            "{role}"
        );
    }
    Ok(())
}

/// Inspect this request before its tree and symbols are released.
struct Writers<const N: usize> {
    /// Pairs of point names for each selected writer.
    writers: [(Relation, &'static str, &'static str); N],
    /// Expected observations for this input.
    counts: [usize; N],
}
impl<const N: usize> CheckFile for Writers<N> {
    fn inspect(
        self,
        file: NumberedFile<'_>,
        _symbols: &mut Symbols,
        facts: &mut impl FileFactsServicePort,
    ) {
        let Self { writers, counts } = self;

        for ((relation, _, _), count) in writers.into_iter().zip(counts) {
            let demand = contract::all_columns(
                ryo_provider_fixtures::catalog(QuietKit)
                    .kinds(relation)
                    .len(),
            );
            let mut first = ColumnSink::default();
            let mut again = ColumnSink::default();
            for sink in [&mut first, &mut again] {
                let answer =
                    super::tables_fake::fill(facts, relation, &demand, file.fact_words, sink);
                assert_eq!(
                    answer,
                    FactAnswer::Answered(FillExtent::Asked),
                    "{relation:?}"
                );
            }
            assert_eq!(
                first.columns.first().map_or(0, Vec::len),
                count,
                "{relation:?}"
            );
            assert_eq!(first.columns, again.columns, "repeated {relation:?}");
        }
    }
}

/// Inspect this request before its tree and symbols are released.
struct Repeat {
    /// Relation under inspection.
    relation: Relation,
    /// Number of published macro argument segments.
    segments: usize,
}
impl CheckFile for Repeat {
    fn inspect(
        self,
        file: NumberedFile<'_>,
        _symbols: &mut Symbols,
        facts: &mut impl FileFactsServicePort,
    ) {
        let Self { relation, segments } = self;
        assert_eq!(
            EmbeddedSpans::from(file.tree).count(),
            segments,
            "live macro segments"
        );

        let demand = contract::all_columns(
            ryo_provider_fixtures::catalog(QuietKit)
                .kinds(relation)
                .len(),
        );
        let mut first = ColumnSink::default();
        let mut repeated = ColumnSink::default();
        for sink in [&mut first, &mut repeated] {
            let answer = super::tables_fake::fill(facts, relation, &demand, file.fact_words, sink);
            assert_eq!(
                answer,
                FactAnswer::Answered(FillExtent::Asked),
                "{relation:?}"
            );
        }
        assert!(
            first.columns.first().is_some_and(|rows| !rows.is_empty()),
            "empty {relation:?}"
        );
        assert_eq!(first.columns, repeated.columns, "repeated {relation:?}");
    }
}

/// Compare every node, including nested macro segments whose absolute IDs shift.
fn check_node_fields() -> Result<(), String> {
    let linked = contract::provider(QuietKit).map_err(|err| err.to_string())?;
    let mut reader = linked.as_ref().walk.open();
    let trees = ryo_provider_fixtures::trees(QuietKit);
    let source = b"impl Collect for Store {} impl Reader {} fn main() { if yes { a(); } else { b(); } items[..end]; m!(inner!(if ok { 1 } else { 2 }), ..=n); }";
    let mut baseline = Vec::new();
    for words in [WordRequest::Wanted, WordRequest::NodesOnly] {
        let visit = VisitRequest {
            request: WalkRequest {
                path: SourcePath::from("fields.rs"),
                file: FileId::from(1),
                source: ByteSlice::from(source.as_slice()),
                fields: FieldRequest::Wanted,
                fills: FillDemand::Unwanted,
            },
            naming: LanguageNaming::Detected,
            notes: NoteRequest::Unwanted,
            words,
        };
        reader
            .visit(visit, &mut Symbols::default(), &mut |file, _| {
                let tree = file.tree;
                let count = usize::from(FileSummary::from(tree).elements);
                let mut ids = vec![None; count];
                let mut rows = Vec::new();
                for (at, slot) in (0..=u32::MAX).map(Position::from).zip(&mut ids) {
                    if trees.lookup().form_of(tree, at) == ElementForm::Node {
                        *slot = Some(rows.len());
                        rows.push(Element::from((tree, at)));
                    } else {
                        assert_eq!(words, WordRequest::Wanted, "deferred visit emitted tokens");
                    }
                }
                let id = |at: Position| {
                    ids.get(usize::try_from(u32::from(at)).unwrap_or(usize::MAX))
                        .copied()
                        .flatten()
                };
                let expansions = EmbeddedSpans::from(tree)
                    .map(|span| (id(span.root), id(span.host)))
                    .collect::<Vec<_>>();
                assert_eq!(
                    expansions.len(),
                    3,
                    "expected both arguments and nested argument"
                );
                let nodes = rows
                    .iter()
                    .map(|row| (row.kind, row.span, id(row.parent), row.field))
                    .collect::<Vec<_>>();
                for name in ["trait", "self-ty", "then-branch", "else-branch", "end"] {
                    assert!(
                        rows.iter().any(|row| file
                            .fields
                            .0
                            .get(usize::from(u16::from(row.field)))
                            .is_some_and(|field| <&str>::from(*field) == name)),
                        "{name}"
                    );
                }
                if words == WordRequest::Wanted {
                    baseline.push((nodes, expansions));
                } else {
                    assert_eq!(
                        baseline,
                        [(nodes, expansions)],
                        "node fields, parents and macro hosts"
                    );
                }
            })
            .map_err(|err| format!("field parity: {err:?}"))?;
    }
    Ok(())
}

/// Capture raw columns so an interrupted file cannot hide stale indexes by sorting.
struct IndexedRows<'a> {
    /// Unsorted fact columns for all requested relations.
    columns: &'a mut ColumnSink,
    /// Unwind after all three indexes have been populated.
    interrupt: bool,
}
impl CheckFile for IndexedRows<'_> {
    fn inspect(
        self,
        file: NumberedFile<'_>,
        _symbols: &mut Symbols,
        facts: &mut impl FileFactsServicePort,
    ) {
        for relation in [
            Relation::Inherits,
            Relation::ExpressionShape,
            Relation::SourceLocation,
        ] {
            let demand = contract::all_columns(
                ryo_provider_fixtures::catalog(QuietKit)
                    .kinds(relation)
                    .len(),
            );
            let mut sink = ColumnSink::default();
            let answer =
                super::tables_fake::fill(facts, relation, &demand, file.fact_words, &mut sink);
            assert_eq!(
                answer,
                FactAnswer::Answered(FillExtent::Asked),
                "{relation:?}"
            );
            assert!(
                sink.columns
                    .first()
                    .is_some_and(|column| !column.is_empty()),
                "{relation:?}"
            );
            self.columns.columns.extend(sink.columns);
        }
        if self.interrupt {
            panic::resume_unwind(Box::new("interrupted visitor"));
        }
    }
}

/// Compare the next file on the interrupted worker with a clean worker.
fn check_interrupted_visit() -> Result<(), String> {
    let linked = contract::provider(QuietKit).map_err(|err| err.to_string())?;
    let walk = linked.as_ref().walk.as_ref();
    let mut reader = walk.open();
    let visit = |source: &'static str| VisitRequest {
        request: WalkRequest {
            path: SourcePath::from("worker.rs"),
            file: FileId::from(1),
            source: ByteSlice::from(source.as_bytes()),
            fields: FieldRequest::Wanted,
            fills: FillDemand::Unwanted,
        },
        naming: LanguageNaming::Detected,
        notes: NoteRequest::Unwanted,
        words: WordRequest::Unwanted,
    };
    let Err(interrupted) = panic::catch_unwind(AssertUnwindSafe(|| {
        super::tables_fake::check_file(
            &mut reader,
            visit("struct A; impl T for A {} fn a(){ 1 }"),
            &mut Symbols::default(),
            IndexedRows {
                columns: &mut ColumnSink::default(),
                interrupt: true,
            },
        )
    })) else {
        return Err("visitor did not unwind".to_owned());
    };
    assert_eq!(
        interrupted.downcast_ref::<&str>(),
        Some(&"interrupted visitor"),
        "only the deliberate interruption may unwind"
    );
    let next = visit("struct B;\nimpl U for B {}\nfn b(){ let value = 2 + 3; value }");
    let mut expected = ColumnSink::default();
    let mut actual = ColumnSink::default();
    for (worker, columns) in [
        (&mut walk.open(), &mut expected),
        (&mut reader, &mut actual),
    ] {
        super::tables_fake::check_file(
            worker,
            next,
            &mut Symbols::default(),
            IndexedRows {
                columns,
                interrupt: false,
            },
        )
        .map_err(|err| format!("reuse: {err:?}"))?;
    }
    assert_eq!(
        actual.columns, expected.columns,
        "reused reader must equal a fresh one"
    );
    Ok(())
}
