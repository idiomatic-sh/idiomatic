//! Proves the skips of the languages this build links are what the walks read: the languages' own
//! declarations, not a list a test hands in.

use instrumentation::Off;
use ryo_language::Connected as _;
use ryo_language::RootPath;
use ryo_query::inbound::use_cases::rows::interface::RowsUseCase as _;
use ryo_query::{MemoryBudget, RowLimit, RunRequest, WorkerCount};
use ryo_ryoql::{QueryView, RyoQlQuery};

use crate::edge::Edge;
use crate::languages::LanguageRegistry;
use crate::output::progress::ProgressSlot;
use crate::output::render::factory::render;
use crate::output::render::types::Format;
use crate::resources::query::run::composition::{RunSettings, build, build_pool};

/// Dependency, environment, and build directories at the root and nested, plus two source files.
const FILES: [&str; 7] = [
    "node_modules/x.rs",
    "pkg/node_modules/v.rs",
    ".venv/lib/y.rs",
    "target/z.rs",
    "pkg/target/w.rs",
    "src/a.rs",
    "src/b.rs",
];

/// Capture nested calls made while the registry links each walk.
#[derive(Clone, Default)]
struct VocabularyTrace(std::sync::Arc<std::sync::Mutex<Vec<VocabularyEvent>>>);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum VocabularyEvent {
    Begin,
    Kinds,
    End,
}

impl instrumentation::Instruments for VocabularyTrace {
    type Start = &'static str;

    fn enter(&self, point: instrumentation::PointName) -> Self::Start {
        let name = <&str>::from(point);
        let event = match name {
            "language.vocabulary" => VocabularyEvent::Begin,
            _ if name.ends_with("::kind_names") => VocabularyEvent::Kinds,
            _ => return name,
        };
        self.0.lock().expect("trace lock").push(event);
        name
    }

    fn leave(&self, start: Self::Start, _: &[instrumentation::MeasurementCount]) {
        if start == "language.vocabulary" {
            self.0
                .lock()
                .expect("trace lock")
                .push(VocabularyEvent::End);
        }
    }

    fn outcome(&self, _: instrumentation::PointName, _: instrumentation::OutcomeName) {}
}

/// Each linked walk reads its ordered kinds once inside the registry's vocabulary span.
/// A detached recorder loses the nested event even when all its answers are correct.
#[test]
fn every_registered_walk_records_its_vocabulary_on_the_root_kit() {
    use VocabularyEvent::{Begin, End, Kinds};
    let kit = VocabularyTrace::default();
    let registered = LanguageRegistry::new(kit.clone())
        .connect()
        .expect("link every registered walk");
    let languages = &registered.languages.0;
    assert!(!languages.is_empty());
    let events = kit.0.lock().expect("trace lock");
    let mut groups = events.chunks(3);
    for language in languages {
        assert_eq!(
            groups.next(),
            Some([Begin, Kinds, End].as_slice()),
            "vocabulary events for {:?}",
            language.name(),
        );
    }
    assert_eq!(groups.next(), None, "unexpected vocabulary events");
}

