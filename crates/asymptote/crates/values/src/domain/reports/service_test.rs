// ignore: idiomatic.arch/file-length - the concept spec places one service_test.rs per concept: its case table proves every rule of the reports service (moves, reuse, retention, the stamp of a range, which files a record vouches for), each row over the same few fixtures.
//! Whether a kept report and its runs still hold, and what a judgement rests on.

use std::collections::BTreeSet;

use super::service::{failures, moved, observed, retained};
use super::types::{Digest, FileDigest, FileRecord, Keeping, Recorded, Report, Scanned, Stamped};
use crate::cases::{Case, CaseName, Expect, Word, run};
use crate::domain::judgement::types::{Failure as Ended, Inventory, Problem, Run, Status};
use crate::domain::renames::types::Head;
use crate::domain::violations::types::{RepoPath, ToolId};

/// Which question is asked.
#[derive(Clone, Copy, Debug)]
enum Question {
    /// A file whose digest changed has moved.
    Moved,
    /// A failed run is a failure, and is never reused.
    Failed,
    /// A tool of the groups not selected keeps its completed run.
    Retains,
    /// A tool selected, failed, or no longer configured keeps nothing.
    Drops,
    /// A retained run is neither observed, a failure, nor measured.
    Hidden,
    /// Which files a record vouches for: one unchanged, one resized, one recorded racily, one new and one absent.
    Unread,
}

type Input = Question;
type Value = std::borrow::Cow<'static, str>;
type Failure = ();

const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("a_file_is_read_only_where_its_record_cannot_vouch_for_it"),
        word: Word::Succeeds,
        input: || Question::Unread,
        expect: Expect::Value(std::borrow::Cow::Borrowed(
            "read resized.rs racy.rs new.rs; kept.rs keeps k, gone.rs is absent",
        )),
    },
    Case {
        name: CaseName("a_file_whose_digest_changed_has_moved"),
        word: Word::Succeeds,
        input: || Question::Moved,
        expect: Expect::Value(std::borrow::Cow::Borrowed("a.rs")),
    },
    Case {
        name: CaseName("a_failed_run_is_a_failure_and_never_reused"),
        word: Word::Succeeds,
        input: || Question::Failed,
        expect: Expect::Value(std::borrow::Cow::Borrowed("1 failed")),
    },
    Case {
        name: CaseName("a_tool_of_the_groups_not_selected_keeps_its_completed_run_as_retained"),
        word: Word::Succeeds,
        input: || Question::Retains,
        expect: Expect::Value(std::borrow::Cow::Borrowed("t:Retained")),
    },
    Case {
        name: CaseName("a_tool_selected_failed_or_no_longer_configured_keeps_nothing"),
        word: Word::Succeeds,
        input: || Question::Drops,
        expect: Expect::Value(std::borrow::Cow::Borrowed("selected=0 failed=0 gone=0")),
    },
    Case {
        name: CaseName("a_retained_run_is_neither_observed_nor_a_failure"),
        word: Word::Succeeds,
        input: || Question::Hidden,
        expect: Expect::Value(std::borrow::Cow::Borrowed("0 runs, 0 failures")),
    },
];

/// A violation in `path`.
fn report(status: Status) -> Report {
    Report {
        head: Head::Detached,
        scanned: vec![Scanned {
            failure_output: crate::domain::reports::types::FailureOutput::Unavailable,
            run: Run {
                tool: ToolId("t".into()),
                status,
                inventory: Inventory::Undeclared,
                reported: BTreeSet::new(),
            },
            violations: Vec::new(),
            stamp: Stamped::Digested(Digest("s".into())),
            inputs: Vec::new(),
            measurements: Vec::new(),
            keeping: Keeping::Current,
        }],
    }
}

/// The record of `a.rs`, stamped `1`.
fn recorded() -> Recorded {
    Recorded {
        files: [(
            RepoPath("a.rs".into()),
            FileRecord {
                digest: Digest("1".into()),
                ..FileRecord::default()
            },
        )]
        .into(),
        ..Recorded::default()
    }
}

