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
