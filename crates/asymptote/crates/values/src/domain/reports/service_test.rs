// ignore: idiomatic.arch/file-length - the concept spec places one service_test.rs per concept: its case table proves every rule of the reports service (moves, reuse, retention, the stamp of a range, which files a record vouches for), each row over the same few fixtures.
//! Whether a kept report and its runs still hold, and what a judgement rests on.

use std::collections::{BTreeMap, BTreeSet};

use super::service::{
    failures, moved, observed, range_ends, retained, reusable, unlisted,
};
use super::types::{
    Digest, FileDigest, FileRecord, Keeping, Listed, Recorded, Report, Scanned, Stamped,
};
use crate::cases::{Case, CaseName, Expect, Word, run};
use crate::domain::judgement::types::{Failure as Ended, Inventory, Problem, Run, Status};
use crate::domain::manifest::types::{Argument, Argv, Fix, Group, Output, Pathspec, Seconds, Tool};
use crate::domain::operations::types::{Count, Day, Provenance, Reason, Record, Revision};
use crate::domain::renames::types::Head;
use crate::domain::violations::types::{
    Fingerprint, Fingerprinted, Id, Key, Level, MessageText, Place, RepoPath, RuleId, Standing,
    Suppression, ToolId, Violation,
};

/// Which question is asked.
#[derive(Clone, Copy, Debug)]
enum Question {
    /// A file whose digest changed has moved.
    Moved,
    /// A completed run under the same stamp is reused.
    Reused,
    /// A run under another stamp is not.
    OtherStamp,
    /// A failed run is a failure, and is never reused.
    Failed,
    /// The files a judgement rests on beyond the listed inputs.
    Unlisted,
    /// A tool of the groups not selected keeps its completed run.
    Retains,
    /// A tool selected, failed, or no longer configured keeps nothing.
    Drops,
    /// A retained run is neither observed, a failure, nor measured.
    Hidden,
    fn ranges() -> String {
    let ends = |words: &[&str]| {
        let found: Vec<String> = range_ends(&running(words, Output::ExitStatus))
            .iter()
            .map(|end| end.0.to_string())
            .collect();
        if found.is_empty() {
            "-".to_owned()
        } else {
            found.join(" ")
        }
    };
    [
        ends(&[
            "bash",
            "-c",
            "[ -z \"$(git rev-list origin/main..HEAD)\" ] || cz check --rev-range origin/main..HEAD",
        ]),
        ends(&["git", "log", "main...v1"]),
        ends(&["cargo", "dylint", "--path", "../../tools/lints"]),
        ends(&["t", "../x", "a/../b", "--flag=.."]),
        ends(&["t", "src/..", "..", "..."]),
        ends(&["t", "--rev-range=origin/main..HEAD", "main.."]),
    ]
    .join("|")
}

fn told(question: Input) -> String {
    let tool = ToolId("t".into());
    let again = |report: &Report, stamp: &str| {
        if reusable(report, &tool, &Digest(stamp.into())).is_some() {
            "reused"
        } else {
            "run"
        }
        .to_owned()
    };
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
        Question::Unlisted => {
            let listed = Listed {
                files: BTreeMap::new(),
                stamps: [(RepoPath("a.rs".into()), Digest("1".into()))].into(),
            };
            unlisted(
                &listed,
                &[violation("a.rs"), violation("b.rs")],
                &[record("c.rs"), record("b.rs")],
            )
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
        Question::Ranges => ranges(),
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
        Question::Reused => again(&report(Status::Completed), "s"),
        Question::OtherStamp => again(&report(Status::Completed), "other"),
        Question::Failed => {
            let failed = report(Status::Failed(Ended::Unstartable(Problem("x".into()))));
            let runs = observed(&failed).runs;
            format!(
                "{} failed, {}",
                failures(&failed).len().min(runs.len()),
                again(&failed, "s")
            )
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
