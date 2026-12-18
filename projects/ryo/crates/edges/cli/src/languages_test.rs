//! Proves the skips of the languages this build links are what the walks read: the languages' own
//! declarations, not a list a test hands in.

use crate::edge::Edge;
use crate::factory;
use crate::languages::{LanguageRegistry, Registered};
use crate::output::progress::ProgressSlot;
use crate::output::render::factory as rendering;
use crate::output::render::types::{Destination, Format};
use VocabularyEvent::{Begin, BeginKinds, End, EndKinds};
use instrumentation::recording::Recorder;
use instrumentation::{Instruments, MeasurementCount, Off, OutcomeName, PointName};
use ryo_language::{
    ByteSlice, Bytes, Dictionaries, EntryObservation, FieldRequest, FileId, FilePath,
    FilesServicePort, FillCompleteness, GivenProjectInventory, LanguageError, LanguageNaming,
    LanguagePort as _, LanguagePortService, Languages, ManifestName, NoteRequest, ObservedEntries,
    ObservedEntryState, PerFileSupport, PrimaryFileRole, ProjectContextServicePort,
    ProjectFileRows, ProjectInputsServicePort as _, ProjectRequest, ProjectSearchScope,
    ProjectToRead, Relation, Repository, RootPath, SourcePath, Symbols, SyntaxCompleteness,
    VisitRequest, WalkRequest, WordRequest,
};
use ryo_query::inbound::use_cases::rows::interface::RowsUseCase as _;
use ryo_query::{Cell, MemoryBudget, RowLimit, RunRequest, Slot, WorkerCount};
use ryo_ryoql::{QueryView, RyoQlQuery};
use ryo_table::row_lookup::types::IndexSpare;
use ryo_table::table::interface::TableServicePort as _;
use ryo_tree::trees::interface::TreesServicePort;
use std::path::Path;
use std::process::Command;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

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
struct VocabularyTrace(Arc<Mutex<Vec<VocabularyEvent>>>);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum VocabularyEvent {
    Begin,
    BeginKinds,
    EndKinds,
    End,
}

impl Instruments for VocabularyTrace {
    type Start = &'static str;

    fn enter(&self, point: PointName) -> Self::Start {
        let name = <&str>::from(point);
        let event = match name {
            "language.vocabulary" => Begin,
            _ if name.ends_with("::kind_names") => BeginKinds,
            _ => return name,
        };
        self.0.lock().expect("trace lock").push(event);
        name
    }

    fn leave(&self, start: Self::Start, _: &[MeasurementCount]) {
        let event = match start {
            "language.vocabulary" => End,
            _ if start.ends_with("::kind_names") => EndKinds,
            _ => return,
        };
        self.0.lock().expect("trace lock").push(event);
    }

    fn outcome(&self, _: PointName, _: OutcomeName) {}
}

