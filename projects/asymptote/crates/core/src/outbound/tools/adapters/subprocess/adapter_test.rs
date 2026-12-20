//! The subprocess adapter of the tools port: the contract, the environment a tool sees, a tool killed at its timeout,
//! and an empty command.

use super::adapter::{ToolsSubprocessAdapter, drain_capped, execute_batch};
use super::connection::ToolsConnection;
use crate::cases::{Case, CaseName, Expect, Word, run};
use crate::outbound::tools::fixtures::contract::check;
use crate::outbound::tools::interface::ToolsPort as _;
use crate::outbound::tools::types::{
    Batch, Captured, Completion, Ending, ExecutionTree, ExitCode, Invocation, ScheduledInvocation,
};
use asymptote_values::domain::manifest::types::{
    Argument, Argv, Isolation, Jobs, LockName, ProductRoot, Seconds,
};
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
    /// Two unlocked tools overlap concurrently when `jobs >= 2`.
    BatchOverlap,
    /// Tools sharing a `lock` never overlap while unlocked tools still run concurrently.
    BatchSharedLock,
    /// An `exclusive = true` tool never overlaps with any other tool.
    BatchExclusive,
    /// Out-of-order completion returns completions in exact manifest order.
    BatchDeterministicOrder,
    /// `jobs = 1` stays strictly serial in exact manifest order.
    BatchSerial,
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
    Case {
        name: CaseName("batch_runs_unlocked_tools_concurrently_when_jobs_at_least_two"),
        word: Word::Succeeds,
        input: || Question::BatchOverlap,
        expect: Expect::Value(true),
    },
    Case {
        name: CaseName("batch_serializes_tools_sharing_a_lock_while_allowing_unlocked_overlap"),
        word: Word::Succeeds,
        input: || Question::BatchSharedLock,
        expect: Expect::Value(true),
    },
    Case {
        name: CaseName("batch_isolates_exclusive_tools_from_all_other_tools"),
        word: Word::Succeeds,
        input: || Question::BatchExclusive,
        expect: Expect::Value(true),
    },
    Case {
        name: CaseName(
            "batch_returns_completions_in_manifest_order_even_when_finishing_out_of_order",
        ),
        word: Word::Succeeds,
        input: || Question::BatchDeterministicOrder,
        expect: Expect::Value(true),
    },
    Case {
        name: CaseName("batch_with_jobs_one_runs_strictly_serially"),
        word: Word::Succeeds,
        input: || Question::BatchSerial,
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
        tree: ExecutionTree::Working,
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
                    tree: ExecutionTree::Working,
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
        Question::BatchOverlap => {
            let (out, tr) = run_probe(
                2,
                &[
                    ("a", Isolation::Shared, (2, &[], 0)),
                    ("b", Isolation::Shared, (2, &[], 0)),
                ],
            );
            tr.peak == 2 && tr.overlapped("a", "b") && out == ["a", "b"]
        }
        Question::BatchSharedLock => batch_shared_lock(),
        Question::BatchExclusive => batch_exclusive(),
        Question::BatchDeterministicOrder => {
            let items = [
                ("slow", Isolation::Shared, (0, &["fast", "mid"][..], 0)),
                ("fast", Isolation::Shared, (0, &[], 0)),
                ("mid", Isolation::Shared, (0, &[], 0)),
            ];
            let (out, tr) = run_probe(3, &items);
            tr.finished.last().map(String::as_str) == Some("slow") && out == ["slow", "fast", "mid"]
        }
        Question::BatchSerial => {
            let items = [
                ("a", Isolation::Shared, (0, &[][..], 10)),
                ("b", Isolation::Shared, (0, &[], 10)),
                ("c", Isolation::Shared, (0, &[], 10)),
            ];
            let (out, tr) = run_probe(1, &items);
            tr.peak == 1 && tr.started == ["a", "b", "c"] && out == ["a", "b", "c"]
        }
    }
}

/// `(wait_peak, wait_done, hold_ms)` probe specification.
type ProbeSpec = (usize, &'static [&'static str], u64);

/// Recorded overlap and ordering trace from [`run_probe`].
#[derive(Default)]
struct Trace {
    /// Currently active tool names.
    active: std::collections::BTreeSet<String>,
    /// Maximum simultaneous active tools observed.
    peak: usize,
    /// Distinct pairs observed executing simultaneously.
    overlaps: std::collections::BTreeSet<(String, String)>,
    /// Invocation start order.
    started: Vec<String>,
    /// Invocation completion order.
    finished: Vec<String>,
}

