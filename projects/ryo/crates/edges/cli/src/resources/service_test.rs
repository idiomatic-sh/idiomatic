//! Console and in-memory answers share one runner and connect providers only after parsing.
use super::{CliRunnerServicePort, CommandLine};
use crate::output::progress::{ProgressService, ProgressSettleGuard};
use instrumentation::Off;
use instrumentation::recording::Recorder;
use ryo_language::author::concepts::{files, project_context};
use ryo_language::author::errors::FixedNamesError;
use ryo_language::author::types::RootPath;
use ryo_query::inbound::use_cases::query::types::QueryWorkers;
use std::cell::Cell;
use std::panic::AssertUnwindSafe;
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
    let dispatch = crate::factory::query_dispatcher_with(Off, QueryWorkers::from(1_u32), || {
        connections.set(connections.get() + 1);
        crate::factory::connect_languages(Off, files::factory::new, project_context::factory::new)
    });
    let service = super::factory::new(Off, RootPath::from(".".to_owned()), dispatch);
    assert_eq!(connections.get(), 0);
    check(&service);
    assert_eq!(connections.get(), 2);
    let invalid = CommandLine(vec!["ryo".into(), "--unknown".into()]);
    assert_eq!(
        service.run_captured(invalid),
        (ExitCode::from(2), Vec::new())
    );
    assert_eq!(connections.get(), 2);

    // Help and version responses are captured in capture mode without touching process stdout.
    let (version_status, version_bytes) =
        service.run_captured(CommandLine(vec!["ryo".into(), "--version".into()]));
    assert_eq!(version_status, ExitCode::SUCCESS);
    assert_eq!(
        String::from_utf8_lossy(&version_bytes),
        format!("ryo {}\n", env!("CARGO_PKG_VERSION"))
    );
    let (help_status, help_bytes) =
        service.run_captured(CommandLine(vec!["ryo".into(), "--help".into()]));
    assert_eq!(help_status, ExitCode::SUCCESS);
    let help_text = String::from_utf8_lossy(&help_bytes);
    assert!(
        help_text.contains("Usage: ryo"),
        "captured help: {help_text}"
    );
    assert!(
        help_text.contains("Report a problem:"),
        "captured help includes support line: {help_text}"
    );
    assert_eq!(connections.get(), 2);
}

#[test]
fn progress_settle_guard_clears_spinner_on_panic_unwind() {
    let slot = ProgressService::default();
    slot.mark_active();
    let result = std::panic::catch_unwind(AssertUnwindSafe(|| {
        let _settle = ProgressSettleGuard::new(slot.clone());
        panic!("simulated unwind");
    }));
    let payload = result.expect_err("panic unwind should propagate through catch_unwind");
    assert_eq!(payload.downcast_ref::<&str>(), Some(&"simulated unwind"));
    slot.assert_no_bar();
}

#[test]
fn dispatch_closes_the_runner_span_after_a_panic_or_refusal_and_can_be_reused() {
    let kit = Recorder::default();
    let connect_kit = kit.clone();
    let attempts = Cell::new(0_u32);
    let dispatch =
        crate::factory::query_dispatcher_with(kit.clone(), QueryWorkers::from(1_u32), move || {
            let attempt = attempts.get();
            attempts.set(attempt + 1);
            assert!(attempt > 1, "simulated provider panic");
            if attempt == 2 {
                return Err(FixedNamesError::Empty {
                    place: 1_u32.into(),
                });
            }
            crate::factory::connect_languages(
                connect_kit.clone(),
                files::factory::new,
                project_context::factory::new,
            )
        });
    let service = super::factory::new(kit.clone(), RootPath::from(".".to_owned()), dispatch);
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