/// Each linked walk reads its ordered kinds once inside the registry's vocabulary span.
/// A detached recorder loses the nested event even when all its answers are correct.
#[test]
fn every_registered_walk_records_kind_names_inside_the_root_vocabulary_span() {
    let kit = VocabularyTrace::default();
    let registered = LanguageRegistry::new(
        kit.clone(),
        |kit| ryo_language::factory::new(kit).files(),
        |kit| ryo_language::factory::new(kit).context(),
    )
    .connect()
    .expect("link every registered walk");
    let languages = &registered.languages.0;
    assert!(!languages.is_empty());
    let events = kit.0.lock().expect("trace lock");
    let mut groups = events.chunks(4);
    for language in languages {
        assert_eq!(
            groups.next(),
            Some([Begin, BeginKinds, EndKinds, End].as_slice()),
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
    let kit = Recorder::default();
    let registry = LanguageRegistry::new(
        kit.clone(),
        |kit| ryo_language::factory::new(kit).files(),
        |kit| ryo_language::factory::new(kit).context(),
    );
    let registered = registry.clone().connect().expect("all nine languages link");
    let found = walk(registered, directory.path());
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
    assert_eq!(
        found,
        vec!["src/a.rs".to_owned(), "src/b.rs".to_owned()],
        "skipped directories from linked languages are not entered"
    );

    // Register with a fresh dictionary per provider. An added file must be visible
    // on the second walk while all the same directory exclusions still apply.
    std::fs::write(directory.path().join("src/c.rs"), "fn added() {}\n").expect("add source");
    let table = ryo_table::factory::new(kit.clone(), IndexSpare::default());
    let trees = ryo_tree::factory::new(kit.clone(), table.row_lookup());
    let languages =
        crate::languages::register(&registry, &trees, || ryo_symbols::factory::new(kit.clone()))
            .expect("register with independent dictionaries");
    let direct = Registered {
        languages,
        dictionaries: ryo_symbols::factory::new(kit.clone()),
        trees,
        kit,
    };
    let observed = walk(direct, directory.path());
    assert_eq!(observed, ["src/a.rs", "src/b.rs", "src/c.rs"]);
}

/// Run the production query against a particular provider registration.
fn walk(
    registered: Registered<
        Recorder,
        impl Dictionaries<Instruments = Recorder>,
        impl TreesServicePort,
    >,
    directory: &Path,
) -> Vec<String> {
    let kit = registered.kit.clone();
    let root = RootPath::from(directory.to_string_lossy().into_owned());
    let edge = Edge::new(
        root,
        WorkerCount::from(1_u32),
        registered,
        rendering::render(
            Format::Quiet,
            ProgressSlot::default(),
            Destination::Console,
            kit,
        ),
    );
    let rows_use_case =
        factory::rows(&edge.project, MemoryBudget::Machine).expect("query run composition builds");
    let query = RyoQlQuery::try_from(QueryView::from(
        "let f = select file from \"function\"; emit f subject \"file\" key(\"file\");",
    ))
    .expect("valid query");
    let report = rows_use_case
        .rows(RunRequest {
            root: directory.to_path_buf(),
            queries: vec![query],
            limit: RowLimit::default(),
        })
        .expect("rows run succeeds");
    let mut found: Vec<String> = report
        .rows
        .iter()
        .filter_map(|row| match row.cells.first() {
            Some(Slot::Value(Cell::File(path))) => Some(path.as_ref().to_owned()),
            _ => None,
        })
        .collect();
    found.sort();
    found
}

/// The linked set declares the directories of the nine languages it links.
#[test]
fn the_linked_languages_declare_their_directories() {
    let registered = LanguageRegistry::new(
        Off,
        |kit| ryo_language::factory::new(kit).files(),
        |kit| ryo_language::factory::new(kit).context(),
    )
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

/// Every registered language must report `FillCompleteness::Complete` on a syntax-complete file
/// without unconditionally forcing eager upfront semantic fills.
#[test]
fn all_registered_languages_report_complete_fills_on_clean_syntax() {
    let registered = LanguageRegistry::new(
        Off,
        |kit| ryo_language::factory::new(kit).files(),
        |kit| ryo_language::factory::new(kit).context(),
    )
    .connect()
    .expect("all registered languages link");

    for connection in &registered.languages.0 {
        let lang_name: &str = connection.name().as_ref();
        let (path, source) = clean_sample_for(lang_name);
        let mut reader = connection.walk().open();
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
            .visit(visit_req, &mut symbols, &mut |file, _| {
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
            })
            .unwrap_or_else(|err| panic!("walk failed for `{lang_name}`: {err:?}"));
        assert!(saw_visit, "walk consumer must run for `{lang_name}`");
    }
}

/// HTML fragments include implied nodes and properties without source bytes.
#[test]
fn source_locations_report_the_html_fragment_file() {
    let directory = tempfile::tempdir().expect("sample directory");
    std::fs::write(directory.path().join("sample.html"), "<p>sample</p>")
        .expect("write HTML sample");
    let registered = LanguageRegistry::new(
        Off,
        |kit| ryo_language::factory::new(kit).files(),
        |kit| ryo_language::factory::new(kit).context(),
    )
    .connect()
    .expect("registered walks");
    let edge = Edge::new(
        RootPath::from(directory.path().to_string_lossy().into_owned()),
        WorkerCount::from(1_u32),
        registered,
        rendering::render(
            Format::Quiet,
            ProgressSlot::default(),
            Destination::Console,
            Off,
        ),
    );
    let reader = factory::rows(&edge.project, MemoryBudget::Machine).expect("query worker");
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
    let Some(Slot::Value(Cell::File(path))) = row.cells.first() else {
        panic!("expected the file cell")
    };
    assert_eq!(AsRef::<str>::as_ref(path), "sample.html");
}

/// Compare selected walk and project metadata with recording disabled. Both paths share the
/// generated provider list. This checks whether their order agrees.
/// Tastemaker's `idiomatic.ryo.language/provider-composition` separately checks both builders and
/// the bindings passed to `link!`. Matching metadata alone cannot establish that wiring.
#[test]
fn standalone_and_cli_agree_on_provider_order_and_selected_metadata_with_recording_off() {
    let root = LanguageRegistry::new(
        Off,
        |kit| ryo_language::factory::new(kit).files(),
        |kit| ryo_language::factory::new(kit).context(),
    );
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

/// Override only the project classifier, leaving every parser and reader unchanged.
struct SelectedManifest;

impl FilesServicePort for SelectedManifest {
    fn primary_role_from_manifests(
        &self,
        path: SourcePath<'_>,
        _names: impl Iterator<Item = ManifestName>,
    ) -> PrimaryFileRole {
        if path.as_ref() == "custom.probe" {
            PrimaryFileRole::Configuration
        } else {
            PrimaryFileRole::Source
        }
    }
}

#[test]
fn every_provider_uses_the_classifier_chosen_at_the_edge() {
    let ordinary = LanguageRegistry::new(
        Off,
        |kit| ryo_language::factory::new(kit).files(),
        |kit| ryo_language::factory::new(kit).context(),
    )
    .connect()
    .expect("native classifiers");
    let selected = LanguageRegistry::new(
        Off,
        |_| SelectedManifest,
        |kit| ryo_language::factory::new(kit).context(),
    )
    .connect()
    .expect("injected classifiers");
    assert!(!ordinary.languages.0.is_empty());
    assert_eq!(ordinary.languages.0.len(), selected.languages.0.len());
    for (native, custom) in ordinary.languages.0.iter().zip(&selected.languages.0) {
        assert_eq!(native.name(), custom.name());
        let name = native.name();
        assert_eq!(
            native
                .project()
                .primary_role(SourcePath::from("custom.probe")),
            PrimaryFileRole::Source,
            "{name:?}",
        );
        assert_eq!(
            custom
                .project()
                .primary_role(SourcePath::from("custom.probe")),
            PrimaryFileRole::Configuration,
            "{name:?}",
        );
        assert_eq!(
            custom
                .project()
                .primary_role(SourcePath::from("other.probe")),
            PrimaryFileRole::Source,
            "{name:?}",
        );
    }
}

/// Deliberately omit the first observation. A provider must use this selected policy,
/// and the host must reject the resulting incomplete answer.
struct TruncatedContext<C> {
    context: C,
    receipts: Arc<AtomicUsize>,
}

impl<C> ProjectContextServicePort for TruncatedContext<C>
where
    C: ProjectContextServicePort,
{
    fn receipt<'a>(&'a self, entries: &'a ObservedEntries) -> &'a [EntryObservation] {
        let _previous = self.receipts.fetch_add(1, Ordering::Relaxed);
        match self.context.receipt(entries) {
            [_, rest @ ..] => rest,
            [] => &[],
        }
    }

    fn state(&self, entries: &ObservedEntries, path: &FilePath) -> ObservedEntryState {
        self.context.state(entries, path)
    }
}

#[test]
fn every_project_uses_the_selected_context_even_when_no_relation_matches() {
    let receipts = Arc::new(AtomicUsize::new(0));
    let registry = LanguageRegistry::new(
        Off,
        |kit| ryo_language::factory::new(kit).files(),
        |kit| TruncatedContext {
            context: ryo_language::factory::new(kit).context(),
            receipts: Arc::clone(&receipts),
        },
    );
    let standalone = registry.standalone_links().expect("standalone providers");
    let registered = registry.connect().expect("registered providers");
    let observed = ObservedEntries::new(vec![
        EntryObservation {
            path: FilePath::from("first".to_owned()),
            state: ObservedEntryState::File,
        },
        EntryObservation {
            path: FilePath::from("second".to_owned()),
            state: ObservedEntryState::Missing,
        },
    ]);
    let per_file = ObservedEntries::new(vec![EntryObservation {
        path: FilePath::from("local".to_owned()),
        state: ObservedEntryState::Directory,
    }]);
    assert!(!standalone.is_empty());
    assert_eq!(standalone.len(), registered.languages.0.len());
    for language in standalone.iter().chain(&registered.languages.0) {
        let project = language.project();
        let mut symbols = Symbols::default();
        let mut rows = ProjectFileRows::new();
        for wanted in [&[][..], &[Relation::PackageDependency][..]] {
            let request = ProjectRequest {
                root: &RootPath::from("repo".to_owned()),
                repository: Repository::Given,
                search_scope: &ProjectSearchScope::default(),
                given_inventory: &GivenProjectInventory::default(),
                observed_entries: &observed,
                manifests: &[],
                files: &[],
                notes: &[],
                wanted,
            };
            let before = receipts.load(Ordering::Relaxed);
            let answer = project
                .project(&request, &mut symbols, &mut rows)
                .expect("project read");
            assert_eq!(answer.observed_entries, &observed.as_slice()[1..]);
            assert_eq!(
                receipts.load(Ordering::Relaxed),
                before + 1,
                "{:?} {wanted:?}",
                language.name()
            );
            if wanted.is_empty() && project.per_file_support() == PerFileSupport::Supported {
                let local = project
                    .file_rows(
                        &request,
                        FileId::from(0_u32),
                        &Bytes::default(),
                        &per_file,
                        &mut symbols,
                        &mut rows,
                    )
                    .expect("unmatched per-file read");
                assert_eq!(local.observed_entries, []);
                assert_eq!(
                    receipts.load(Ordering::Relaxed),
                    before + 2,
                    "{:?}",
                    language.name()
                );
            }
        }
    }

    assert_incomplete_receipt_rejected(registered.languages, &observed);
}

/// Validate independently of the selected policy before committing any provider output.
fn assert_incomplete_receipt_rejected(languages: Languages, observed: &ObservedEntries) {
    let host = LanguagePortService::new(languages, Off);
    let project = ProjectToRead {
        root: &RootPath::from("repo".to_owned()),
        repository: Repository::Given,
        search_scope: &ProjectSearchScope::default(),
        given_inventory: &GivenProjectInventory::default(),
        observed_entries: observed,
        manifests: &[],
        files: &[],
        notes: &[],
        wanted: &[Relation::PackageDependency],
    };
    let rejected = host.project(
        &project,
        &mut Symbols::default(),
        &mut ProjectFileRows::new(),
    );
    let LanguageError::Manifest { reason } = rejected.expect_err("incomplete receipt");
    assert_eq!(
        reason.as_ref(),
        "project observation receipt differs from the engine's batch"
    );
}

/// Run the shipping generator with a partial provider checkout, isolated from the workspace.
#[test]
fn discovery_reports_missing_manifests_and_imports_only_selected_provider_policies() {
    let checkout = tempfile::tempdir().expect("scratch checkout");
    let cli = checkout.path().join("edges/cli");
    let adapter = checkout.path().join("languages/adapters/example");
    std::fs::create_dir_all(&cli).expect("CLI directory");
    std::fs::create_dir_all(adapter.join("src")).expect("provider sources");
    std::fs::write(cli.join("Cargo.toml"), "[dependencies]\n").expect("CLI manifest");
    let generator = cli.join(format!("generate{}", std::env::consts::EXE_SUFFIX));
    let built = Command::new("rustc")
        .env("CARGO_MANIFEST_DIR", &cli)
        .arg("--edition=2024")
        .arg(concat!(env!("CARGO_MANIFEST_DIR"), "/build.rs"))
        .arg("-o")
        .arg(&generator)
        .status()
        .expect("compile the registry generator");
    assert!(built.success());
    let output = Command::new(&generator)
        .current_dir(&cli)
        .env("CARGO_MANIFEST_DIR", &cli)
        .output()
        .expect("discover providers");
    assert!(!output.status.success());
    let diagnostic = String::from_utf8(output.stderr).expect("registry diagnostic");
    assert!(
        diagnostic.contains("missing ../../languages/adapters/example/Cargo.toml"),
        "{diagnostic}"
    );

    let providers = checkout.path().join("languages/adapters");
    std::fs::rename(adapter, providers.join("go")).expect("Go provider");
    std::fs::create_dir_all(providers.join("css/src")).expect("CSS provider");
    for name in ["go", "css"] {
        std::fs::write(providers.join(name).join("Cargo.toml"), "[package]\n")
            .expect("provider manifest");
    }
    std::fs::create_dir_all(cli.join("src")).expect("registry output directory");
    std::fs::write(
        cli.join("Cargo.toml"),
        "[dependencies]\nryo_go.workspace = true\nryo_css.workspace = true\n",
    )
    .expect("select providers");
    let generated = Command::new(&generator)
        .current_dir(&cli)
        .output()
        .expect("generate registry");
    assert!(
        generated.status.success(),
        "{}",
        String::from_utf8_lossy(&generated.stderr)
    );
    let module = std::fs::read_to_string(cli.join("src/languages.rs")).expect("generated module");
    assert_eq!(module.matches("use ryo_language::TermsService;").count(), 1);
    assert!(module.contains("use ryo_language::TargetRoles;"));
    assert!(!module.contains("ryo_python"));
    let css = module.find("let linked_css").expect("CSS registration");
    let go = module.find("let linked_go").expect("Go registration");
    assert!(css < go);

    // A provider with its own source and diagnostics must not pull either default into scope.
    std::fs::rename(providers.join("go"), providers.join("rust")).expect("Rust provider");
    std::fs::rename(providers.join("css"), checkout.path().join("unlinked")).expect("unlink CSS");
    std::fs::write(
        cli.join("Cargo.toml"),
        "[dependencies]\nryo_rust.workspace = true\n",
    )
    .expect("select only Rust");
    let rust = Command::new(generator)
        .current_dir(&cli)
        .output()
        .expect("generate Rust registry");
    assert!(
        rust.status.success(),
        "{}",
        String::from_utf8_lossy(&rust.stderr)
    );
    let rust_module = std::fs::read_to_string(cli.join("src/languages.rs")).expect("Rust registry");
    assert!(rust_module.contains("use ryo_language::ExpansionRoles;"));
    for unused in ["SourceTextService", "DiagnosticRowsService", "TermsService"] {
        assert!(!rust_module.contains(unused), "unexpected {unused}");
    }
}
