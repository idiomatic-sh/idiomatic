//! What `query run` promises its caller, one row of `CASES` for each case it has, plus seam proofs
//! over fakes (`QueryUseCase`, `ValidateUseCase`) and the 45 frozen answer byte gate.
use super::connections::CliRefusal;
use super::interface::{RunArguments, RunCommandServicePort as _};
use crate::cases::{Case, CaseName, Expect, Word};
use crate::edge::WiredEdge;
use crate::outcome::Outcome;
use crate::outcome::remedy::Next;
use crate::output::progress::{ProgressMode, ProgressService};
use crate::output::render::factory as render_factory;
use crate::output::render::interface::RenderOutboundPort;
use crate::output::render::types::ProgressGuard;
use crate::output::render::types::{
    AnswerForm, DestinationService, DestinationServicePort as _, Document, EncodedAnswer, Format,
    Held, Opened,
};
use crate::output::{FormatSwitch, ReportWriterServicePort as _};
use crate::resources::{CliRunnerServicePort as _, CommandLine};
use crate::{cases, factory, resources};
use clap::Parser;
use core::fmt::Write as _;
use instrumentation::recording::Recorder;
use instrumentation::{Instruments, Off};
use ryo_engine::rule_budget::types::BudgetCheck;
use ryo_language::InternServicePort as Dictionaries;
use ryo_language::author::concepts::{files, project_context};
use ryo_language::author::types::RootPath;
use ryo_language::connection::concepts::walk_engine::interface::WalkEngineServicePort;
use ryo_language::project::concepts::linked::interface::LinkedServicePort;
use ryo_operators::run::types::StepCount;
use ryo_plan::lower::errors::WrittenText;
use ryo_plan::lower::schema::RuleId;
use ryo_query::inbound::use_cases::query::errors::QueryError;
use ryo_query::inbound::use_cases::query::interface::QueryUseCase;
use ryo_query::inbound::use_cases::query::types::BatchQueryOutcomes;
use ryo_query::inbound::use_cases::query::types::BatchQueryRequests;
use ryo_query::inbound::use_cases::query::types::QueryKeptScopes;
use ryo_query::inbound::use_cases::query::types::{
    BatchQueryRequest, MaxRows as RowLimit, MemorySelection, QueryBatchReport, QueryBuildIdentity,
    QueryCacheKeepOutcome, QueryCacheSnapshot, QueryCell as Cell, QueryCorpus, QueryLanguage,
    QueryNumber as CellNumber, QueryProjectScope, QueryReport, QueryRoundTally, QueryRule,
    QuerySlot as Slot, QueryTableRow as TabularRow, QueryWorkers as WorkerCount,
    RefusalAttribution, RuleApplicability, RulePathFilter, RunReport, RunRequest,
    SchedulerSelection, SessionReportOutput,
};
use ryo_ryoql::check::types::{RefusedKind, RefusedQuery};
use ryo_ryoql::query_tokens::types::{
    Attribution, ByteOffset, QueryOrigin, QuerySourceId, QuerySpan, QueryTrace, QueryView,
    RefusalMessage,
};
use ryo_ryoql::ryo_ql_syntax::schema::RyoQlQuery;
use ryo_table::table::types::{ColumnName as Heading, RowCount};
use ryo_tree::trees::interface::TreesServicePort;
use ryo_validate::inbound::use_cases::validate::errors::ValidateError;
use ryo_validate::inbound::use_cases::validate::interface::ValidateUseCase;
use ryo_validate::inbound::use_cases::validate::types::{ValidateReport, ValidateRequest};
use serde_json::Value as SerdeJsonValue;
use sha2::{Digest as _, Sha256};
use std::collections::BTreeMap;
use std::io::{ErrorKind, Result as IoResult, Write as _};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use tempfile::TempDir;

