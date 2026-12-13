//! What the `judgement` service makes of a run: new by the surplus, resolved when the rule was evaluated or retired,
//! unjudged otherwise, and the verdict a failed tool outranks.

use std::collections::BTreeSet;

use super::constants::{TAIL_BYTES, TAIL_LINES, TEST_DETAIL_BYTES, TEST_DETAIL_LINES};
use super::service::{
    compare, exit_status_tail, lowered, tail, tail_or_stdout, test_detail, verdict,
};
use super::types::{Failure as Ended, Inventory, Problem, Run, Status, Tail};
use crate::cases::{Case, CaseName, Expect, Word, run};
use crate::domain::operations::types::{Count, Day, Provenance, Reason, Record};
use crate::domain::violations::types::{
    Fingerprint, Fingerprinted, Id, Key, Level, MessageText, Place, RepoPath, RuleId, Standing,
    Suppression, ToolId, Violation,
};

/// What the run saw, against one record of count 2 for rule `r`.
#[derive(Clone, Copy, Debug)]
enum Scene {
    /// Three of the record's key: one is new.
    Surplus,
    /// One of the key, the rule evaluated: one resolved, lowered to one.
    Partly,
    /// None, the tool declaring rules without `r`: retired.
    Retired,
    /// None, the tool completed declaring nothing and reporting nothing of `r`: resolved, it ran.
    Unlisted,
    /// None, the tool failed.
    Failed,
    /// A violation with no fingerprint: new.
    Unkeyed,
    /// Both of the record's violations, moved to another file.
    Moved,
    /// Non-empty stderr is kept even when stdout also has text.
    TailKeepsStderr,
    /// Empty stderr falls back to the last lines of stdout.
    TailEmptyStderrUsesStdout,
    /// Whitespace-only stderr falls back to stdout.
    TailWhitespaceStderrUsesStdout,
    /// Both stderr and stdout empty or whitespace-only produce an empty tail.
    TailBothEmpty,
    /// Both streams keep their last diagnostic within one UTF-8 byte limit.
    MixedStreams,
    /// Huge single-line output is bounded from the end on a UTF-8 boundary.
    TailBoundsHugeLine,
    /// Per-test failure body is trimmed and bounded to compact line and byte limits.
    TestDetailBounds,
}

/// `new/accepted/resolved/stale verdict`.
type Input = Scene;
type Value = String;
type Failure = ();

const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("a_key_seen_more_often_than_accepted_is_new_by_the_surplus"),
        word: Word::Succeeds,
        input: || Scene::Surplus,
        expect: Expect::Value(String::new()),
    },
    Case {
        name: CaseName("a_key_seen_less_often_is_resolved_and_lowered"),
        word: Word::Succeeds,
        input: || Scene::Partly,
        expect: Expect::Value(String::new()),
    },
    Case {
        name: CaseName("a_rule_the_tool_no_longer_declares_is_retired"),
        word: Word::Succeeds,
        input: || Scene::Retired,
        expect: Expect::Value(String::new()),
    },
    Case {
        name: CaseName("a_completed_tool_that_lists_no_rules_resolves_what_it_no_longer_reports"),
        word: Word::Succeeds,
        input: || Scene::Unlisted,
        expect: Expect::Value(String::new()),
    },
    Case {
        name: CaseName("a_failed_tool_leaves_its_records_unjudged_and_the_run_undetermined"),
        word: Word::Succeeds,
        input: || Scene::Failed,
        expect: Expect::Value(String::new()),
    },
    Case {
        name: CaseName("a_violation_with_no_fingerprint_is_new"),
        word: Word::Succeeds,
        input: || Scene::Unkeyed,
        expect: Expect::Value(String::new()),
    },
    Case {
        name: CaseName("a_violation_whose_code_moved_to_another_file_is_still_accepted"),
        word: Word::Succeeds,
        input: || Scene::Moved,
        expect: Expect::Value(String::new()),
    },
    Case {
        name: CaseName("tail_or_stdout_keeps_non_empty_stderr"),
        word: Word::Succeeds,
        input: || Scene::TailKeepsStderr,
        expect: Expect::Value(String::new()),
    },
    Case {
        name: CaseName("tail_or_stdout_falls_back_to_stdout_tail_when_stderr_is_empty"),
        word: Word::Succeeds,
        input: || Scene::TailEmptyStderrUsesStdout,
        expect: Expect::Value(String::new()),
    },
    Case {
        name: CaseName("tail_or_stdout_falls_back_to_stdout_when_stderr_is_whitespace_only"),
        word: Word::Succeeds,
        input: || Scene::TailWhitespaceStderrUsesStdout,
        expect: Expect::Value(String::new()),
    },
    Case {
        name: CaseName("tail_or_stdout_is_empty_when_both_streams_are_empty_or_whitespace"),
        word: Word::Succeeds,
        input: || Scene::TailBothEmpty,
        expect: Expect::Value(String::new()),
    },
    Case {
        name: CaseName("exit_status_shares_line_and_byte_limits_across_two_long_streams"),
        word: Word::Succeeds,
        input: || Scene::MixedStreams,
        expect: Expect::Value(String::new()),
    },
    Case {
        name: CaseName("tail_bounds_a_huge_single_line_from_its_end_on_a_utf8_boundary"),
        word: Word::Succeeds,
        input: || Scene::TailBoundsHugeLine,
        expect: Expect::Value(String::new()),
    },
    Case {
        name: CaseName("test_detail_trims_and_bounds_body_to_compact_tail"),
        word: Word::Succeeds,
        input: || Scene::TestDetailBounds,
        expect: Expect::Value(String::new()),
    },
];

