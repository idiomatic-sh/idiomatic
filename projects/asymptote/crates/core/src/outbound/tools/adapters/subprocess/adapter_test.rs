//! The subprocess adapter of the tools port: the contract, the environment a tool sees, a tool killed at its timeout,
//! and an empty command.

use super::adapter::{ToolsSubprocessAdapter, drain_capped};
use super::connection::ToolsConnection;
use crate::cases::{Case, CaseName, Expect, Word, run};
use crate::outbound::tools::fixtures::contract::check;
use crate::outbound::tools::interface::ToolsPort as _;
use crate::outbound::tools::types::{Ending, Invocation};
use asymptote_values::domain::manifest::types::{Argument, Argv, ProductRoot, Seconds};
use asymptote_values::domain::reports::types::Size;
use std::io::Write as _;

/// Which question is asked.
#[derive(Clone, Copy, Debug)]
enum Question {
    /// The contract.
    Contract,
    /// What a tool sees of the environment.
    Environment,
    /// A tool that runs past its timeout.
    Timeout,
    /// An empty command.
    Empty,
    /// A tool whose group holds a second process, stopped through its connection while it runs.
    Stopped,
    /// A chatty pipe writer past the capture cap still drains to EOF without blocking or broken pipe.
    CappedDrain,
}

type Input = Question;
/// Whether the answer is the expected one.
type Value = bool;
type Failure = ();

const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("the_adapter_keeps_the_contract"),
        word: Word::Succeeds,
        input: || Question::Contract,
        expect: Expect::Value(true),
    },
    Case {
        name: CaseName("a_tool_runs_in_the_c_locale_without_the_callers_rustflags"),
        word: Word::Succeeds,
        input: || Question::Environment,
        expect: Expect::Value(true),
    },
    Case {
        name: CaseName("a_tool_past_its_timeout_is_killed"),
        word: Word::Succeeds,
        input: || Question::Timeout,
        expect: Expect::Value(true),
    },
    Case {
        name: CaseName("a_running_tool_is_stopped_with_its_group_through_its_connection"),
        word: Word::Succeeds,
        input: || Question::Stopped,
        expect: Expect::Value(true),
    },
    Case {
        name: CaseName("an_empty_command_could_not_start"),
        word: Word::Succeeds,
        input: || Question::Empty,
        expect: Expect::Value(true),
    },
    Case {
        name: CaseName("a_pipe_past_the_capture_cap_drains_cleanly_to_eof"),
        word: Word::Succeeds,
        input: || Question::CappedDrain,
        expect: Expect::Value(true),
    },
];

/// The adapter over a connection of its own.
fn adapter() -> ToolsSubprocessAdapter {
    ToolsSubprocessAdapter {
        connection: ToolsConnection::new(),
    }
}

/// Whether a tool whose group holds a second process ends, signalled, when its connection is stopped. The stop comes once the
/// tool has started that second process (it writes a marker after it), never before: a stop that landed while the tool was still
/// starting would prove nothing of its group.
fn stopped() -> bool {
    let markers = tempfile::tempdir().expect("a directory for the marker");
    let marker = markers.path().join("running");
    let script = format!("sleep 60 & : > '{}'; sleep 60; wait", marker.display());
    let connection = ToolsConnection::new();
    let running = ToolsSubprocessAdapter {
        connection: connection.clone(),
    };
    let started = std::time::Instant::now();
    let ran = std::thread::spawn(move || running.run(&shell(&script, 120)));
    while !marker.exists() && started.elapsed().as_secs() < 10 {
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    connection.stop();
    let ended = ran.join().expect("the run ends");
    // Windows has no signals: a job the run ended exits with a failing code.
    let killed = if cfg!(unix) {
        ended.ending == Ending::Signalled
    } else {
        matches!(ended.ending, Ending::Exited(code) if code.0 != 0_i32)
    };
    killed && started.elapsed().as_secs() < 30
}

fn here() -> ProductRoot {
    ProductRoot(env!("CARGO_MANIFEST_DIR").into())
}

fn shell(script: &str, timeout: u64) -> Invocation {
    Invocation {
        tree: crate::outbound::tools::types::ExecutionTree::Working,
        argv: Argv(
            ["sh", "-c", script]
                .into_iter()
                .map(|argument| Argument(argument.into()))
                .collect(),
        ),
        directory: here(),
        timeout: Seconds(timeout),
    }
}

fn subject(question: Input) -> Value {
    match question {
        Question::Contract => {
            check(&adapter(), &here());
            true
        }
        Question::Environment => {
            let said = adapter().run(&shell(
                "printf '%s %s' \"$LC_ALL\" \"${RUSTFLAGS-unset}\"",
                30,
            ));
            &*said.stdout.0 == "C unset"
        }
        Question::Timeout => adapter().run(&shell("sleep 30", 0)).ending == Ending::TimedOut,
        Question::Stopped => stopped(),
        Question::Empty => matches!(
            adapter()
                .run(&Invocation {
                    tree: crate::outbound::tools::types::ExecutionTree::Working,
                    argv: Argv(Vec::new()),
                    directory: here(),
                    timeout: Seconds(1),
                })
                .ending,
            Ending::Unstartable(_)
        ),
        Question::CappedDrain => {
            let (reader, mut writer) = std::io::pipe().expect("an OS pipe");
            // Write 256 KiB (well over a typical 64 KiB OS pipe buffer) while capping capture at 16 bytes.
            let payload = vec![b'x'; 256 * 1024];
            let producer = std::thread::spawn(move || writer.write_all(&payload));
            let captured = drain_capped(reader, Size(16));
            producer
                .join()
                .expect("producer thread")
                .expect("writer drains past cap without broken pipe");
            &*captured.0 == "xxxxxxxxxxxxxxxx"
        }
    }
}

#[test]
fn succeeds() {
    run(CASES, Word::Succeeds, |input| Ok(subject(input)));
}