/// `query run` does not enter the directories the linked languages declare.
#[test]
fn the_walk_does_not_enter_the_directories_the_linked_languages_declare() {
    let directory = tempfile::tempdir().expect("a temporary directory");
    for file in FILES {
        let path = directory.path().join(file);
        std::fs::create_dir_all(path.parent().expect("a parent directory")).expect("create dir");
        std::fs::write(path, "fn item() {}\n").expect("write source file");
    }
    let kit = instrumentation::recording::Recorder::default();
    let registered = LanguageRegistry::new(kit.clone())
        .connect()
        .expect("all nine languages link");
    let root = RootPath::from(directory.path().to_string_lossy().into_owned());
    let edge = Edge::new(
        root,
        WorkerCount::from(1_u32),
        registered,
        render(
            Format::Quiet,
            ProgressSlot::default(),
            crate::output::render::types::Destination::Console,
            kit.clone(),
        ),
    );
    let settings = RunSettings::from_edge(&edge, MemoryBudget::Machine);
    let worker_pool = build_pool(settings.machine, kit.clone());
    let rows_use_case =
        build(&settings, &edge.registered, worker_pool).expect("query run composition builds");
    let query = RyoQlQuery::try_from(QueryView::from(
        "let f = select file from \"function\"; emit f subject \"file\" key(\"file\");",
    ))
    .expect("valid query");
    let report = rows_use_case
        .rows(RunRequest {
            root: directory.path().to_path_buf(),
            queries: vec![query],
            limit: RowLimit::default(),
        })
        .expect("rows run succeeds");
    let snapshot = kit.snapshot().expect("balanced worker measurements");
    // One active language on one worker opens its reader and its layers once across both files.
    for (point, expected) in [
        ("language.open", 1_u64),
        ("language.open.layer", 1),
        ("language.walk", 2),
    ] {
        let calls = snapshot
            .threads
            .values()
            .filter_map(|thread| thread.points.get(point))
            .map(|sample| sample.calls)
            .sum::<u64>();
        assert_eq!(calls, expected, "CLI reader lifecycle at {point}");
    }
    for point in [
        "language.connection.register",
        "symbols.intern",
        "tree.numbering.postings",
    ] {
        assert!(
            snapshot
                .threads
                .values()
                .any(|thread| thread.points.contains_key(point)),
            "missing {point}"
        );
    }
    let mut found: Vec<String> = report
        .rows
        .iter()
        .filter_map(|row| match row.cells.first() {
            Some(ryo_query::Slot::Value(ryo_query::Cell::File(path))) => {
                Some(path.as_ref().to_owned())
            }
            _ => None,
        })
        .collect();
    found.sort();
    assert_eq!(
        found,
        vec!["src/a.rs".to_owned(), "src/b.rs".to_owned()],
        "skipped directories from linked languages are not entered"
    );
}

/// The linked set declares the directories of the nine languages it links.
#[test]
fn the_linked_languages_declare_their_directories() {
    let registered = LanguageRegistry::new(Off)
        .connect()
        .expect("all nine languages link");
    assert_eq!(
        registered.languages.0.len(),
        9_usize,
        "all nine v2 languages are linked"
    );
    let declared = registered.skipped();
    for name in ["node_modules", ".venv", "target"] {
        assert!(
            declared.contains(&name),
            "expected linked languages to skip `{name}`, got {declared:?}"
        );
    }
}

/// Returns a clean, syntax-complete `(path, source)` sample for each registered language name.
fn clean_sample_for(name: &str) -> (&'static str, &'static [u8]) {
    match name {
        "css" => ("sample.css", b"body { color: red; }\n"),
        "go" => ("sample.go", b"package main\nfunc main() {}\n"),
        "html" => (
            "sample.html",
            b"<!doctype html><html><body>hi</body></html>\n",
        ),
        "json" => ("sample.json", b"{\"ok\": true}\n"),
        "markdown" => ("sample.md", b"# Heading\n\nParagraph.\n"),
        "python" => ("sample.py", b"def f(x):\n    return x + 1\n"),
        "rust" => ("sample.rs", b"fn f(x: i32) -> i32 { x + 1 }\n"),
        "toml" => ("sample.toml", b"[pkg]\nname = \"demo\"\n"),
        "typescript" => (
            "sample.ts",
            b"export function f(x: number): number { return x + 1; }\n",
        ),
        other => panic!(
            "unrecognized registered language `{other}`: add a clean sample to enforce the uniform lazy fills_are_complete contract"
        ),
    }
}

/// Prepare the exact catalog columns used by a direct registered fill.
fn relation_shape(relation: ryo_language::Relation) -> ryo_table::Shape {
    use ryo_language::{Catalog as _, CatalogService};
    use ryo_table::{Shape, ShapeColumn};

    Shape::from(
        CatalogService
            .columns(relation)
            .iter()
            .map(|&column| ShapeColumn {
                name: <&str>::from(CatalogService.column_name(column))
                    .to_owned()
                    .into(),
                kind: CatalogService.kind(column),
            })
            .collect::<Vec<_>>(),
    )
}

