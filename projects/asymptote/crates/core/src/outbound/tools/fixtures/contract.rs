//! What every `tools` adapter must pass: a run's exit code and output come back (in both working
//! and staged trees), a program that is not there is one that could not start, and a run past its
//! timeout ends as timed out.

use crate::cases::{Case, CaseName, Expect, Word, run};
use crate::outbound::tools::interface::ToolsPort;
use crate::outbound::tools::types::{
    Batch, Ending, ExecutionTree, ExitCode, Invocation, ScheduledInvocation,
};
use asymptote_values::domain::manifest::types::{
    Argument, Argv, Isolation, Jobs, ProductRoot, Seconds,
};

/// The execution tree, command line, and timeout.
type Input = (ExecutionTree, Vec<&'static str>, Seconds);
/// How it ended, and its stdout.
type Value = std::borrow::Cow<'static, str>;
/// None: a run always completes, its failures told in how it ended.
type Failure = ();

/// The contract's rows: every implementation runs them, given the commands `echo`, `false`, and
/// `sleep`, and no `missing`.
pub const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("a_run_that_exits_answers_its_code_and_output"),
        word: Word::Succeeds,
        input: || (ExecutionTree::Working, vec!["echo", "out"], Seconds(30)),
        expect: Expect::Value(std::borrow::Cow::Borrowed("0 out")),
    },
    Case {
        name: CaseName("a_staged_run_answers_its_code_and_output"),
        word: Word::Succeeds,
        input: || (ExecutionTree::Staged, vec!["echo", "out"], Seconds(30)),
        expect: Expect::Value(std::borrow::Cow::Borrowed("0 out")),
    },
    Case {
        name: CaseName("a_run_that_fails_answers_its_code"),
        word: Word::Succeeds,
        input: || (ExecutionTree::Working, vec!["false"], Seconds(30)),
        expect: Expect::Value(std::borrow::Cow::Borrowed("1 ")),
    },
    Case {
        name: CaseName("a_program_that_is_not_there_could_not_start"),
        word: Word::Succeeds,
        input: || {
            (
                ExecutionTree::Working,
                vec!["/nonexistent/missing-tool"],
                Seconds(30),
            )
        },
        expect: Expect::Value(std::borrow::Cow::Borrowed("unstartable")),
    },
    Case {
        name: CaseName("a_run_past_its_timeout_times_out"),
        word: Word::Succeeds,
        input: || (ExecutionTree::Working, vec!["sleep", "30"], Seconds(0)),
        expect: Expect::Value(std::borrow::Cow::Borrowed("timed-out")),
    },
];

/// Runs the contract's rows against one implementation, in `directory`.
///
/// # Panics
///
/// When the implementation breaks the contract.
pub fn check(adapter: &impl ToolsPort, directory: &ProductRoot) {
    run(
        CASES,
        Word::Succeeds,
        |(tree, argv, timeout)| -> Result<Value, Failure> {
            let completion = adapter.run(&Invocation {
                tree,
                argv: Argv(
                    argv.into_iter()
                        .map(|argument| Argument(argument.into()))
                        .collect(),
                ),
                directory: directory.clone(),
                timeout,
            });
            Ok(std::borrow::Cow::Owned(match completion.ending {
                Ending::Exited(ExitCode(code)) => format!("{code} {}", completion.stdout.0.trim()),
                Ending::Unstartable(_) => "unstartable".to_owned(),
                Ending::TimedOut => "timed-out".to_owned(),
                Ending::Signalled => "signalled".to_owned(),
            }))
        },
    );
    let batch = Batch {
        invocations: vec![
            ScheduledInvocation {
                tool: asymptote_values::domain::violations::types::ToolId("echo".into()),
                invocation: Invocation {
                    tree: ExecutionTree::Working,
                    argv: Argv(vec![Argument("echo".into()), Argument("out".into())]),
                    directory: directory.clone(),
                    timeout: Seconds(30),
                },
                isolation: Isolation::Shared,
            },
            ScheduledInvocation {
                tool: asymptote_values::domain::violations::types::ToolId("false".into()),
                invocation: Invocation {
                    tree: ExecutionTree::Working,
                    argv: Argv(vec![Argument("false".into())]),
                    directory: directory.clone(),
                    timeout: Seconds(30),
                },
                isolation: Isolation::Shared,
            },
        ],
        jobs: Jobs(2),
    };
    let completions = adapter.run_batch(&batch);
    assert_eq!(
        completions.0.len(),
        2,
        "run_batch returns one completion per invocation"
    );
    assert_eq!(
        completions.0.first().map(|item| &item.ending),
        Some(&Ending::Exited(ExitCode(0))),
        "first batched invocation succeeds in manifest order"
    );
    assert_eq!(
        completions.0.get(1).map(|item| &item.ending),
        Some(&Ending::Exited(ExitCode(1))),
        "second batched invocation reports its exit code in manifest order"
    );
}
