//! What `query run` promises its caller, one row of `CASES` for each case it has, plus seam proofs
//! over fakes (`RowsUseCase`, `ValidateUseCase`, `SchedulerOutboundPort`) and the 45 frozen answer byte gate.

use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

use instrumentation::Off;
use ryo_language::ProjectInputsServicePort as _;
use ryo_language::RootPath;
use ryo_query::inbound::use_cases::rows::interface::RowsUseCase;
use ryo_query::outbound::scheduler::types::{JobCount, JobNumber, Spread};
use ryo_query::{
    Cell, CellNumber, Heading, MemoryBudget, Message, Refusal, RefusalOutboundPort as _, RowLimit,
    RowsError, RunReport, RunRequest, SchedulerError, SchedulerOutboundPort, Slot, TabularRow,
    WorkerCount,
};
use ryo_ryoql::{
    Attribution, ByteOffset, QueryOrigin, QuerySourceId, QuerySpan, QueryTrace, QueryView,
    RefusalMessage, RefusedKind, RefusedQuery, RyoQlQuery,
};
use ryo_table::table::types::RowCount;
use ryo_validate::inbound::use_cases::validate::errors::ValidateError;
use ryo_validate::inbound::use_cases::validate::interface::ValidateUseCase;
use ryo_validate::inbound::use_cases::validate::types::ValidateReport;
use ryo_validate::inbound::use_cases::validate::types::ValidateRequest;

use super::connections::CliRefusal;
use super::interface::{RunArguments, RunCommandServicePort as _};
use crate::cases::{Case, CaseName, Expect, Word, run};
use crate::edge::Edge;
use crate::factory::{query_ports, report_writer};
use crate::languages::LanguageRegistry;
use crate::outcome::Outcome;
use crate::output::progress::ProgressSlot;
use crate::output::render::factory::render;
use crate::output::render::interface::{Encoded, Render as _};
use crate::output::render::types::Format;
use crate::resources::{CliRunnerServicePort as _, CommandLine, command};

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

/// A stream the test reads back.
struct Shared(Arc<Mutex<Vec<u8>>>);

impl std::io::Write for Shared {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        self.0
            .lock()
            .map_err(|_poisoned| std::io::Error::other("poisoned"))?
            .extend_from_slice(buf);
        Ok(buf.len())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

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
    output: crate::output::FormatSwitch,
}