/// Every registered language must report `FillCompleteness::Complete` on a syntax-complete file
/// without unconditionally forcing eager upfront semantic fills.
#[test]
fn all_registered_languages_report_complete_fills_on_clean_syntax() {
    use ryo_language::{
        ByteSlice, FieldRequest, FileId, FileTrees as _, FillCompleteness, LanguageNaming,
        NoteRequest, SourcePath, Symbols, SyntaxCompleteness, VisitRequest, WalkRequest,
        WordRequest,
    };

    use crate::resources::query::run::composition::worker_stores;
    use ryo_language::Relation;
    use ryo_table::{Count, StoreFactory as _, StoredRead as _, Tables as _, WorkerShare};

    let kit = instrumentation::recording::Recorder::default();
    let registered = LanguageRegistry::new(kit.clone())
        .connect()
        .expect("all registered languages link");

    let stores = worker_stores(kit.clone());
    let mut store = stores.worker(WorkerShare(Count::from(1)));
    let shape = relation_shape(Relation::SourceLocation);
    let prepared = store.prepare(&shape);

    for connection in &registered.languages.0 {
        let lang_name: &str = connection.name().as_ref();
        let (path, source) = clean_sample_for(lang_name);
        let mut reader = connection.walk().open();
        let mut tree = registered.trees.empty();
        let mut symbols = Symbols::default();
        let mut saw_visit = false;
        let visit_req = VisitRequest {
            request: WalkRequest {
                path: SourcePath::from(path),
                file: FileId::from(0_u32),
                source: ByteSlice::from(source),
                fields: FieldRequest::Unwanted,
            },
            naming: LanguageNaming::Detected,
            notes: NoteRequest::Unwanted,
            words: WordRequest::Unwanted,
        };
        reader
            .visit(visit_req, &mut tree, &mut symbols, &mut |file, _| {
                saw_visit = true;
                assert_eq!(
                    file.completeness.syntax,
                    SyntaxCompleteness::Complete,
                    "clean sample for `{lang_name}` must parse with SyntaxCompleteness::Complete"
                );
                assert_eq!(
                    file.facts.fills_are_complete(),
                    FillCompleteness::Complete,
                    "language `{lang_name}` must report FillCompleteness::Complete on a clean file without forcing eager upfront fills"
                );
                // Direct dispatch ensures the generated method and collection reader both run.
                let mut output = store.write_filled(&prepared);
                let answer = file.facts.fill(Relation::SourceLocation,
                    &ryo_language::Demand::Exists, file.fact_words, &mut output);
                assert_eq!(answer, ryo_language::FactAnswer::Answered(ryo_language::FillExtent::Asked), "{lang_name}");
                let written = store.filled(output).expect("valid location columns");
                assert!(usize::from(store.raw(&written).rows()) > 0, "locations for {lang_name}");
            })
            .unwrap_or_else(|err| panic!("walk failed for `{lang_name}`: {err:?}"));
        assert!(saw_visit, "walk consumer must run for `{lang_name}`");
        let trace = kit.snapshot().expect("balanced provider spans");
        let provider = format!("ryo_{lang_name}::");
        for suffix in [
            "::walk::service::source_location",
            "::SourceLocationItem.fill",
        ] {
            let calls: u64 = trace
                .threads
                .values()
                .flat_map(|thread| thread.points.iter())
                .filter(|(name, _)| name.starts_with(&provider) && name.ends_with(suffix))
                .map(|(_, point)| point.calls)
                .sum();
            assert_eq!(
                calls, 1,
                "expected one {suffix} on the registry recorder for {lang_name}"
            );
        }
    }
}