fn key() -> Key {
    Key {
        tool: ToolId("t".into()),
        rule: RuleId("r".into()),
        path: RepoPath("a.rs".into()),
        level: Level::Warning,
        standing: Standing::Reported,
        fingerprint: Fingerprint(9),
    }
}

fn record() -> Record {
    Record {
        id: Id("id".into()),
        key: key(),
        count: Count(2),
        message: MessageText("m".into()),
        since_rev: Provenance::Unknown,
        since: Day("2026-10-19".into()),
        reasons: vec![Reason("why".into())],
    }
}

fn violation(fingerprint: Fingerprinted) -> Violation {
    Violation {
        path: RepoPath("a.rs".into()),
        place: Place::Line(crate::domain::violations::types::LineNumber(1)),
        tool: ToolId("t".into()),
        rule: RuleId("r".into()),
        level: Level::Warning,
        suppression: Suppression::Unsuppressed,
        message: MessageText("m".into()),
        fingerprint,
    }
}

fn tool(status: Status, inventory: Inventory, reported: &[&str]) -> Run {
    Run {
        tool: ToolId("t".into()),
        status,
        inventory,
        reported: reported.iter().map(|rule| RuleId((*rule).into())).collect(),
    }
}

fn mixed_streams() -> Value {
    let stderr = Tail(format!("{}ERR\n", "é".repeat(TAIL_BYTES)).into());
    let stdout = Tail(format!("{}OUT\n", "看".repeat(TAIL_BYTES)).into());
    let kept = exit_status_tail(&stderr, &stdout);
    if kept.0.len() > TAIL_BYTES
        || !kept.0.starts_with("[stderr]\né")
        || !kept.0.contains("ERR\n[stdout]\n看")
        || !kept.0.ends_with("OUT")
    {
        return format!("unexpected mixed byte tail ({} bytes)", kept.0.len());
    }
    if exit_status_tail(&stderr, &Tail(" \n".into())) != tail(&stderr) {
        return "blank stdout changed stderr".to_owned();
    }
    let lines = exit_status_tail(
        &Tail("error\n".repeat(TAIL_LINES).into()),
        &Tail("detail\n".repeat(TAIL_LINES).into()),
    );
    let expected = format!(
        "[stderr]\n{}[stdout]\n{}",
        "error\n".repeat(9_usize),
        "detail\n".repeat(9_usize)
    );
    if lines.0.as_ref() == expected.trim_end() {
        String::new()
    } else {
        format!("unexpected line split: {}", lines.0)
    }
}

