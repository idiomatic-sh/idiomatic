//! Divan benchmarks for `idiomatic-sh-ryo` driving the public `ryo_cli::resources::CliRunnerServicePort`
//! entry over generated inputs for `query run` and `query validate`.
use divan::{self, Bencher};
use instrumentation::Off;
use ryo_cli::resources::{CliRunnerServicePort, CommandLine};
use ryo_language::author::types::RootPath;
use ryo_query::inbound::use_cases::query::types::QueryWorkers;
use ryo_replay::{
    Capture, OperationId, OracleChecks, Preparation, RecordingKit, ReplayCase, ReplayError, Suite,
};
use std::ffi::OsString;
use std::io::{Error as IoError, Result as IoResult};
use std::path::Path;
use std::process::ExitCode;
use tempfile::TempDir;

#[path = "performance/render/bench.rs"]
mod render;

/// Query used for `query run` and `query validate` benchmarks.
const FUNCTION_QUERY: &str =
    "let f = select name, file, span from \"function\"; emit f subject file key(span);";

/// Builds a temporary directory containing `count` synthetic Rust files.
fn generated_repo(count: usize) -> Option<TempDir> {
    let dir = tempfile::tempdir().ok()?;
    for idx in 0_usize..count {
        let path = dir.path().join(format!("mod_{idx:03}.rs"));
        std::fs::write(&path, format!("pub fn item_{idx}() -> usize {{ {idx} }}\n")).ok()?;
    }
    Some(dir)
}

/// Benchmarks `query run` through `CliRunnerServicePort::run` over 4 and 16 generated files.
#[divan::bench(args = [4_usize, 16_usize])]
fn query_run_entry(bencher: Bencher<'_, '_>, count: usize) {
    let Some(dir) = generated_repo(count) else {
        return;
    };
    let root_text = dir.path().to_string_lossy().into_owned();
    let args = vec![
        OsString::from("ryo"),
        OsString::from("query"),
        OsString::from("run"),
        OsString::from("--quiet"),
        OsString::from("--root"),
        OsString::from(&root_text),
        OsString::from("--text"),
        OsString::from(FUNCTION_QUERY),
    ];
    let runner = ryo_cli::factory::new(RootPath::from(root_text), QueryWorkers::from(1_u32), Off);
    bencher.bench_local(|| {
        let code = runner.run(CommandLine(args.clone()));
        assert_eq!(code, ExitCode::SUCCESS, "query_run_entry must succeed");
        divan::black_box(code)
    });
}

/// Benchmarks `query validate` through `CliRunnerServicePort::run` over 1 and 4 repeated queries.
#[divan::bench(args = [1_usize, 4_usize])]
fn query_validate_entry(bencher: Bencher<'_, '_>, repeats: usize) {
    let args = vec![
        OsString::from("ryo"),
        OsString::from("query"),
        OsString::from("validate"),
        OsString::from("--quiet"),
        OsString::from("--text"),
        OsString::from(FUNCTION_QUERY),
    ];
    let runner = ryo_cli::factory::new(
        RootPath::from(".".to_owned()),
        QueryWorkers::from(1_u32),
        Off,
    );
    bencher.bench_local(|| {
        for _ in 0_usize..repeats {
            let code = divan::black_box(runner.run(CommandLine(args.clone())));
            assert_eq!(code, ExitCode::SUCCESS, "query_validate_entry must succeed");
        }
    });
}

/// One CLI invocation, keeping the input directory alive through execution.
struct Invocation<R> {
    /// Real CLI composition root with one selected production point.
    runner: R,
    /// Complete command line including the executable name.
    command: CommandLine,
    /// Directory holding the one queryable file.
    _root: TempDir,
}

