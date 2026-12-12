//! Proves the skips of the languages this build links are what the walks read: the languages' own
//! declarations, not a list a test hands in.

use instrumentation::Off;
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

/// `query run` does not enter the directories the linked languages declare.
#[test]
fn the_walk_does_not_enter_the_directories_the_linked_languages_declare() {
    let directory = tempfile::tempdir().expect("a temporary directory");
    for file in FILES {
        let path = directory.path().join(file);
        std::fs::create_dir_all(path.parent().expect("a parent directory")).expect("create dir");
        std::fs::write(path, "fn item() {}\n").expect("write source file");
    }
    let registered = LanguageRegistry::new(Off)
        .connect()
        .expect("all nine languages link");
    let root = RootPath::from(directory.path().to_string_lossy().into_owned());
    let edge = Edge::new(
        root,
        WorkerCount::from(1_u32),
        registered,
        render(Format::Quiet, ProgressSlot::default()),
        Off,
    );
    let settings = RunSettings::from_edge(&edge, MemoryBudget::Machine);
    let worker_pool = build_pool(settings.machine, Off);
    let rows_use_case =
        build(&settings, &edge.registered, worker_pool, Off).expect("query run composition builds");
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
    let languages = registered.languages();
    assert_eq!(
        languages.0.len(),
        9_usize,
        "all nine v2 languages are linked"
    );
    let declared: Vec<&'static str> = languages
        .skipped()
        .into_keys()
        .map(<&'static str>::from)
        .collect();
    for name in ["node_modules", ".venv", "target"] {
        assert!(
            declared.contains(&name),
            "expected linked languages to skip `{name}`, got {declared:?}"
        );
    }
}

/// Minimal empty `FileProject` double for walking standalone sample files across all languages.
struct EmptyFileProject(ryo_language::ProjectSearchScope);

impl ryo_language::FileProject for EmptyFileProject {
    fn entry(&self, _path: &std::path::Path) -> ryo_language::ObservedEntryState {
        ryo_language::ObservedEntryState::Unknown
    }

    fn entries(&self, _paths: &[ryo_language::FilePath]) -> ryo_language::ObservedEntries {
        ryo_language::ObservedEntries::default()
    }

    fn search_scope(&self) -> &ryo_language::ProjectSearchScope {
        &self.0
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
        ByteSlice, FieldRequest, FileId, FileTree, FillCompleteness, LanguageNaming, NoteRequest,
        ProjectSearchScope, RelationNeeds, SourcePath, Symbols, SyntaxCompleteness, VisitRequest,
        WalkRequest,
    };

    let registered = LanguageRegistry::new(Off)
        .connect()
        .expect("all registered languages link");
    let languages = registered.languages();
    let project = EmptyFileProject(ProjectSearchScope::Undeclared);

    for connection in &languages.0 {
        let lang_name: &str = connection.name().as_ref();
        let (path, source) = clean_sample_for(lang_name);
        let mut reader = connection.walk().open();
        let mut tree = FileTree::default();
        let mut symbols = Symbols::default();
        let mut saw_visit = false;
        let visit_req = VisitRequest {
            request: WalkRequest {
                path: SourcePath::from(path),
                file: FileId::from(0_u32),
                source: ByteSlice::from(source),
                naming: LanguageNaming::Detected,
                notes: NoteRequest::Unwanted,
                fields: FieldRequest::Unwanted,
            },
            needs: RelationNeeds(&[]),
            named: &[],
            project: &project,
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
            })
            .unwrap_or_else(|err| panic!("walk failed for `{lang_name}`: {err:?}"));
        assert!(saw_visit, "walk consumer must run for `{lang_name}`");
    }
}