#[test]
fn malformed_input_records_one_diagnostic_batch_per_shared_reader() {
    use ryo_language::{
        ByteSlice, FieldRequest, FileId, FileTrees as _, LanguageNaming, NoteRequest, SourcePath,
        Symbols, VisitRequest, WalkRequest, WordRequest,
    };

    use crate::resources::query::run::composition::worker_stores;
    use ryo_language::Relation;
    use ryo_table::{Count, StoreFactory as _, StoredRead as _, Tables as _, WorkerShare};

    let kit = instrumentation::recording::Recorder::default();
    let registered = LanguageRegistry::new(kit.clone())
        .connect()
        .expect("all registered languages link");

    let scratch = instrumentation::recording::Recorder::default();
    let stores = worker_stores(scratch.clone());
    let mut store = stores.worker(WorkerShare(Count::from(1)));
    let shape = relation_shape(Relation::SyntaxError);
    let prepared = store.prepare(&shape);

    let mut providers = std::collections::BTreeSet::new();
    for connection in &registered.languages.0 {
        let name: &str = connection.name().as_ref();
        // Rust projects diagnostics from its native syntax tree in a separate reader.
        if name == "rust" {
            continue;
        }
        assert!(providers.insert(name), "duplicate registration for {name}");
        let (path, clean) = clean_sample_for(name);
        let mut source = clean.to_vec();
        source.push(0xff);
        let calls = |recorder: &instrumentation::recording::Recorder| -> u64 {
            recorder
                .snapshot()
                .expect("balanced provider spans")
                .threads
                .values()
                .filter_map(|thread| thread.points.get("language.diagnostics.rows"))
                .map(|point| point.calls)
                .sum()
        };
        let before = calls(&kit);
        let mut reader = connection.walk().open();
        let mut tree = ryo_language::FileTreeFactory::new(scratch.clone()).empty();
        let mut visits = 0_usize;
        let mut symbols = Symbols::default();
        let visit = VisitRequest {
            request: WalkRequest {
                path: SourcePath::from(path),
                file: FileId::from(7_u32),
                source: ByteSlice::from(source.as_slice()),
                fields: FieldRequest::Unwanted,
            },
            naming: LanguageNaming::Detected,
            notes: NoteRequest::Unwanted,
            words: WordRequest::Unwanted,
        };
        reader
            .visit(visit, &mut tree, &mut symbols, &mut |file, _| {
                visits += 1;
                let mut output = store.write_filled(&prepared);
                let answer = file.facts.fill(
                    Relation::SyntaxError,
                    &ryo_language::Demand::Exists,
                    file.fact_words,
                    &mut output,
                );
                assert_eq!(
                    answer,
                    ryo_language::FactAnswer::Answered(ryo_language::FillExtent::Asked),
                    "{name}"
                );
                let written = store.filled(output).expect("valid syntax error columns");
                assert!(
                    usize::from(store.raw(&written).rows()) > 0,
                    "diagnostics for {name}"
                );
            })
            .unwrap_or_else(|err| panic!("walk failed for {name}: {err:?}"));
        assert_eq!(visits, 1, "one visit for {name}");
        assert_eq!(
            calls(&scratch),
            0,
            "diagnostic batch escaped to the scratch recorder for {name}"
        );
        assert_eq!(
            calls(&kit),
            before + 1,
            "one diagnostic batch on the selected recorder for {name}"
        );
    }
    assert_eq!(
        providers.len(),
        8,
        "each shared diagnostic provider visited"
    );
}