/// What a row gives the command: either a command line or a focused seam/contract proof.
enum CaseInput {
    /// Command line arguments to run through `RunCommandServicePort`.
    Line(Vec<&'static str>),
    /// Standalone contract or seam verification executed through the `CASES` table.
    Proof(fn()),
}
/// Row input alias required by `idiomatic.arch/command/command-test`.
type Input = CaseInput;
/// Line count printed on success, and how many lines name `notes.txt`.
type Value = (usize, usize);
/// How the command ends when it does not succeed.
type Failure = Outcome;

/// Sample fixture containing two Rust functions.
const SAMPLE: &str = "tests/fixtures/sample";
/// Empty fixture containing only an unclaimed `notes.txt`.
const EMPTY: &str = "tests/fixtures/empty";
/// Manifest fixture containing `pnpm-workspace.yaml` and `notes.txt`.
const MANIFEST: &str = "tests/fixtures/manifest";
/// Local Rust packages fixture path sentinel staged from `tests/fixtures/replay-inputs.json`.
const PACKAGES: &str = "../languages/rust/tests/fixtures/manifests/packages";
/// The file of the fixtures that no language reads.
const STRAY: &str = "notes.txt";
/// Function query used across fixture cases.
const FUNCTIONS: &str =
    "let functions = select * from \"function\"; emit functions subject \"file\" key(\"span\");";
/// Misspelled keyword query.
const MISSPELLED: &str =
    "let functions = selekt * from \"function\"; emit functions subject \"file\" key(\"span\");";
/// Both functions matching either side of `or`.
const EITHER: &str = "let functions = select * from \"function\" where name = \"first\" or name = \"second\"; emit functions subject \"file\" key(\"span\");";
/// One function matching both sides of `or`.
const BOTH: &str = "let functions = select * from \"function\" where name = \"first\" or (name = \"first\" and file = file); emit functions subject \"file\" key(\"span\");";
/// A `where` on a column of the joined side.
const JOINED_SIDE: &str = "let functions = select l.\"file\" as \"f\", l.\"span\" as \"s\" from \"function\" as l join \"function\" as r on l.\"id\" = r.\"id\" where r.\"name\" = \"second\"; emit functions subject f key(s);";
/// A `where` on an unknown column of the joined side.
const JOINED_UNKNOWN: &str = "let functions = select l.\"file\" as \"f\", l.\"span\" as \"s\" from \"function\" as l join \"function\" as r on l.\"id\" = r.\"id\" where r.\"nothing\" = \"second\"; emit functions subject f key(s);";
/// Package dependencies query over the Cargo workspace fixture.
const DEPENDENCIES: &str =
    "let d = select * from \"package-dependency\"; emit d subject source key(source);";
/// Two functions sharing the same key column (`file`).
const SHARED_KEY: &str = "let functions = select \"file\", \"span\" from \"function\"; emit functions subject \"file\" key(\"file\");";

/// Reads a command line into this command's arguments.
#[derive(clap::Parser)]
struct Line {
    /// Where the command line looks for the project.
    #[arg(long)]
    root: Option<String>,
    /// The arguments the line parses into.
    #[command(flatten)]
    arguments: RunArguments,
    /// The format the line chose.
    #[command(flatten)]
    output: FormatSwitch,
}

/// The rows of this command's cases.
const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("the_command_recorder_reaches_root_and_module_grammar_stages"),
        word: Word::Succeeds,
        input: || {
            Input::Proof(|| {
                cases::check_grammar(factory::syntax);
            })
        },
        expect: Expect::Value((0_usize, 0_usize)),
    },
    Case {
        name: CaseName("prints_rows"),
        word: Word::Succeeds,
        input: || Input::Line(vec!["--root", SAMPLE, "--text", FUNCTIONS]),
        expect: Expect::Value((3_usize, 0_usize)),
    },
    Case {
        name: CaseName("prints_one_json_document"),
        word: Word::Succeeds,
        input: || Input::Line(vec!["--root", SAMPLE, "--json", "--text", FUNCTIONS]),
        expect: Expect::Value((1_usize, 0_usize)),
    },
    Case {
        name: CaseName("prints_no_json_when_the_process_holds_more_memory_than_the_budget"),
        word: Word::Fails,
        input: || {
            Input::Line(vec![
                "--root",
                SAMPLE,
                "--json",
                "--memory-budget",
                "100000",
                "--text",
                FUNCTIONS,
            ])
        },
        expect: Expect::Error(Outcome::Error),
    },
    Case {
        name: CaseName("prints_the_columns_and_the_unread_file_when_no_row_matches"),
        word: Word::Succeeds,
        input: || Input::Line(vec!["--root", EMPTY, "--text", FUNCTIONS]),
        expect: Expect::Value((2_usize, 1_usize)),
    },
    Case {
        name: CaseName(
            "the_file_listed_unread_is_the_stray_one_and_not_the_manifest_a_language_reads",
        ),
        word: Word::Succeeds,
        input: || Input::Line(vec!["--root", MANIFEST, "--text", FUNCTIONS]),
        expect: Expect::Value((2_usize, 1_usize)),
    },
    Case {
        name: CaseName("an_or_prints_the_rows_of_either_alternative"),
        word: Word::Succeeds,
        input: || Input::Line(vec!["--root", SAMPLE, "--text", EITHER]),
        expect: Expect::Value((3_usize, 0_usize)),
    },
    Case {
        name: CaseName("a_row_matching_both_alternatives_of_an_or_is_printed_once"),
        word: Word::Succeeds,
        input: || Input::Line(vec!["--root", SAMPLE, "--text", BOTH]),
        expect: Expect::Value((2_usize, 0_usize)),
    },
    Case {
        name: CaseName("a_query_of_a_relation_the_project_fills_prints_its_rows"),
        word: Word::Succeeds,
        input: || Input::Line(vec!["--root", PACKAGES, "--text", DEPENDENCIES]),
        expect: Expect::Value((7_usize, 0_usize)),
    },
    Case {
        name: CaseName("two_queries_print_the_rows_of_each_the_project_relations_included"),
        word: Word::Succeeds,
        input: || {
            Input::Line(vec![
                "--root",
                PACKAGES,
                "--text",
                FUNCTIONS,
                "--text",
                DEPENDENCIES,
            ])
        },
        expect: Expect::Value((11_usize, 0_usize)),
    },
    Case {
        name: CaseName("a_where_on_the_joined_side_keeps_the_rows_it_matches"),
        word: Word::Succeeds,
        input: || Input::Line(vec!["--root", SAMPLE, "--text", JOINED_SIDE]),
        expect: Expect::Value((2_usize, 0_usize)),
    },
    Case {
        name: CaseName("a_where_on_a_column_the_joined_side_lacks_is_an_error"),
        word: Word::Refuses,
        input: || Input::Line(vec!["--root", SAMPLE, "--text", JOINED_UNKNOWN]),
        expect: Expect::Error(Outcome::Error),
    },
    Case {
        name: CaseName("a_wrong_query_is_an_error"),
        word: Word::Refuses,
        input: || Input::Line(vec!["--root", SAMPLE, "--text", MISSPELLED]),
        expect: Expect::Error(Outcome::Error),
    },
    Case {
        name: CaseName("unknown_flag_is_refused"),
        word: Word::Refuses,
        input: || Input::Line(vec!["--bogus", "--text", FUNCTIONS]),
        expect: Expect::Error(Outcome::Failure),
    },
    Case {
        name: CaseName("a_blank_text_is_refused"),
        word: Word::Refuses,
        input: || Input::Line(vec!["--text", ""]),
        expect: Expect::Error(Outcome::Failure),
    },
    Case {
        name: CaseName("fails_when_the_process_holds_more_memory_than_the_budget"),
        word: Word::Fails,
        input: || {
            Input::Line(vec![
                "--root",
                SAMPLE,
                "--memory-budget",
                "100000",
                "--text",
                FUNCTIONS,
            ])
        },
        expect: Expect::Error(Outcome::Error),
    },
    Case {
        name: CaseName("fails_when_the_root_is_a_file"),
        word: Word::Fails,
        input: || {
            Input::Line(vec![
                "--root",
                "tests/fixtures/sample/lib.rs",
                "--text",
                FUNCTIONS,
            ])
        },
        expect: Expect::Error(Outcome::Error),
    },
    Case {
        name: CaseName("fails_when_the_root_is_not_there"),
        word: Word::Fails,
        input: || {
            Input::Line(vec![
                "--root",
                "tests/fixtures/missing",
                "--text",
                FUNCTIONS,
            ])
        },
        expect: Expect::Error(Outcome::Error),
    },
    Case {
        name: CaseName("the_rows_shape_keeps_every_row_and_counts_past_the_limit"),
        word: Word::Succeeds,
        input: || Input::Proof(the_rows_shape_keeps_every_row_and_counts_past_the_limit),
        expect: Expect::Value((0_usize, 0_usize)),
    },
    Case {
        name: CaseName("the_executor_answers_as_the_old_engine_does"),
        word: Word::Succeeds,
        input: || Input::Proof(the_executor_answers_as_the_old_engine_does),
        expect: Expect::Value((0_usize, 0_usize)),
    },
    Case {
        name: CaseName("query_run_names_no_sdk_type"),
        word: Word::Succeeds,
        input: || Input::Proof(query_run_names_no_sdk_type),
        expect: Expect::Value((0_usize, 0_usize)),
    },
    Case {
        name: CaseName("query_run_records_refusal_declarations"),
        word: Word::Succeeds,
        input: || Input::Proof(query_run_records_refusal_declarations),
        expect: Expect::Value((0_usize, 0_usize)),
    },
    Case {
        name: CaseName("query_run_composes_one_scheduler"),
        word: Word::Succeeds,
        input: || Input::Proof(query_run_composes_one_scheduler),
        expect: Expect::Value((0_usize, 0_usize)),
    },
    Case {
        name: CaseName("the_refusal_port_spans_every_validate_refusal"),
        word: Word::Succeeds,
        input: || Input::Proof(the_refusal_port_spans_every_validate_refusal),
        expect: Expect::Value((0_usize, 0_usize)),
    },
    Case {
        name: CaseName("query_run_preserves_output_errors"),
        word: Word::Succeeds,
        input: || Input::Proof(query_run_preserves_output_errors),
        expect: Expect::Value((0_usize, 0_usize)),
    },
    Case {
        name: CaseName("query_run_crosses_lint_once"),
        word: Word::Succeeds,
        input: || Input::Proof(query_run_crosses_lint_once),
        expect: Expect::Value((0_usize, 0_usize)),
    },
    Case {
        name: CaseName("query_run_opens_output_stream_only_after_rows_succeeds"),
        word: Word::Succeeds,
        input: || Input::Proof(query_run_opens_output_stream_only_after_rows_succeeds),
        expect: Expect::Value((0_usize, 0_usize)),
    },
];