fn told(question: Input) -> String {
    let tool = ToolId("t".into());
    match question {
        Question::Moved => {
            let now = [FileDigest {
                path: RepoPath("a.rs".into()),
                digest: Digest("2".into()),
            }];
            moved(&recorded(), &now)
                .iter()
                .map(|path| path.0.to_string())
                .collect::<Vec<_>>()
                .join(" ")
        }
        Question::Retains => retained(
            &report(Status::Completed).scanned,
            std::slice::from_ref(&tool),
            &[],
        )
        .iter()
        .map(|kept| format!("{}:{:?}", kept.run.tool.0, kept.keeping))
        .collect::<Vec<_>>()
        .join(" "),
        Question::Drops => {
            let done = report(Status::Completed).scanned;
            let failed = report(Status::Failed(Ended::Unstartable(Problem("x".into())))).scanned;
            format!(
                "selected={} failed={} gone={}",
                retained(
                    &done,
                    std::slice::from_ref(&tool),
                    std::slice::from_ref(&tool)
                )
                .len(),
                retained(&failed, std::slice::from_ref(&tool), &[]).len(),
                retained(&done, &[], &[]).len()
            )
        }
        Question::Hidden => {
            let mut done = report(Status::Completed);
            done.scanned = retained(&done.scanned.clone(), std::slice::from_ref(&tool), &[]);
            let seen = observed(&done);
            format!(
                "{} runs, {} failures",
                seen.runs.len(),
                failures(&done).len()
            )
        }
        Question::Unread => unread_files(),
        Question::Failed => {
            let failed = report(Status::Failed(Ended::Unstartable(Problem("x".into()))));
            let runs = observed(&failed).runs;
            format!("{} failed", failures(&failed).len().min(runs.len()))
        }
    }
}

/// What the domain reads of five files a check stamped before, and what it records after.
fn unread_files() -> String {
    use super::{
        service::{recorded, unread},
        types::{FileStat, FileState, Moment, Size, Stats},
    };
    let record = |modified: u128, digest: &str| FileRecord {
        size: Size(1),
        modified: Moment(modified),
        digest: Digest(digest.into()),
    };
    let known = Recorded {
        files: [
            ("kept.rs", record(1, "k")),
            ("resized.rs", record(1, "r")),
            ("racy.rs", record(9_000_000_000, "y")),
        ]
        .into_iter()
        .map(|(path, kept)| (RepoPath(path.into()), kept))
        .collect(),
        taken: Moment(10_000_000_000),
    };
    let present = |size: u64, modified: u128| FileState::Present {
        size: Size(size),
        modified: Moment(modified),
    };
    let stats = Stats {
        files: [
            ("kept.rs", present(1, 1)),
            ("resized.rs", present(2, 1)),
            ("racy.rs", present(1, 9_000_000_000)),
            ("new.rs", present(1, 1)),
            ("gone.rs", FileState::Absent),
        ]
        .into_iter()
        .map(|(path, state)| FileStat {
            path: RepoPath(path.into()),
            state,
        })
        .collect(),
        taken: Moment(20_000_000_000),
    };
    let read: Vec<String> = unread(&known, &stats)
        .iter()
        .map(|path| path.0.to_string())
        .collect();
    let after = recorded(&known, &stats, &[]);
    let digest = |path: &str| {
        after
            .files
            .get(&RepoPath(path.into()))
            .map(|kept| kept.digest.0.to_string())
            .unwrap_or_default()
    };
    format!(
        "read {}; kept.rs keeps {}, gone.rs is {}",
        read.join(" "),
        digest("kept.rs"),
        digest("gone.rs")
    )
}

fn subject(input: Input) -> Value {
    std::borrow::Cow::Owned(told(input))
}

#[test]
fn succeeds() {
    run(CASES, Word::Succeeds, |input| Ok(subject(input)));
}
