//! Console and in-memory answers share one runner and connect providers only after parsing.
use super::{CliRunnerServicePort, CommandLine};
use crate::languages::LanguageRegistry;
use instrumentation::Off;
use instrumentation::recording::Recorder;
use ryo_language::{FixedNamesError, ProjectInputsServicePort as _, RootPath};
use ryo_query::WorkerCount;
use std::cell::Cell;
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
    let connections = Cell::new(0_u32);
    let registry = LanguageRegistry::new(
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
        crate::factory::dispatch_query,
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

#[test]
fn dispatch_closes_the_runner_span_after_a_panic_or_refusal_and_can_be_reused() {
    let kit = Recorder::default();
    let registry = LanguageRegistry::new(
        kit.clone(),
        |kit| ryo_language::factory::new(kit).files(),
        |kit| ryo_language::factory::new(kit).context(),
    );
    let attempts = Cell::new(0_u32);
    let service = super::factory::new(
        kit.clone(),
        RootPath::from(".".to_owned()),
        WorkerCount::from(1_u32),
        || {
            let attempt = attempts.get();
            attempts.set(attempt + 1);
            assert!(attempt > 1, "simulated provider panic");
            if attempt == 2 {
                return Err(FixedNamesError::Empty {
                    place: 1_u32.into(),
                });
            }
            registry.clone().connect()
        },
        crate::output::render::factory::render,
        crate::factory::dispatch_query,
    );
    let query = include_str!("../../tests/fixtures/commands/files.ryoql");
    let validation = |flag| {
        CommandLine(
            ["ryo", "query", "validate", flag, "--text", query]
                .into_iter()
                .map(Into::into)
                .collect(),
        )
    };
    let completed = || {
        kit.snapshot()
            .expect("all runner spans closed")
            .threads
            .get(&std::thread::current().id())
            .and_then(|thread| thread.points.get("cli.runner"))
            .expect("the runner recorded the attempt")
            .calls
    };
    assert_eq!(
        service.run_captured(validation("--json")),
        (ExitCode::from(2), Vec::new())
    );
    assert_eq!(completed(), 1);
    assert_eq!(service.run(validation("--quiet")), ExitCode::from(2));
    assert_eq!(completed(), 2);
    assert_eq!(service.run(validation("--quiet")), ExitCode::from(2));
    assert_eq!(completed(), 3);
    assert_eq!(
        service.run_captured(validation("--json")),
        (
            ExitCode::SUCCESS,
            b"{\"relations\":[\"filesystem.file\"],\"operators\":[\"select\"]}\n".to_vec()
        )
    );
    assert_eq!(completed(), 4);
    assert_eq!(service.run(validation("--quiet")), ExitCode::SUCCESS);
    assert_eq!(completed(), 5);
}