/// Stages the self-contained `packages` Cargo workspace from `tests/fixtures/replay-inputs.json`.
fn stage_packages() -> TempDir {
    let dir = tempfile::tempdir().expect("tempdir for packages fixture");
    let raw = std::fs::read_to_string(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/tests/fixtures/replay-inputs.json"
    ))
    .expect("read replay-inputs.json");
    let json: SerdeJsonValue = serde_json::from_str(&raw).expect("parse replay-inputs.json");
    let packages = json["packages"]
        .as_object()
        .expect("packages map in replay-inputs.json");
    for (relative, contents) in packages {
        let target = dir.path().join(relative);
        if let Some(parent) = target.parent() {
            std::fs::create_dir_all(parent).expect("create fixture parent dir");
        }
        std::fs::write(&target, contents.as_str().expect("string fixture content"))
            .expect("write fixture file");
    }
    dir
}

/// Resolves a fixture root, staging `PACKAGES` locally into a temporary directory when requested.
fn resolve_root(root: Option<&str>) -> (String, Option<TempDir>) {
    match root {
        Some(path) if path == PACKAGES => {
            let staged = stage_packages();
            let resolved = staged.path().to_string_lossy().into_owned();
            (resolved, Some(staged))
        }
        Some(path) => (path.to_owned(), None),
        None => (".".to_owned(), None),
    }
}

/// Builds a [`WiredEdge`] for `root`, `format`, `workers`, and `destination` over linked languages.
fn edge_with<I>(
    root: String,
    format: Format,
    workers: WorkerCount,
    destination: DestinationService,
    kit: I,
) -> WiredEdge<
    I,
    impl RenderOutboundPort,
    impl Dictionaries<Instruments = I>,
    impl TreesServicePort,
    impl WalkEngineServicePort + 'static,
    impl LinkedServicePort + 'static,