/// HTML fragments include implied nodes and properties without source bytes.
#[test]
fn source_locations_report_the_html_fragment_file() {
    let directory = tempfile::tempdir().expect("sample directory");
    std::fs::write(directory.path().join("sample.html"), "<p>sample</p>")
        .expect("write HTML sample");
    let registered = LanguageRegistry::new(Off)
        .connect()
        .expect("registered walks");
    let edge = Edge::new(
        RootPath::from(directory.path().to_string_lossy().into_owned()),
        WorkerCount::from(1_u32),
        registered,
        render(
            Format::Quiet,
            ProgressSlot::default(),
            crate::output::render::types::Destination::Console,
            Off,
        ),
    );
    let settings = RunSettings::from_edge(&edge, MemoryBudget::Machine);
    let reader = build(
        &settings,
        &edge.registered,
        build_pool(settings.machine, Off),
    )
    .expect("query worker");
    let query = RyoQlQuery::try_from(QueryView::from(
        r#"let f = select file from "source-location"; emit f subject "file" key("file");"#,
    ))
    .expect("source location query");
    let report = reader
        .rows(RunRequest {
            root: directory.path().to_path_buf(),
            queries: vec![query],
            limit: RowLimit::default(),
        })
        .expect("read HTML source locations");
    let [row] = report.rows.as_slice() else {
        panic!("expected one keyed file")
    };
    let Some(ryo_query::Slot::Value(ryo_query::Cell::File(path))) = row.cells.first() else {
        panic!("expected the file cell")
    };
    assert_eq!(AsRef::<str>::as_ref(path), "sample.html");
}

/// Each project must use the CLI recorder, including providers with no manifests.
#[test]
fn every_registered_project_classifies_paths_on_the_root_recorder() {
    use ryo_language::{PrimaryFileRole, SourcePath};

    let kit = instrumentation::recording::Recorder::default();
    let registered = LanguageRegistry::new(kit.clone())
        .connect()
        .expect("all registered languages link");
    let calls = || {
        kit.snapshot()
            .expect("balanced project scopes")
            .threads
            .values()
            .filter_map(|thread| thread.points.get(
                "ryo_language::author::concepts::files::service::FilesService.primary_role_from_manifests"
            ))
            .map(|point| point.calls)
            .sum::<u64>()
    };
    assert!(!registered.languages.0.is_empty());
    for language in &registered.languages.0 {
        let project = language.project();
        let check = |path: &str, expected| {
            let before = calls();
            assert_eq!(
                project.primary_role(SourcePath::from(path)),
                expected,
                "classification by {:?} for {path}",
                language.name(),
            );
            assert_eq!(
                calls(),
                before + 1,
                "classifier for {:?} at {path}",
                language.name()
            );
        };
        check("pkg/source.example", PrimaryFileRole::Source);
        for &name in project.manifest_names() {
            let basename = <&str>::from(name);
            check(&format!("pkg/{basename}"), PrimaryFileRole::Configuration);
            check(&format!("pkg/other-{basename}"), PrimaryFileRole::Source);
        }
    }
}

/// Compare selected walk and project metadata with recording disabled. Both paths share the
/// generated provider list. This checks whether their order agrees.
/// Tastemaker's `idiomatic.ryo/provider-composition` separately checks both builders and
/// the bindings passed to `link!`. Matching metadata alone cannot establish that wiring.
#[test]
fn standalone_and_cli_agree_on_provider_order_and_selected_metadata_with_recording_off() {
    let root = LanguageRegistry::new(Off);
    let direct = root.standalone_links().expect("standalone languages");
    let registry = root.connect().expect("CLI language registry");
    assert!(
        !direct.is_empty(),
        "expected at least one discovered provider"
    );
    assert_eq!(direct.len(), registry.languages.0.len());
    for (standalone, registered) in direct.iter().zip(&registry.languages.0) {
        let name = standalone.name();
        assert_eq!(
            name,
            registered.name(),
            "standalone and CLI provider order differs"
        );
        assert_eq!(standalone.build(), registered.build(), "{name:?}");
        let walk = standalone.walk();
        let cli = registered.walk();
        assert_eq!(
            walk.configuration_identity(),
            cli.configuration_identity(),
            "{name:?}"
        );
        assert_eq!(walk.kind_count(), cli.kind_count(), "{name:?}");
        assert_eq!(walk.projections(), cli.projections(), "{name:?}");
        assert_eq!(walk.uses_project(), cli.uses_project(), "{name:?}");
        assert_eq!(
            standalone.project().manifest_names(),
            registered.project().manifest_names(),
            "{name:?}"
        );
    }
}
