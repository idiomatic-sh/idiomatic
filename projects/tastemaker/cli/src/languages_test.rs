//! Proves the skips of the languages this build links are what the walks read: the languages' own declarations, not a list a test hands in.

use tastemaker_core::outbound::repository::factory::disk;
use tastemaker_core::outbound::repository::interface::RepositoryPort as _;
use tastemaker_values::domain::files::types::MachinePath;
use tastemaker_values::domain::paths::types::RepoPath;

/// Dependency, environment and build directories at the root and nested, and one source file.
const FILES: [&str; 7] = [
    "node_modules/x.js",
    "pkg/node_modules/v.js",
    ".venv/lib/y.py",
    "target/z.rs",
    "pkg/target/w.rs",
    "src/a.ts",
    "src/lib.py",
];

/// The line `explain` prints for the directory `name`, over a workspace on disk, composed as the command composes it.
fn listed(name: &str) -> Option<String> {
    use tastemaker_core::inbound::use_cases::explain::interface::ExplainUseCase as _;
    use tastemaker_core::inbound::use_cases::explain::types::{Asked, ExplainRequest};

    let directory = crate::resources::workspace::check::fixtures::workspace();
    let directory_edge = crate::resources::workspace::check::fixtures::edge(&directory);
    let report = crate::resources::workspace::explain::composition::build(&directory_edge.store)
        .ok()?
        .explain(ExplainRequest {
            start: MachinePath(directory.path().display().to_string().into()),
            asked: Asked::Workspace,
        })
        .ok()?;
    let prefix = format!("- `{name}`: ");
    report
        .sections
        .into_iter()
        .flat_map(|section| section.lines)
        .map(|line| line.0.to_string())
        .find(|line| line.starts_with(&prefix))
}

/// `explain` lists a directory with the languages that declare it, from the linked set.
#[test]
fn the_linked_languages_are_listed_with_the_directories_they_declare() {
    let node = listed("node_modules").expect("node_modules is listed");
    // TypeScript reads JavaScript files too, so it alone declares the directory Node installs packages into.
    assert!(
        node.contains("typescript") && !node.contains("javascript"),
        "{node}"
    );
    assert!(listed(".venv").is_some_and(|line| line.contains("python")));
    assert!(listed("target").is_some_and(|line| line.contains("rust")));
}

/// A walk of the repository, built as the commands build it, does not go into the directories the linked languages declare.
#[test]
fn the_walk_does_not_enter_the_directories_the_linked_languages_declare() {
    let directory = tempfile::tempdir().expect("a temporary directory");
    for file in FILES {
        let path = directory.path().join(file);
        std::fs::create_dir_all(path.parent().expect("a directory")).expect("a directory");
        std::fs::write(path, "x").expect("a file");
    }
    let root = MachinePath(directory.path().display().to_string().into());
    let found = disk(
        crate::languages::skipped().expect("built-in language registration"),
        crate::resources::workspace::check::fixtures::edge(&directory).store,
    )
    .open(&root)
    .walk(&RepoPath::default())
    .expect("a walk")
    .files
    .into_iter()
    .map(|path| path.0.to_string())
    .collect::<Vec<_>>();
    assert_eq!(found, ["src/a.ts", "src/lib.py"]);
}

/// The ryo analysis adapter executes real language queries over the linked languages, not only `Languages::default()`.
#[test]
fn the_analysis_adapter_runs_queries_over_real_linked_languages() {
    use tastemaker_core::outbound::analysis::factory;
    use tastemaker_core::outbound::analysis::interface::AnalysisPort as _;
    use tastemaker_core::outbound::analysis::types::{
        AnalysisRequest, AnalysisSettings, Corpus, GivenFile, Hosted, Memory,
    };
    use tastemaker_core::outbound::scheduler::factory::pool;
    use tastemaker_core::outbound::scheduler::types::WorkerCount;
    use tastemaker_values::domain::applications::types::{
        CellValue, GlobText, LintRuleId, PlannedRule,
    };
    use tastemaker_values::domain::contracts::types::RenderedContent;
    use tastemaker_values::domain::definitions::types::QueryText;

    let adapter = factory::ryo(
        crate::languages::linked().expect("built-in language registration"),
        AnalysisSettings {
            pool: pool(WorkerCount(1)),
            memory: Memory::Machine,
        },
    );
    let report = adapter
        .lint(AnalysisRequest {
            root: MachinePath(".".into()),
            rules: vec![PlannedRule {
                id: LintRuleId("rust-defines".into()),
                query: QueryText(
                    "let d = select * from \"defines\" where name = \"greet\"; emit d subject \"file\" key(\"name\");"
                        .into(),
                ),
                parameters: std::collections::BTreeMap::new(),
                include: vec![GlobText("**/*.rs".into())],
                exclude: Vec::new(),
            }],
            placed: Vec::new(),
            corpus: Corpus::Given(vec![GivenFile {
                path: RepoPath("src/lib.rs".into()),
                text: RenderedContent("pub fn greet() {}\n".into()),
            }]),
            beside: Vec::new(),
            hosted: Hosted::Nothing,
        })
        .expect("lint over linked languages succeeds");
    assert_eq!(
        report.findings.len(),
        1,
        "finds the Rust function definition"
    );
    assert_eq!(&*report.findings[0].path.0, "src/lib.rs");
    assert!(
        report.findings[0]
            .cells
            .iter()
            .any(|cell| &*cell.name.0 == "name"
                && matches!(&cell.value, CellValue::Text(text) if &*text.0 == "greet")),
        "captures the real symbol name: {:?}",
        report.findings[0].cells
    );
}