/// The rows of this command's cases.
const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("the_command_recorder_reaches_root_and_module_grammar_stages"),
        word: Word::Succeeds,
        input: || {
            Input::Proof(|| {
                crate::cases::check_grammar(crate::factory::syntax);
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
fn stage_packages() -> tempfile::TempDir {
    let dir = tempfile::tempdir().expect("tempdir for packages fixture");
    let raw = std::fs::read_to_string(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/tests/fixtures/replay-inputs.json"
    ))
    .expect("read replay-inputs.json");
    let json: serde_json::Value = serde_json::from_str(&raw).expect("parse replay-inputs.json");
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
fn resolve_root(root: Option<&str>) -> (String, Option<tempfile::TempDir>) {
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

/// Builds an [`Edge`] for `root` and `format` over linked languages.
fn edge_of<I>(
    root: String,
    format: Format,
    kit: I,
) -> Edge<
    I,
    impl crate::output::render::interface::Render,
    impl ryo_language::Dictionaries<Instruments = I>,
    impl ryo_tree::trees::interface::TreesServicePort,
>
where
    I: instrumentation::Instruments,
{
    let registered = LanguageRegistry::new(
        kit.clone(),
        |kit| ryo_language::factory::new(kit).files(),
        |kit| ryo_language::factory::new(kit).context(),
    )
    .connect()
    .expect("all nine languages link");
    Edge::new(
        RootPath::from(root),
        WorkerCount::from(1_u32),
        registered,
        render(
            format,
            ProgressSlot::default(),
            crate::output::render::types::Destination::Console,
            kit,
        ),
    )
}

/// Runs `query run` on one command line and returns its line count and stray count, or its outcome.
fn subject(input: Input) -> Result<Value, Failure> {
    let line = match input {
        Input::Line(line) => line,
        Input::Proof(check) => {
            check();
            return Ok((0_usize, 0_usize));
        }
    };
    let parsed = <Line as clap::Parser>::try_parse_from(std::iter::once("ryo").chain(line))
        .map_err(|_refused| Outcome::Failure)?;
    let (resolved_root, _guard) = resolve_root(parsed.root.as_deref());
    let format = parsed.output.format();
    let edge = edge_of(resolved_root, format, Off);
    let options = parsed.arguments.select();
    let request = options
        .input
        .checked(edge.project.start.as_ref().to_owned())
        .map_err(|_refused| Outcome::Failure)?;
    let printed = Arc::new(Mutex::new(Vec::new()));
    let out = Shared(Arc::clone(&printed));
    let ran = crate::factory::rows(&edge.project, options.memory)
        .map_err(|_failed| Outcome::Error)
        .and_then(|operation| {
            super::composition::build(
                operation,
                report_writer(edge.render.document(), Off),
                edge.render,
                edge.project.start,
                Off,
            )
            .answer(request, out)
            .map_err(|_failed| Outcome::Error)
        });
    if matches!(ran, Err(Outcome::Error)) && format == Format::Json {
        assert!(
            printed.lock().expect("captured output").is_empty(),
            "a failed run printed a prefix"
        );
    }
    ran?;
    let text = printed
        .lock()
        .map(|bytes| String::from_utf8_lossy(&bytes).into_owned())
        .unwrap_or_default();
    Ok((
        text.lines().count(),
        text.lines().filter(|said| said.contains(STRAY)).count(),
    ))
}

#[test]
fn succeeds() {
    run(CASES, Word::Succeeds, subject);
}

#[test]
fn refuses() {
    run(CASES, Word::Refuses, subject);
}

#[test]
fn fails() {
    run(CASES, Word::Fails, subject);
}

/// What one run printed or how it ended.
type Printed = Result<String, String>;

/// Runs `line` through the v2 composition and returns its stdout bytes or error text.
fn printed(line: &[&'static str]) -> Printed {
    let parsed =
        <Line as clap::Parser>::try_parse_from(std::iter::once("ryo").chain(line.iter().copied()))
            .map_err(|refused| refused.to_string())?;
    let (resolved_root, _guard) = resolve_root(parsed.root.as_deref());
    let format = parsed.output.format();
    let edge = edge_of(resolved_root, format, Off);
    let bytes = Arc::new(Mutex::new(Vec::new()));
    let out = Shared(Arc::clone(&bytes));
    let options = parsed.arguments.select();
    let request = options
        .input
        .checked(edge.project.start.as_ref().to_owned())
        .map_err(|refused| refused.to_string())?;
    super::composition::build(
        crate::factory::rows(&edge.project, options.memory).map_err(|error| error.to_string())?,
        report_writer(edge.render.document(), Off),
        edge.render,
        edge.project.start,
        Off,
    )
    .answer(request, out)
    .map_err(|error| error.to_string())?;
    let text = bytes
        .lock()
        .map(|held| String::from_utf8_lossy(&held).into_owned())
        .unwrap_or_default();
    Ok(text)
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
    use core::fmt::Write as _;
    use sha2::Digest as _;
    let digest = sha2::Sha256::digest(text.as_bytes());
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
    let tree = command();
    assert_eq!(tree.get_name(), "ryo", "root clap command is named ryo");
    let runner = crate::factory::new(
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

/// Local recording [`SchedulerOutboundPort`] proving `query run` composes one shared scheduler.
#[derive(Debug, Default)]
struct RecordingScheduler;

impl SchedulerOutboundPort for RecordingScheduler {
    fn spread<J, T, F>(&self, jobs: Vec<J>, work: F) -> Result<Spread<T>, SchedulerError>
    where
        J: Send,
        T: Send,
        F: Fn(JobNumber, J) -> T + Sync,
    {
        let results: Vec<T> = jobs
            .into_iter()
            .enumerate()
            .map(|(idx, job)| {
                let num = JobNumber::from(u32::try_from(idx).unwrap_or(u32::MAX));
                work(num, job)
            })
            .collect();
        Ok(Spread { values: results })
    }

    fn on_owner<T, F>(&self, work: F) -> Result<T, SchedulerError>
    where
        T: Send,
        F: FnOnce() -> T + Send,
    {
        Ok(work())
    }

    fn spread_workers<T, F>(&self, limit: JobCount, work: F) -> Result<Spread<T>, SchedulerError>
    where
        T: Send,
        F: Fn(JobNumber, JobCount) -> T + Sync,
    {
        let count = u32::from(limit).min(1_u32);
        let share = JobCount::from(count);
        let results: Vec<T> = (0_u32..count)
            .map(|idx| work(JobNumber::from(idx), share))
            .collect();
        Ok(Spread { values: results })
    }
}

/// The refusal path has its own validator, built separately from `query validate`.
fn query_run_records_refusal_declarations() {
    let kit = instrumentation::recording::Recorder::default();
    let edge = edge_of(SAMPLE.to_owned(), Format::Quiet, kit.clone());
    let ports = query_ports(
        &edge.project,
        MemoryBudget::Machine,
        Arc::new(RecordingScheduler),
    )
    .expect("compose the CLI run ports");
    let query = RyoQlQuery::try_from(QueryView::from("let = ;")).expect("nonempty query");
    assert!(matches!(
        ports.refusal.refusal(&query, &[]),
        Refusal::Spanned(_)
    ));
    let snapshot = kit.snapshot().expect("balanced refusal");
    let worker = &snapshot.threads[&std::thread::current().id()];
    assert_eq!(worker.points["validate.declarations"].calls, 1);
}

/// Proves `query_ports` places the exact injected `Arc<S>` scheduler into `RowsPorts`.
fn query_run_composes_one_scheduler() {
    let recording = Arc::new(RecordingScheduler);
    let edge = edge_of(SAMPLE.to_owned(), Format::Quiet, Off);
    let ports = query_ports(&edge.project, MemoryBudget::Machine, Arc::clone(&recording))
        .expect("query_ports succeeds");
    assert!(
        Arc::ptr_eq(&ports.scheduler.0, &recording),
        "RowsPorts must hold the exact injected scheduler Arc"
    );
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
                steps: ryo_operators::StepCount::from(1_u64),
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
        let result = port.refusal(&query, &[]);
        assert_eq!(
            matches!(result, Refusal::Spanned(_)),
            expect_spanned,
            "case `{label}` expected spanned={expect_spanned}, got {result:?}"
        );
    }
}

/// Counting fake [`RowsUseCase`] proving `query run` crosses `RowsUseCase::rows` exactly once (REQ-CLI-1).
struct FakeRows {
    /// Scripted answer returned on `rows()`.
    answer: Result<RunReport, RowsError>,
    /// Number of `rows()` calls observed.
    calls: Arc<AtomicUsize>,
}

impl RowsUseCase for FakeRows {
    fn rows(&self, _request: RunRequest) -> Result<RunReport, RowsError> {
        let _prev = self.calls.fetch_add(1_usize, Ordering::SeqCst);
        self.answer.clone()
    }
}

/// Proves `answered_with` calls `RowsUseCase::rows` exactly once and prints either the fixed
/// report or forwards the exact `RowsError` Display text (REQ-CLI-1, REQ-CLI-2).
fn query_run_crosses_lint_once() {
    let query = RyoQlQuery::try_from(QueryView::from(FUNCTIONS)).expect("valid query");
    let request = RunRequest {
        root: std::path::PathBuf::from("."),
        queries: vec![query],
        limit: RowLimit::default(),
    };

    let mut report = RunReport::default();
    report.columns = vec![Heading::from("n")];
    report.rows = vec![TabularRow {
        cells: vec![Slot::Value(Cell::Number(CellNumber::from(42_i64)))],
    }];
    report.total = RowCount::from(1_usize);
    report.shown = RowCount::from(1_usize);

    let ok_calls = Arc::new(AtomicUsize::new(0_usize));
    let ok_fake = FakeRows {
        answer: Ok(report),
        calls: Arc::clone(&ok_calls),
    };
    let bytes = Arc::new(Mutex::new(Vec::new()));
    let text_render = || {
        render(
            Format::Markdown,
            ProgressSlot::default(),
            crate::output::render::types::Destination::Console,
            Off,
        )
    };
    let recorder = instrumentation::recording::Recorder::default();
    let ok_executor = super::composition::build(
        ok_fake,
        report_writer(text_render().document(), recorder.clone()),
        text_render(),
        RootPath::from(".".to_owned()),
        recorder.clone(),
    );
    ok_executor
        .answer(request.clone(), Shared(Arc::clone(&bytes)))
        .expect("fixed report prints cleanly");
    assert_eq!(
        ok_calls.load(Ordering::SeqCst),
        1_usize,
        "rows use case crossed exactly once on success"
    );
    let printed_text = String::from_utf8_lossy(&bytes.lock().expect("lock")).into_owned();
    assert_eq!(
        printed_text, "n\n42\n",
        "printed report matches fixed table"
    );

    let writes = || {
        let snapshot = recorder.snapshot().expect("balanced report measurements");
        snapshot.threads[&std::thread::current().id()].points["cli.render.rows"].calls
    };
    assert_eq!(writes(), 1, "one measurement for one report");

    let expected_err = RowsError::Query {
        reason: Message::from("boom"),
    };
    let err_calls = Arc::new(AtomicUsize::new(0_usize));
    let err_fake = FakeRows {
        answer: Err(expected_err.clone()),
        calls: Arc::clone(&err_calls),
    };
    let err_bytes = Arc::new(Mutex::new(Vec::new()));
    let err_executor = super::composition::build(
        err_fake,
        report_writer(text_render().document(), recorder.clone()),
        text_render(),
        RootPath::from(".".to_owned()),
        recorder.clone(),
    );
    let err = err_executor
        .answer(request, Shared(Arc::clone(&err_bytes)))
        .expect_err("error propagates");
    assert_eq!(writes(), 1, "no report measurement after a refused query");
    assert_eq!(
        err_calls.load(Ordering::SeqCst),
        1_usize,
        "rows use case crossed exactly once on error"
    );
    assert_eq!(
        err.to_string(),
        expected_err.to_string(),
        "forwarded error preserves Display text"
    );
}

/// Counting `Render` double that tracks whether `open_stream` (output/pager opening) was invoked.
#[derive(Clone, Default)]
struct CountingRender {
    /// Completed answers must never be requested for a row stream.
    answer_requests: Arc<AtomicUsize>,
    /// Number of times `open_stream` was called.
    streams_opened: Arc<AtomicUsize>,
    /// Captured bytes written through `open_stream`.
    bytes: crate::output::render::types::Held,
}

impl crate::output::render::interface::Render for CountingRender {
    fn answer_writer<A>(&self) -> Option<impl FnOnce(&A) -> std::io::Result<()>>
    where
        A: Encoded,
    {
        let _prev = self.answer_requests.fetch_add(1, Ordering::SeqCst);
        None::<fn(&A) -> std::io::Result<()>>
    }

    fn open_stream(&self) -> std::io::Result<crate::output::render::types::Opened> {
        let _prev = self.streams_opened.fetch_add(1_usize, Ordering::SeqCst);
        Ok(crate::output::render::types::Opened::Direct(
            crate::output::render::types::Destination::Captured(self.bytes.clone()).stream(),
        ))
    }

    fn progress_shown(&self) -> crate::output::progress::ProgressShown {
        crate::output::progress::ProgressShown::Silent
    }

    fn document(&self) -> crate::output::render::types::Document {
        crate::output::render::types::Document::Lines
    }

    fn settle(&self) {}
}

/// Proves `query run` executes `rows()` before opening the output stream/pager and never opens
/// the stream/pager when `rows()` refuses or fails.
fn query_run_opens_output_stream_only_after_rows_succeeds() {
    let registered = LanguageRegistry::new(
        Off,
        |kit| ryo_language::factory::new(kit).files(),
        |kit| ryo_language::factory::new(kit).context(),
    )
    .connect()
    .expect("linked languages register");
    let sample_root = RootPath::from(
        std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join(SAMPLE)
            .to_string_lossy()
            .into_owned(),
    );

    let fail_edge = Edge::new(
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
    let bad_outcome = crate::factory::run_query(fail_edge, bad_args);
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

    let ok_edge = Edge::new(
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
    let ok_outcome = crate::factory::run_query(ok_edge, ok_args);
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

/// Return the same failure when receiving either a streamed line or a completed document.
struct FailedOutput(std::io::ErrorKind);

impl std::io::Write for FailedOutput {
    fn write(&mut self, _bytes: &[u8]) -> std::io::Result<usize> {
        Err(std::io::Error::new(self.0, "refused report"))
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

/// The command distinguishes downstream closure from a real output failure in both modes.
fn query_run_preserves_output_errors() {
    use super::schemas::RunSchemaError as RunRefusal;
    use std::io::ErrorKind;

    let request = RunRequest {
        root: std::path::PathBuf::from("."),
        queries: vec![RyoQlQuery::try_from(QueryView::from(FUNCTIONS)).expect("valid query")],
        limit: RowLimit::default(),
    };
    for format in [Format::Json, Format::Terminal] {
        let edge = edge_of(SAMPLE.to_owned(), format, Off);
        let executor = super::composition::build(
            FakeRows {
                answer: Ok(RunReport::default()),
                calls: Arc::new(AtomicUsize::new(0)),
            },
            report_writer(edge.render.document(), Off),
            edge.render,
            edge.project.start,
            Off,
        );
        let fail = |kind| {
            executor
                .answer(request.clone(), FailedOutput(kind))
                .expect_err("sink refuses output")
        };
        assert!(matches!(
            fail(ErrorKind::BrokenPipe),
            RunRefusal::OutputClosed
        ));
        assert!(
            matches!(fail(ErrorKind::StorageFull), RunRefusal::Output(reason) if reason == "refused report")
        );
    }
}