fn tail_scene(scene: Scene) -> Option<Value> {
    match scene {
        Scene::TailKeepsStderr => {
            let kept = tail_or_stdout(
                &Tail("stderr detail\n".into()),
                &Tail("stdout detail\n".into()),
            );
            Some(if &*kept.0 == "stderr detail" {
                String::new()
            } else {
                kept.0.to_string()
            })
        }
        Scene::TailEmptyStderrUsesStdout => {
            let lines = (1_usize..=30_usize)
                .map(|index| format!("line {index}"))
                .collect::<Vec<_>>()
                .join("\n");
            let kept = tail_or_stdout(&Tail(Box::default()), &Tail(lines.into()));
            let count = kept.0.lines().count();
            let starts = kept.0.lines().next() == Some("line 11");
            let ends = kept.0.lines().last() == Some("line 30");
            Some(if count == TAIL_LINES && starts && ends {
                String::new()
            } else {
                kept.0.to_string()
            })
        }
        Scene::TailWhitespaceStderrUsesStdout => {
            let kept = tail_or_stdout(
                &Tail("  \n\t \r\n ".into()),
                &Tail("FAILED test_case - AssertionError\n".into()),
            );
            Some(if &*kept.0 == "FAILED test_case - AssertionError" {
                String::new()
            } else {
                kept.0.to_string()
            })
        }
        Scene::TailBothEmpty => {
            let kept = tail_or_stdout(&Tail(" \n\t ".into()), &Tail("   \r\n".into()));
            Some(kept.0.to_string())
        }
        Scene::MixedStreams => Some(mixed_streams()),
        Scene::TailBoundsHugeLine => {
            let mut huge = "x".repeat(20_000_usize);
            huge.push_str(&"é".repeat(5_000_usize));
            huge.push_str("END_MARKER!");
            let kept = tail(&Tail(huge.into()));
            Some(
                if kept.0.len() <= TAIL_BYTES
                    && kept.0.starts_with('é')
                    && kept.0.ends_with("END_MARKER!")
                {
                    String::new()
                } else {
                    format!(
                        "len={} starts={} ends={}",
                        kept.0.len(),
                        kept.0.starts_with('é'),
                        kept.0.ends_with("END_MARKER!")
                    )
                },
            )
        }
        Scene::TestDetailBounds => {
            let empty = test_detail(&Tail("  \n\t ".into()));
            let lines = (1_usize..=20_usize)
                .map(|index| format!("trace {index}"))
                .collect::<Vec<_>>()
                .join("\n");
            let kept = test_detail(&Tail(format!("\n{lines}\n  ").into()));
            let ok = empty.0.is_empty()
                && kept.0.lines().count() == TEST_DETAIL_LINES
                && kept.0.len() <= TEST_DETAIL_BYTES
                && kept.0.lines().last() == Some("trace 20");
            Some(if ok {
                String::new()
            } else {
                format!("empty={:?} kept={:?}", empty.0, kept.0)
            })
        }
        Scene::Surplus
        | Scene::Partly
        | Scene::Retired
        | Scene::Unlisted
        | Scene::Failed
        | Scene::Unkeyed
        | Scene::Moved => None,
    }
}

fn subject(scene: Input) -> Value {
    if let Some(checked) = tail_scene(scene) {
        return checked;
    }
    let known = Fingerprinted::Known(Fingerprint(9));
    let (seen, runs, expected) = match scene {
        Scene::Surplus => (
            3,
            tool(Status::Completed, Inventory::Undeclared, &["r"]),
            "1/2/0/0 Changed",
        ),
        Scene::Partly => (
            1,
            tool(Status::Completed, Inventory::Undeclared, &["r"]),
            "0/1/1/0 Changed",
        ),
        Scene::Retired => (
            0,
            tool(
                Status::Completed,
                Inventory::Declared(BTreeSet::from([RuleId("s".into())])),
                &[],
            ),
            "0/0/1/0 Changed",
        ),
        Scene::Unlisted => (
            0,
            tool(Status::Completed, Inventory::Undeclared, &[]),
            "0/0/1/0 Changed",
        ),
        Scene::Failed => (
            0,
            tool(
                Status::Failed(Ended::Unstartable(Problem("x".into()))),
                Inventory::Undeclared,
                &[],
            ),
            "0/0/0/1 Undetermined",
        ),
        Scene::Unkeyed => (
            2,
            tool(Status::Completed, Inventory::Undeclared, &["r"]),
            "1/2/0/0 Changed",
        ),
        Scene::Moved => (
            2,
            tool(Status::Completed, Inventory::Undeclared, &["r"]),
            "0/2/0/0 Pass",
        ),
        Scene::TailKeepsStderr
        | Scene::TailEmptyStderrUsesStdout
        | Scene::TailWhitespaceStderrUsesStdout
        | Scene::TailBothEmpty
        | Scene::MixedStreams
        | Scene::TailBoundsHugeLine
        | Scene::TestDetailBounds => return String::new(),
    };
    let mut violations = vec![violation(known); seen];
    if let Scene::Moved = scene {
        for moved in &mut violations {
            moved.path = RepoPath("b.rs".into());
        }
    }
    if let Scene::Unkeyed = scene {
        violations.push(violation(Fingerprinted::Unknown));
    }
    let runs = [runs];
    let outcome = compare(&violations, &[record()], &runs);
    let said = format!(
        "{}/{}/{}/{} {:?}",
        outcome.new.len(),
        outcome.accepted.len(),
        outcome.resolved.len(),
        outcome.stale.len(),
        verdict(&runs, &outcome)
    );
    let lowered_right = outcome.resolved.first().is_none_or(|resolved| {
        lowered(resolved).map(|record| record.count)
            == (resolved.remaining.0 > 0).then_some(resolved.remaining)
    });
    if said == expected && lowered_right {
        String::new()
    } else {
        said
    }
}

#[test]
fn succeeds() {
    run(CASES, Word::Succeeds, |input| Ok(subject(input)));
}
