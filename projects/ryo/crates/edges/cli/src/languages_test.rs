//! Proves the skips of the languages this build links are what the walks read: the languages' own
//! declarations, not a list a test hands in.

use instrumentation::Off;
use ryo_language::ProjectInputsServicePort as _;
use ryo_language::RootPath;
use ryo_query::inbound::use_cases::rows::interface::RowsUseCase as _;
use ryo_query::{MemoryBudget, RowLimit, RunRequest, WorkerCount};
use ryo_ryoql::{QueryView, RyoQlQuery};

use crate::edge::Edge;
use crate::factory::rows;
use crate::languages::LanguageRegistry;
use crate::output::progress::ProgressSlot;
use crate::output::render::factory::render;
use crate::output::render::types::Format;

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
    BeginKinds,
    EndKinds,
    End,
}

impl instrumentation::Instruments for VocabularyTrace {
    type Start = &'static str;

    fn enter(&self, point: instrumentation::PointName) -> Self::Start {
        let name = <&str>::from(point);
        let event = match name {
            "language.vocabulary" => VocabularyEvent::Begin,
            _ if name.ends_with("::kind_names") => VocabularyEvent::BeginKinds,
            _ => return name,
        };
        self.0.lock().expect("trace lock").push(event);
        name
    }

    fn leave(&self, start: Self::Start, _: &[instrumentation::MeasurementCount]) {
        let event = match start {
            "language.vocabulary" => VocabularyEvent::End,
            _ if start.ends_with("::kind_names") => VocabularyEvent::EndKinds,
            _ => return,
        };
        self.0.lock().expect("trace lock").push(event);
    }

    fn outcome(&self, _: instrumentation::PointName, _: instrumentation::OutcomeName) {}
}

/// Each linked walk reads its ordered kinds once inside the registry's vocabulary span.
/// A detached recorder loses the nested event even when all its answers are correct.
#[test]
fn every_registered_walk_records_kind_names_inside_the_root_vocabulary_span() {
    use VocabularyEvent::{Begin, BeginKinds, End, EndKinds};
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
    let kit = instrumentation::recording::Recorder::default();
    let registered = LanguageRegistry::new(
        kit.clone(),
        |kit| ryo_language::factory::new(kit).files(),
        |kit| ryo_language::factory::new(kit).context(),
    )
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
    let rows_use_case =
        rows(&edge.project, MemoryBudget::Machine).expect("query run composition builds");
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
    use ryo_language::{
        ByteSlice, FieldRequest, FileId, FillCompleteness, LanguageNaming, NoteRequest, SourcePath,
        Symbols, SyntaxCompleteness, VisitRequest, WalkRequest, WordRequest,
    };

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
        render(
            Format::Quiet,
            ProgressSlot::default(),
            crate::output::render::types::Destination::Console,
            Off,
        ),
    );
    let reader = rows(&edge.project, MemoryBudget::Machine).expect("query worker");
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

/// Compare selected walk and project metadata with recording disabled. Both paths share the
/// generated provider list. This checks whether their order agrees.
/// Tastemaker's `idiomatic.ryo/provider-composition` separately checks both builders and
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

impl ryo_language::FilesServicePort for SelectedManifest {
    fn primary_role_from_manifests(
        &self,
        path: ryo_language::SourcePath<'_>,
        _names: impl Iterator<Item = ryo_language::ManifestName>,
    ) -> ryo_language::PrimaryFileRole {
        if path.as_ref() == "custom.probe" {
            ryo_language::PrimaryFileRole::Configuration
        } else {
            ryo_language::PrimaryFileRole::Source
        }
    }
}

#[test]
fn every_provider_uses_the_classifier_chosen_at_the_edge() {
    use ryo_language::{PrimaryFileRole, SourcePath};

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
    receipts: std::sync::Arc<std::sync::atomic::AtomicUsize>,
}

impl<C> ryo_language::ProjectContextServicePort for TruncatedContext<C>
where
    C: ryo_language::ProjectContextServicePort,
{
    fn receipt<'a>(
        &'a self,
        entries: &'a ryo_language::ObservedEntries,
    ) -> &'a [ryo_language::EntryObservation] {
        let _previous = self
            .receipts
            .fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        match self.context.receipt(entries) {
            [_, rest @ ..] => rest,
            [] => &[],
        }
    }

    fn state(
        &self,
        entries: &ryo_language::ObservedEntries,
        path: &ryo_language::FilePath,
    ) -> ryo_language::ObservedEntryState {
        self.context.state(entries, path)
    }
}

#[test]
fn every_project_uses_the_selected_context_even_when_no_relation_matches() {
    use ryo_language::{
        Bytes, EntryObservation, FileId, FilePath, GivenProjectInventory, ObservedEntries,
        ObservedEntryState, PerFileSupport, ProjectFileRows, ProjectRequest, ProjectSearchScope,
        Relation, Repository, Symbols,
    };
    use std::sync::Arc;
    use std::sync::atomic::{AtomicUsize, Ordering};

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
fn assert_incomplete_receipt_rejected(
    languages: ryo_language::Languages,
    observed: &ryo_language::ObservedEntries,
) {
    use ryo_language::{
        GivenProjectInventory, LanguageError, LanguagePort as _, LanguagePortService,
        ProjectFileRows, ProjectSearchScope, ProjectToRead, Relation, Repository, Symbols,
    };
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
fn discovery_names_the_provider_missing_its_manifest() {
    let checkout = tempfile::tempdir().expect("scratch checkout");
    let cli = checkout.path().join("edges/cli");
    let adapter = checkout.path().join("languages/adapters/example");
    std::fs::create_dir_all(&cli).expect("CLI directory");
    std::fs::create_dir_all(adapter.join("src")).expect("provider sources");
    std::fs::write(cli.join("Cargo.toml"), "[dependencies]\n").expect("CLI manifest");
    let generator = cli.join(format!("generate{}", std::env::consts::EXE_SUFFIX));
    let built = std::process::Command::new("rustc")
        .env("CARGO_MANIFEST_DIR", &cli)
        .arg("--edition=2024")
        .arg(concat!(env!("CARGO_MANIFEST_DIR"), "/build.rs"))
        .arg("-o")
        .arg(&generator)
        .status()
        .expect("compile the registry generator");
    assert!(built.success());
    let output = std::process::Command::new(generator)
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
}