>
where
    I: Instruments,
{
    let registered = factory::connect_languages(
        kit.clone(),
        files::factory::new,
        project_context::factory::new,
    )
    .expect("all nine languages link");
    factory::build_edge(
        RootPath::from(root),
        workers,
        registered,
        render_factory::render(format, ProgressService::default(), destination, kit),
    )
}

/// Builds a [`WiredEdge`] for `root` and `format` over linked languages with 1 worker.
fn edge_of<I>(
    root: String,
    format: Format,
    kit: I,
) -> WiredEdge<
    I,
    impl RenderOutboundPort,
    impl Dictionaries<Instruments = I>,
    impl TreesServicePort,
    impl WalkEngineServicePort + 'static,
    impl LinkedServicePort + 'static,
>
where
    I: Instruments,
{
    edge_with(
        root,
        format,
        WorkerCount::from(1_u32),
        DestinationService::Console,
        kit,
    )
}

/// Runs `query run` through the production command path and returns its line count and stray count.
fn subject(input: Input) -> Result<Value, Failure> {
    let line = match input {
        Input::Line(line) => line,
        Input::Proof(check) => {
            check();
            return Ok((0_usize, 0_usize));
        }
    };
    let parsed = <Line as Parser>::try_parse_from(std::iter::once("ryo").chain(line))
        .map_err(|_refused| Outcome::Failure)?;
    let (resolved_root, _guard) = resolve_root(parsed.root.as_deref());
    let format = parsed.output.format();
    let held = Held::default();
    let edge = edge_with(
        resolved_root,
        format,
        WorkerCount::from(1_u32),
        DestinationService::Captured(held.clone()),
        Off,
    );
    let outcome = factory::run_query(edge, parsed.arguments);
    let text = String::from_utf8_lossy(&held.take()).into_owned();
    if outcome != Outcome::Success {
        if format == Format::Json {
            assert!(text.is_empty(), "a failed JSON run printed a prefix");
        }
        return Err(outcome);
    }
    Ok((
        text.lines().count(),
        text.lines().filter(|said| said.contains(STRAY)).count(),
    ))
}

#[test]
fn succeeds() {
    cases::run(CASES, Word::Succeeds, subject);
}

#[test]
fn refuses() {
    cases::run(CASES, Word::Refuses, subject);
}

#[test]
fn fails() {
    cases::run(CASES, Word::Fails, subject);
}

/// What one run printed or how it ended.
type Printed = Result<String, String>;

/// Runs `line` through the production query workflow and report writer, returning stdout or error text.
fn printed(line: &[&'static str]) -> Printed {
    let parsed =
        <Line as Parser>::try_parse_from(std::iter::once("ryo").chain(line.iter().copied()))
            .map_err(|refused| refused.to_string())?;
    let (resolved_root, _guard) = resolve_root(parsed.root.as_deref());
    let format = parsed.output.format();
    let held = Held::default();
    let edge = edge_with(
        resolved_root,
        format,
        WorkerCount::from(1_u32),
        DestinationService::Captured(held.clone()),
        Off,
    );
    let options = parsed.arguments.select();
    let request = options
        .input
        .checked(edge.project.start.as_ref().to_owned())
        .map_err(|refused| refused.to_string())?;
    let report = factory::rows(&edge.project, options.memory)
        .map_err(|error| error.to_string())?
        .rows(request)
        .map_err(|error| error.to_string())?;
    let mut stream = DestinationService::Captured(held.clone()).stream();
    for chunk in factory::report_writer(edge.render.document(), Off).stream_report(&report) {
        let text = chunk.map_err(|error| error.to_string())?;
        stream
            .write_all(text.as_bytes())
            .map_err(|error| error.to_string())?;
    }
    stream.flush().map_err(|error| error.to_string())?;
    Ok(String::from_utf8_lossy(&held.take()).into_owned())
}

/// Normalizes variable process resident-memory bytes in budget errors.
fn steady(result: Printed) -> Printed {
    result.map_err(|error| {
        if let Some(rest) = error.strip_prefix("the run holds ") {
            format!(
                "the run holds N{}",
                rest.trim_start_matches(|ch: char| ch.is_ascii_digit())
            )
        } else {
            error
        }
    })
}

/// Every row is kept even when two share a key, and `--limit` counts rows past the limit.
fn the_rows_shape_keeps_every_row_and_counts_past_the_limit() {
    let all = printed(&["--root", SAMPLE, "--text", SHARED_KEY]).expect("the query runs");
    assert_eq!(
        all.lines().count(),
        3_usize,
        "a heading and two rows, though the key is shared: {all}"
    );
    let cut =
        printed(&["--root", SAMPLE, "--text", SHARED_KEY, "--limit", "1"]).expect("the query runs");
    assert_eq!(
        cut.lines().count(),
        3_usize,
        "a heading, one row and the count: {cut}"
    );
    assert!(
        cut.contains("2 rows; showing 1"),
        "every row is counted: {cut}"
    );
}

/// Every line of `CASES` expanded into text, JSON, and `--limit 1`.
fn lines_compared() -> Vec<Vec<&'static str>> {
    let mut lines: Vec<Vec<&'static str>> = Vec::new();
    for case in CASES {
        let Input::Line(line) = (case.input)() else {
            continue;
        };
        if line.contains(&"--bogus") || line.contains(&"") {
            continue;
        }
        lines.push(line.clone());
        let mut json = line.clone();
        json.push("--json");
        lines.push(json);
        let mut limited = line;
        limited.extend(["--limit", "1"]);
        lines.push(limited);
    }
    lines
}

/// Path to the 45 frozen build-139 answers and their digest index.
const FROZEN: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/src/resources/query/run/command_test/frozen"
);