impl<R> Invocation<R>
where
    R: CliRunnerServicePort,
{
    /// Construct the input and load the independent expected bytes.
    fn prepare(
        capture: &Capture,
        bind: impl FnOnce(RootPath, &'static str) -> R,
        point: &'static str,
        command: &str,
        format: &[&str],
        answer: &str,
    ) -> Result<Preparation<Option<Self>, Vec<u8>>, ReplayError> {
        let root = tempfile::tempdir()?;
        std::fs::write(
            root.path().join("example.txt"),
            capture.file("example.txt")?,
        )?;
        let query = std::str::from_utf8(capture.file("files.ryoql")?)
            .map_err(|error| ReplayError::new(error.to_string()))?;
        let args = ["ryo", "query", command]
            .into_iter()
            .chain(format.iter().copied())
            .chain(["--text", query])
            .map(OsString::from)
            .collect();
        let path = root
            .path()
            .to_str()
            .ok_or_else(|| ReplayError::new("non-UTF-8 root"))?;
        let runner = bind(RootPath::from(path.to_owned()), point);
        Ok(Preparation {
            prepared: Some(Self {
                runner,
                command: CommandLine(args),
                _root: root,
            }),
            expected: capture.file(answer)?.to_vec(),
        })
    }

    /// Dispatch one command and refuse unsuccessful exits.
    fn execute(self) -> Result<Vec<u8>, ReplayError> {
        let (status, output) = self.runner.run_captured(self.command);
        if status != ExitCode::SUCCESS {
            return Err(ReplayError::new(format!("unexpected exit {status:?}")));
        }
        Ok(output)
    }
}

/// Keep each clock directly selectable while sharing the command and byte comparison.
macro_rules! command_case {
    ($name:ident, $point:literal, $command:literal, $format:expr, $expected:literal) => {
        command_case!($name, $point, $point, $command, $format, $expected);
    };
    ($name:ident, $operation:literal, $point:literal, $command:literal, $format:expr, $expected:literal) => {
        struct $name;
        impl<F, R> ReplayCase<RecordingKit, F> for $name
        where
            F: FnOnce(RootPath, &'static str) -> R,
            R: CliRunnerServicePort + 'static,
        {
            const OPERATION: OperationId = OperationId::new($operation);
            type Prepared = Option<Invocation<R>>;
            type Expected = Vec<u8>;
            type Output<'a> = Result<Vec<u8>, ReplayError>;
            fn prepare(
                capture: &Capture,
                kit: F,
            ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
                Invocation::prepare(capture, kit, $point, $command, $format, $expected)
            }
            fn run(state: &mut Self::Prepared) -> Self::Output<'_> {
                state
                    .take()
                    .ok_or_else(|| ReplayError::new("invocation already consumed"))?
                    .execute()
            }
            fn verify<'a>(
                expected: &Self::Expected,
                actual: Self::Output<'a>,
                checks: &mut OracleChecks,
            ) where
                Self::Prepared: 'a,
            {
                checks.check(
                    "exit-and-output",
                    actual.and_then(|bytes| {
                        let mut observed = b"success\n".to_vec();
                        observed.extend(bytes);
                        if observed == *expected {
                            Ok(())
                        } else {
                            Err(ReplayError::new(format!("unexpected answer {observed:?}")))
                        }
                    }),
                );
            }
        }
    };
}

command_case!(
    RunnerDispatch,
    "cli.runner",
    "run",
    &["--json"],
    "run.expected"
);
command_case!(
    JsonAnswer,
    "cli.render.json",
    "validate",
    &["--json"],
    "validation.json.expected"
);
command_case!(
    MarkdownAnswer,
    "cli.render.markdown",
    "validate",
    &["--format", "markdown"],
    "validation.text.expected"
);
command_case!(
    TerminalAnswer,
    "cli.render.terminal",
    "validate",
    &["--format", "terminal"],
    "validation.text.expected"
);
command_case!(
    QuietAnswer,
    "cli.render.quiet",
    "validate",
    &["--quiet"],
    "quiet.expected"
);

command_case!(
    RenderRows,
    "cli.render.rows",
    "run",
    &["--json"],
    "run.expected"
);
command_case!(
    RenderLines,
    "cli.render.rows.lines",
    "cli.render.rows",
    "run",
    &["--format", "terminal"],
    "lines.expected.capture"
);
command_case!(
    RunCommand,
    "cli.query.run",
    "run",
    &["--json"],
    "run.expected"
);
command_case!(
    ValidateCommand,
    "cli.query.validate",
    "validate",
    &["--json"],
    "validation.json.expected"
);

/// Run selected CLI operations through the common replay protocol.
fn replay() -> Result<(), ReplayError> {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/commands");
    let capture = Capture::manifest(&dir);
    let mut suite = Suite::from_env(std::io::stdout())?;
    let bind = |kit: RecordingKit| {
        move |root, point| {
            ryo_cli::factory::new(root, QueryWorkers::from(1_u32), kit.at_point(point))
        }
    };
    suite.run_with::<RunnerDispatch, _>(&capture, bind)?;
    suite.run_with::<JsonAnswer, _>(&capture, bind)?;
    suite.run_with::<MarkdownAnswer, _>(&capture, bind)?;
    suite.run_with::<TerminalAnswer, _>(&capture, bind)?;
    suite.run_with::<QuietAnswer, _>(&capture, bind)?;
    suite.run_with::<RenderRows, _>(&capture, bind)?;
    suite.run_with::<RenderLines, _>(&capture, bind)?;
    suite.run_with::<RunCommand, _>(&capture, bind)?;
    suite.run_with::<ValidateCommand, _>(&capture, bind)?;
    suite.finish()
}

fn main() -> IoResult<()> {
    if ryo_replay::selected_from_args(std::env::args_os().skip(1)) {
        replay().map_err(IoError::other)
    } else {
        divan::main();
        Ok(())
    }
}
