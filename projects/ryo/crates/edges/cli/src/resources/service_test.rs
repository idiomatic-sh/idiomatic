//! Console and in-memory answers share one runner and connect providers only after parsing.

use super::{CliRunnerServicePort, CommandLine};
use instrumentation::Off;
use ryo_language::{ProjectInputsServicePort as _, RootPath};
use ryo_query::WorkerCount;
use std::process::ExitCode;

/// Exercise both destinations and ensure that a second capture starts empty.
fn check(service: &impl CliRunnerServicePort) {
    let version = CommandLine(vec!["ryo".into(), "--version".into()]);
    assert_eq!(service.run(version), ExitCode::SUCCESS);
    let query = include_str!("../../tests/fixtures/commands/files.ryoql");
    let validation = |format| {
        CommandLine(
            ["ryo", "query", "validate", format, "--text", query]
                .into_iter()
                .map(Into::into)
                .collect(),
        )
    };
    let answer = b"{\"relations\":[\"filesystem.file\"],\"operators\":[\"select\"]}\n".to_vec();
    assert_eq!(
        service.run_captured(validation("--json")),
        (ExitCode::SUCCESS, answer)
    );
    assert_eq!(
        service.run_captured(validation("--quiet")),
        (ExitCode::SUCCESS, Vec::new())
    );
}

#[test]
fn succeeds() {
    let connections = std::cell::Cell::new(0_u32);
    let registry = crate::languages::LanguageRegistry::new(
        Off,
        |kit| ryo_language::factory::new(kit).files(),
        |kit| ryo_language::factory::new(kit).context(),
    );
    let service = super::factory::new(
        Off,
        RootPath::from(".".to_owned()),
        WorkerCount::from(1_u32),
        || {
            connections.set(connections.get() + 1);
            registry.clone().connect()
        },
        crate::output::render::factory::render,
    );
    assert_eq!(connections.get(), 0);
    check(&service);
    assert_eq!(connections.get(), 2);
    let invalid = CommandLine(vec!["ryo".into(), "--unknown".into()]);
    assert_eq!(
        service.run_captured(invalid),
        (ExitCode::from(2), Vec::new())
    );
    assert_eq!(connections.get(), 2);
}