/// Encodes `Printed` in the frozen file format.
fn recorded(result: &Printed) -> String {
    match result {
        Ok(text) => format!("ok\n{text}"),
        Err(error) => format!("err\n{error}"),
    }
}

/// Computes the hex SHA-256 digest of `text`.
fn digest_of(text: &str) -> String {
    let digest = Sha256::digest(text.as_bytes());
    let mut hex = String::with_capacity(digest.len().saturating_mul(2_usize));
    for byte in digest {
        let _written = write!(hex, "{byte:02x}");
    }
    hex
}

/// Byte gate over the 45 frozen `query run` answers.
fn the_executor_answers_as_the_old_engine_does() {
    let mut differing = Vec::new();
    let index = std::fs::read_to_string(format!("{FROZEN}/index.txt"))
        .expect("the index of the frozen answers");
    let lines = lines_compared();
    assert_eq!(
        index.lines().count(),
        lines.len(),
        "one frozen answer for each line"
    );
    for (at, line) in lines.iter().enumerate() {
        let frozen =
            std::fs::read_to_string(format!("{FROZEN}/{at:02}.txt")).expect("a frozen answer");
        let expected = index
            .lines()
            .nth(at)
            .and_then(|entry| entry.split('\t').nth(1_usize))
            .expect("an index entry");
        assert_eq!(
            digest_of(&frozen),
            expected,
            "the frozen answer {at:02} is as it was recorded"
        );
        // The frozen Linux suffix comes from metadata(). Check the full native
        // diagnostic for that same missing root on Windows, after verifying the digest.
        #[cfg(windows)]
        let frozen = if line.contains(&"tests/fixtures/missing") {
            let missing = std::fs::metadata("tests/fixtures/missing").expect_err("missing fixture");
            assert_eq!(missing.kind(), ErrorKind::NotFound);
            frozen.replace(
                "No such file or directory (os error 2)",
                &missing.to_string(),
            )
        } else {
            frozen
        };
        let actual = steady(printed(line));
        if recorded(&actual) != frozen {
            differing.push(format!(
                "{at:02} {line:?}\n  frozen: {frozen:?}\n  new: {actual:?}"
            ));
        }
    }
    assert!(
        differing.is_empty(),
        "{} of the lines differ:\n{}",
        differing.len(),
        differing.join("\n")
    );
}

/// Proves the CLI manifest and `query run` command name no SDK crate or type (REQ-CLI-3).
fn query_run_names_no_sdk_type() {
    let manifest = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/Cargo.toml"))
        .expect("read Cargo.toml");
    assert!(
        !manifest.contains("idiomatic-sh-ryo-sdk"),
        "CLI Cargo.toml must never depend on idiomatic-sh-ryo-sdk"
    );
    let command_src = std::fs::read_to_string(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/src/resources/query/run/command.rs"
    ))
    .expect("read command.rs");
    assert!(
        !command_src.contains("ryo_sdk"),
        "query run command.rs must name no SDK type"
    );
    // Also exercise the public `command()` and `factory::new` entry points so every public item is live.
    let tree = resources::command();
    assert_eq!(tree.get_name(), "ryo", "root clap command is named ryo");
    let runner = factory::new(
        RootPath::from(".".to_owned()),
        WorkerCount::from(1_u32),
        Off,
    );
    let code = runner.run(CommandLine(vec!["ryo".into(), "--version".into()]));
    assert_eq!(
        code,
        std::process::ExitCode::SUCCESS,
        "ryo --version exits 0"
    );
}

/// Exercises the production `rows()` refusal path on syntax and misspelled-kind queries,
/// proving refusal declarations are recorded and misspelled kinds map to `Next::Fix` (not `Next::Report`).
fn query_run_records_refusal_declarations() {
    let kit = Recorder::default();
    let edge = edge_of(SAMPLE.to_owned(), Format::Quiet, kit.clone());
    let use_case = factory::rows(&edge.project, MemorySelection::SysinfoMachine)
        .expect("production rows use case builds");
    let syntax_query = RyoQlQuery::try_from(QueryView::from("let = ;")).expect("nonempty query");
    let syntax_err = use_case
        .rows(RunRequest {
            root: PathBuf::from(SAMPLE),
            queries: vec![syntax_query],
            limit: RowLimit::default(),
        })
        .expect_err("malformed syntax query must be refused");
    assert!(
        matches!(Next::from(&syntax_err), Next::Fix(_)),
        "syntax refusal maps to Next::Fix, got {:?}",
        Next::from(&syntax_err)
    );

    let misspelled_kind = RyoQlQuery::try_from(QueryView::from(
        "let f = select file, span from \"syntax-tree\" where kind = \"functoin\"; emit f subject file key(span);",
    ))
    .expect("nonempty query");
    let kind_err = use_case
        .rows(RunRequest {
            root: PathBuf::from(SAMPLE),
            queries: vec![misspelled_kind],
            limit: RowLimit::default(),
        })
        .expect_err("misspelled kind `functoin` must be refused");
    assert!(
        kind_err.to_string().contains("functoin"),
        "misspelled kind error names `functoin`: {kind_err}"
    );
    assert!(
        matches!(Next::from(&kind_err), Next::Fix(_)),
        "misspelled kind `functoin` must map to Next::Fix (not Next::Report), got {:?}",
        Next::from(&kind_err)
    );

    // Also exercise the production `build_refusal_selection` callback through `QueryUseCase::query`
    // and confirm it attributes a spanned refusal while recording `validate.declarations`.
    let rule_id = RuleId::try_from(WrittenText::from("1".to_owned())).expect("valid rule id");
    let refusal_query = RyoQlQuery::try_from(QueryView::from("let = ;")).expect("nonempty query");
    let query_err = use_case
        .query(BatchQueryRequest {
            root: PathBuf::from(SAMPLE),
            corpus: QueryCorpus::Given(Vec::new()),
            overlay: Vec::new(),
            rules: BTreeMap::from([(
                rule_id,
                QueryRule {
                    observations: Vec::new(),
                    query: refusal_query,
                    applicability: RuleApplicability::Always,
                    parameters: BTreeMap::new(),
                    path_filter: RulePathFilter::default(),
                },
            )]),
            file_globs: Vec::new(),
            host_tables: Vec::new(),
            language: QueryLanguage::Recognized,
            project: QueryProjectScope::default(),
        })
        .expect_err("query() must refuse malformed rule through build_refusal_selection");
    assert!(
        matches!(query_err, QueryError::Rule { .. }),
        "refusal callback must attribute a spanned QueryError::Rule, got {query_err:?}"
    );
    assert!(
        matches!(Next::from(&query_err), Next::Fix(_)),
        "spanned rule refusal maps to Next::Fix"
    );

    let snapshot = kit.snapshot().expect("balanced refusal measurements");
    let decl_calls: u64 = snapshot
        .threads
        .values()
        .filter_map(|thread| thread.points.get("validate.declarations"))
        .map(|sample| sample.calls)
        .sum();
    assert_eq!(
        decl_calls, 1_u64,
        "production refusal path must record validate.declarations exactly once"
    );
}