impl Trace {
    /// Canonical unordered pair key for two tool names.
    fn pair(left: &str, right: &str) -> (String, String) {
        if left <= right {
            (left.to_owned(), right.to_owned())
        } else {
            (right.to_owned(), left.to_owned())
        }
    }

    /// Whether `left` and `right` overlapped during execution.
    fn overlapped(&self, left: &str, right: &str) -> bool {
        self.overlaps.contains(&Self::pair(left, right))
    }
}

/// Runs `execute_batch` over synthetic items with controlled overlap and completion ordering.
fn run_probe(jobs: u32, items: &[(&'static str, Isolation, ProbeSpec)]) -> (Vec<String>, Trace) {
    let rules: std::collections::BTreeMap<&str, ProbeSpec> =
        items.iter().map(|&(name, _, spec)| (name, spec)).collect();
    let invocations = items
        .iter()
        .map(|(name, isolation, _)| ScheduledInvocation {
            tool: asymptote_values::domain::violations::types::ToolId((*name).into()),
            invocation: Invocation {
                tree: ExecutionTree::Working,
                argv: Argv(vec![Argument((*name).into())]),
                directory: here(),
                timeout: Seconds(30),
            },
            isolation: isolation.clone(),
        })
        .collect();
    let trace = std::sync::Mutex::new(Trace::default());
    let signal = std::sync::Condvar::new();
    let completions = execute_batch(
        &Batch {
            invocations,
            jobs: Jobs(jobs),
        },
        |invocation| {
            let name = invocation.argv.0[0].0.to_string();
            let (wait_peak, wait_done, hold_ms) = rules[name.as_str()];
            let deadline = std::time::Instant::now() + std::time::Duration::from_secs(2);
            {
                let mut guard = trace.lock().unwrap();
                let active_now: Vec<String> = guard.active.iter().cloned().collect();
                for other in active_now {
                    let _: bool = guard.overlaps.insert(Trace::pair(&name, &other));
                }
                let _: bool = guard.active.insert(name.clone());
                guard.peak = guard.peak.max(guard.active.len());
                guard.started.push(name.clone());
                signal.notify_all();
                while (wait_peak > 0 && guard.peak < wait_peak)
                    || !wait_done
                        .iter()
                        .all(|need| guard.finished.iter().any(|done| done == need))
                {
                    let Some(left) = deadline.checked_duration_since(std::time::Instant::now())
                    else {
                        break;
                    };
                    let (next, timed) = signal.wait_timeout(guard, left).unwrap();
                    guard = next;
                    if timed.timed_out() {
                        break;
                    }
                }
            }
            if hold_ms > 0 {
                std::thread::sleep(std::time::Duration::from_millis(hold_ms));
            }
            let mut guard = trace.lock().unwrap();
            let _: bool = guard.active.remove(&name);
            guard.finished.push(name.clone());
            signal.notify_all();
            Completion {
                ending: Ending::Exited(ExitCode(0)),
                stdout: Captured(name.into()),
                stderr: Captured::default(),
            }
        },
    );
    (
        completions
            .0
            .into_iter()
            .map(|res| res.stdout.0.to_string())
            .collect(),
        trace.into_inner().unwrap(),
    )
}

fn batch_shared_lock() -> bool {
    let cargo = Isolation::Locked(LockName("cargo".into()));
    let items = [
        ("c1", cargo.clone(), (2, &[][..], 30)),
        ("c2", cargo, (0, &[], 30)),
        ("lint", Isolation::Shared, (2, &[], 10)),
    ];
    let (out, tr) = run_probe(4, &items);
    tr.peak == 2
        && !tr.overlapped("c1", "c2")
        && (tr.overlapped("c1", "lint") || tr.overlapped("c2", "lint"))
        && out == ["c1", "c2", "lint"]
}

fn batch_exclusive() -> bool {
    let items = [
        ("s1", Isolation::Shared, (2, &[][..], 15)),
        ("ex", Isolation::Exclusive, (0, &[], 30)),
        ("s2", Isolation::Shared, (2, &[], 15)),
    ];
    let (out, tr) = run_probe(4, &items);
    tr.peak == 2
        && tr.overlapped("s1", "s2")
        && !tr.overlapped("ex", "s1")
        && !tr.overlapped("ex", "s2")
        && out == ["s1", "ex", "s2"]
}

#[test]
fn succeeds() {
    run(CASES, Word::Succeeds, |input| Ok(subject(input)));
}
