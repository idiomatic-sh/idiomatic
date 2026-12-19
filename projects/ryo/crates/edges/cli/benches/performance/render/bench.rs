//! Compare all answer formats for the same command and query.
use super::{CommandLine, FUNCTION_QUERY, Off, OsString, QueryWorkers, RootPath};
use divan::{self, Bencher};
use ryo_cli::resources::CliRunnerServicePort as _;

/// Parse, validate and render one answer, capturing each format in memory.
#[divan::bench(args = ["json", "markdown", "terminal", "quiet"])]
fn validation_answer(bencher: Bencher<'_, '_>, format: &str) {
    let mut args: Vec<_> = ["ryo", "query", "validate", "--text", FUNCTION_QUERY]
        .into_iter()
        .map(OsString::from)
        .collect();
    if format == "quiet" {
        args.push("--quiet".into());
    } else {
        args.extend(["--format".into(), format.into()]);
    }
    let runner = ryo_cli::factory::new(
        RootPath::from(".".to_owned()),
        QueryWorkers::from(1_u32),
        Off,
    );
    let (status, _) = runner.run_captured(CommandLine(args.clone()));
    assert_eq!(
        status,
        std::process::ExitCode::SUCCESS,
        "validation for {format}"
    );
    bencher.bench_local(|| divan::black_box(runner.run_captured(CommandLine(args.clone()))));
}