/// Proves `query_config` selects one shared Rayon scheduler matching machine workers and executes
/// cleanly in both single-worker and multi-worker configurations.
fn query_run_composes_one_scheduler() {
    for workers in [1_u32, 2_u32] {
        let count = WorkerCount::from(workers);
        let edge = edge_with(
            SAMPLE.to_owned(),
            Format::Quiet,
            count,
            DestinationService::Console,
            Off,
        );
        let config = factory::query_config(&edge.project, MemorySelection::SysinfoMachine);
        assert_eq!(
            config.scheduler,
            SchedulerSelection::Rayon(count),
            "query_config must select one shared Rayon scheduler matching {workers} workers"
        );
        let use_case = factory::rows(&edge.project, MemorySelection::SysinfoMachine)
            .expect("rows use case builds");
        use_case
            .verify_scheduler()
            .expect("shared Rayon scheduler verifies cleanly");
        let query = RyoQlQuery::try_from(QueryView::from(FUNCTIONS)).expect("valid query");
        let report = use_case
            .rows(RunRequest {
                root: PathBuf::from(SAMPLE),
                queries: vec![query],
                limit: RowLimit::default(),
            })
            .expect("rows succeeds through shared scheduler");
        assert_eq!(usize::from(report.total), 2_usize);
    }
}

/// Fake [`ValidateUseCase`] returning scripted outcomes for [`CliRefusal`] proof.
struct FakeValidate {
    /// Scripted answer returned on every `validate` call.
    answer: Result<ValidateReport, ValidateError>,
    /// Number of calls observed.
    calls: AtomicUsize,
}

impl ValidateUseCase for FakeValidate {
    fn validate(&self, _request: ValidateRequest) -> Result<ValidateReport, ValidateError> {
        let _prev = self.calls.fetch_add(1_usize, Ordering::SeqCst);
        self.answer.clone()
    }
}

/// Proves [`CliRefusal`] spans `Refused`, `Uncompilable`, and `UnknownKind` (located & unlocated),
/// and preserves `Refusal::Unspanned` when `ValidateUseCase` accepts the query (REQ-CLI-6).
fn the_refusal_port_spans_every_validate_refusal() {
    let query = RyoQlQuery::try_from(QueryView::from(FUNCTIONS)).expect("valid query text");
    let span = QuerySpan {
        start: ByteOffset::from(4_usize),
        end: ByteOffset::from(10_usize),
    };
    let external_origin = QueryOrigin {
        source_id: QuerySourceId::from(QueryView::from("lib.ryoql")),
        span,
        trace: QueryTrace::from(Vec::new()),
    };

    let cases: Vec<(&str, Result<ValidateReport, ValidateError>, bool)> = vec![
        (
            "Refused",
            Err(ValidateError::Refused {
                error: RefusedQuery {
                    kind: RefusedKind::Syntax,
                    message: RefusalMessage::from("bad syntax".to_owned()),
                    span,
                    origin: Attribution::Unlocated,
                },
            }),
            true,
        ),
        (
            "Uncompilable unlocated",
            Err(ValidateError::Uncompilable {
                error: RefusedQuery {
                    kind: RefusedKind::Invalid,
                    message: RefusalMessage::from("cannot lower".to_owned()),
                    span,
                    origin: Attribution::Unlocated,
                },
            }),
            true,
        ),
        (
            "UnknownKind located external",
            Err(ValidateError::UnknownKind {
                reason: RefusalMessage::from("unknown kind".to_owned()),
                origin: Attribution::Located(external_origin),
                span,
            }),
            true,
        ),
        (
            "UnknownKind unlocated",
            Err(ValidateError::UnknownKind {
                reason: RefusalMessage::from("unknown kind".to_owned()),
                origin: Attribution::Unlocated,
                span,
            }),
            true,
        ),
        (
            "Accepted",
            Ok(ValidateReport {
                relations: Vec::new(),
                operators: Vec::new(),
                steps: StepCount::from(1_u64),
            }),
            false,
        ),
    ];

    for (label, answer, expect_spanned) in cases {
        let fake = FakeValidate {
            answer,
            calls: AtomicUsize::new(0_usize),
        };
        let port = CliRefusal::new(fake);
        let result = port.explain(&query, &[]);
        assert_eq!(
            matches!(result, RefusalAttribution::Spanned(_)),
            expect_spanned,
            "case `{label}` expected spanned={expect_spanned}, got {result:?}"
        );
    }
}

/// Counting fake [`QueryUseCase`] proving `query run` crosses `QueryUseCase::rows` exactly once (REQ-CLI-1).
struct FakeRows {
    /// Scripted answer returned on `rows()`.
    answer: Result<RunReport, QueryError>,
    /// Number of `rows()` calls observed.
    calls: Arc<AtomicUsize>,
}

impl QueryUseCase for FakeRows {
    fn query(&self, _request: BatchQueryRequest) -> Result<QueryReport, QueryError> {
        Err(QueryError::Execution {
            reason: "fake rows double handles rows() only".to_owned(),
        })
    }

    fn query_batch(&self, requests: BatchQueryRequests) -> BatchQueryOutcomes<QueryError> {
        BatchQueryOutcomes(
            requests
                .0
                .into_iter()
                .map(|request| self.query(request))
                .collect(),
        )
    }

    fn rows(&self, _request: RunRequest) -> Result<RunReport, QueryError> {
        let _prev = self.calls.fetch_add(1_usize, Ordering::SeqCst);
        self.answer.clone()
    }

    fn check_budget(&self) -> Result<BudgetCheck, QueryError> {
        Ok(BudgetCheck::Fits)
    }

    fn session_report(&self) -> SessionReportOutput {
        SessionReportOutput::Absent
    }

    fn query_batch_with_tally(&self, requests: BatchQueryRequests) -> QueryBatchReport<QueryError> {
        QueryBatchReport {
            results: self.query_batch(requests).0,
            round_tally: QueryRoundTally::default(),
        }
    }

    fn cache_read(&self) -> Result<QueryCacheSnapshot, QueryError> {
        Err(QueryError::Execution {
            reason: "fake rows double handles rows() only".to_owned(),
        })
    }

    fn cache_keep(&self, _scopes: QueryKeptScopes) -> Result<QueryCacheKeepOutcome, QueryError> {
        Err(QueryError::Execution {
            reason: "fake rows double handles rows() only".to_owned(),
        })
    }

    fn cache_build_identity(&self) -> Result<QueryBuildIdentity, QueryError> {
        Err(QueryError::Execution {
            reason: "fake rows double handles rows() only".to_owned(),
        })
    }

    fn verify_scheduler(&self) -> Result<(), QueryError> {
        Ok(())
    }
}

/// Runs a fake `QueryUseCase` through the production command builder and returns its outcome and call count.
fn run_fake_once(
    answer: Result<RunReport, QueryError>,
    format: Format,
    destination: DestinationService,
    recorder: &Recorder,
) -> (Outcome, usize) {
    let calls = Arc::new(AtomicUsize::new(0_usize));
    let render = render_factory::render(format, ProgressService::default(), destination, Off);
    let input = RunArguments {
        text: vec![FUNCTIONS.to_owned()],
        memory_budget: 0_u64,
        limit: 20_u64,
    }
    .select()
    .input;
    let outcome = super::composition::build(
        FakeRows {
            answer,
            calls: Arc::clone(&calls),
        },
        factory::report_writer(render.document(), recorder.clone()),
        render,
        RootPath::from(".".to_owned()),
        recorder.clone(),
    )
    .run(input);
    (outcome, calls.load(Ordering::SeqCst))
}

/// Proves `RunCommandService::run` crosses `QueryUseCase::rows` exactly once, prints the fixed
/// report on success, skips encoding on failure, and skips encoding completely under `--quiet`.
fn query_run_crosses_lint_once() {
    let report = RunReport {
        columns: vec![Heading::from("n".to_owned())],
        rows: vec![TabularRow {
            cells: vec![Slot::Value(Cell::Number(CellNumber::from(42_i64)))],
        }],
        unread: Vec::new(),
        total: RowCount::from(1_usize),
        shown: RowCount::from(1_usize),
        round_tally: QueryRoundTally::default(),
    };
    let recorder = Recorder::default();
    let writes = || {
        let snapshot = recorder.snapshot().expect("balanced report measurements");
        snapshot.threads[&std::thread::current().id()]
            .points
            .get("cli.render.rows")
            .map_or(0_u64, |sample| sample.calls)
    };

    let held = Held::default();
    let (ok_outcome, ok_calls) = run_fake_once(
        Ok(report.clone()),
        Format::Markdown,
        DestinationService::Captured(held.clone()),
        &recorder,
    );
    assert_eq!(ok_outcome, Outcome::Success, "fixed report prints cleanly");
    assert_eq!(
        ok_calls, 1_usize,
        "QueryUseCase::rows crossed once on success"
    );
    assert_eq!(String::from_utf8_lossy(&held.take()), "n\n42\n");
    assert_eq!(writes(), 1, "one measurement for one report");

    let (quiet_outcome, quiet_calls) = run_fake_once(
        Ok(report),
        Format::Quiet,
        DestinationService::Console,
        &recorder,
    );
    assert_eq!(quiet_outcome, Outcome::Success, "quiet run succeeds");
    assert_eq!(
        quiet_calls, 1_usize,
        "QueryUseCase::rows crossed once under --quiet"
    );
    assert_eq!(writes(), 1, "--quiet skips report encoding completely");

    let (err_outcome, err_calls) = run_fake_once(
        Err(QueryError::Query {
            reason: "boom".to_owned(),
        }),
        Format::Markdown,
        DestinationService::Captured(Held::default()),
        &recorder,
    );
    assert_eq!(err_outcome, Outcome::Error, "query refusal returns Error");
    assert_eq!(
        err_calls, 1_usize,
        "QueryUseCase::rows crossed once on error"
    );
    assert_eq!(writes(), 1, "no report measurement after a refused query");
}

/// Counting `Render` double that tracks whether `open_stream` (output/pager opening) was invoked.
#[derive(Clone, Default)]
struct CountingRender {
    /// Completed answers must never be requested for a row stream.
    answer_requests: Arc<AtomicUsize>,
    /// Number of times `open_stream` was called.
    streams_opened: Arc<AtomicUsize>,
    /// Captured bytes written through `open_stream`.
    bytes: Held,
}

impl RenderOutboundPort for CountingRender {
    fn answer_form(&self) -> AnswerForm {
        AnswerForm::Text
    }

    fn write_answer(&self, _answer: IoResult<EncodedAnswer>) -> IoResult<()> {
        let _prev = self.answer_requests.fetch_add(1, Ordering::SeqCst);
        Ok(())
    }

    fn open_stream(&self) -> IoResult<Opened> {
        let _prev = self.streams_opened.fetch_add(1_usize, Ordering::SeqCst);
        Ok(Opened::Direct(
            DestinationService::Captured(self.bytes.clone()).stream(),
        ))
    }

    fn progress_mode(&self) -> ProgressMode {
        ProgressMode::Silent
    }

    fn install_progress(&self) -> ProgressGuard {
        ProgressGuard::Inactive
    }

    fn document(&self) -> Document {
        Document::Lines
    }

    fn settle(&self) {}
}

/// Proves `query run` executes `rows()` before opening the output stream/pager and never opens
/// the stream/pager when `rows()` refuses or fails.
fn query_run_opens_output_stream_only_after_rows_succeeds() {
    let registered =
        factory::connect_languages(Off, files::factory::new, project_context::factory::new)
            .expect("linked languages register");
    let sample_root = RootPath::from(
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join(SAMPLE)
            .to_string_lossy()
            .into_owned(),
    );

    let fail_edge = factory::build_edge(
        sample_root.clone(),
        WorkerCount::from(1_u32),
        registered.clone(),
        CountingRender::default(),
    );
    let bad_args = RunArguments {
        text: vec!["not valid ryoql".to_owned()],
        memory_budget: 0_u64,
        limit: 20_u64,
    };
    let fail_render = fail_edge.render.clone();
    let bad_outcome = factory::run_query(fail_edge, bad_args);
    assert_eq!(bad_outcome, Outcome::Error, "invalid query returns Error");
    assert_eq!(
        fail_render.answer_requests.load(Ordering::SeqCst),
        0,
        "query rows must use the streaming output path"
    );
    assert_eq!(
        fail_render.streams_opened.load(Ordering::SeqCst),
        0_usize,
        "output stream/pager must never be opened when rows() fails"
    );

    let ok_edge = factory::build_edge(
        sample_root,
        WorkerCount::from(1_u32),
        registered,
        CountingRender::default(),
    );
    let ok_args = RunArguments {
        text: vec![FUNCTIONS.to_owned()],
        memory_budget: 0_u64,
        limit: 20_u64,
    };
    let ok_render = ok_edge.render.clone();
    let ok_outcome = factory::run_query(ok_edge, ok_args);
    assert_eq!(ok_outcome, Outcome::Success, "valid query returns Success");
    assert_eq!(
        ok_render.answer_requests.load(Ordering::SeqCst),
        0,
        "query rows must use the streaming output path"
    );
    assert_eq!(
        ok_render.streams_opened.load(Ordering::SeqCst),
        1_usize,
        "output stream/pager opens once after rows() succeeds"
    );
    assert!(
        !ok_render.bytes.take().is_empty(),
        "finished report was written to output stream"
    );
}

/// Exercises the real production `RunCommandService::run` / `deliver()` path against write
/// failures, flush-only failures, and `BrokenPipe` across both JSON (`Document::Whole`) and
/// streamed text (`Document::Lines`) formats.
fn query_run_preserves_output_errors() {
    let input = || {
        RunArguments {
            text: vec![FUNCTIONS.to_owned()],
            memory_budget: 0_u64,
            limit: 20_u64,
        }
        .select()
        .input
    };
    for format in [Format::Json, Format::Terminal] {
        for (destination, expected, label) in [
            (
                DestinationService::Refusing(ErrorKind::BrokenPipe),
                Outcome::Success,
                "BrokenPipe on write",
            ),
            (
                DestinationService::RefusingFlush(ErrorKind::BrokenPipe),
                Outcome::Success,
                "BrokenPipe on flush",
            ),
            (
                DestinationService::Refusing(ErrorKind::StorageFull),
                Outcome::Error,
                "StorageFull on write",
            ),
            (
                DestinationService::RefusingFlush(ErrorKind::StorageFull),
                Outcome::Error,
                "StorageFull on flush",
            ),
        ] {
            let render =
                render_factory::render(format, ProgressService::default(), destination, Off);
            let outcome = super::composition::build(
                FakeRows {
                    answer: Ok(RunReport::default()),
                    calls: Arc::new(AtomicUsize::new(0_usize)),
                },
                factory::report_writer(render.document(), Off),
                render,
                RootPath::from(SAMPLE.to_owned()),
                Off,
            )
            .run(input());
            assert_eq!(outcome, expected, "{format:?} / {label}");
        }
    }
}
