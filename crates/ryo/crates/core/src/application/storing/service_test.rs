//! The `storing` service's cases: the repository listed in the order of its paths beside what the last run kept, each port's
//! failure answered as its own, and what a store kept used again only under the plan it was written with.
use super::errors::StoringError;
use super::service::Storing;
use crate::cases::{Case, CaseName, Expect, Matched, Word, run, selects};
use crate::domain::render::types::Answering;
use crate::domain::storing::service::records_from;
use crate::domain::storing::types::{Decision, ReadAlone};
use crate::outbound::corpus::fixtures::fake::CorpusFake;
use crate::outbound::lint_store::fixtures::fake::LintStoreFake;
use crate::outbound::memory::fixtures::fake::MemoryFake;
use crate::outbound::scheduler::fixtures::fake::SchedulerFake;
use crate::outbound::scheduler::types::WorkerCount;
use ryo_execution::outbound::query_language::fixtures::fake::QueryLanguageFake;
use ryo_execution_runtime::outbound::digest::fixtures::fake::DigestFake;
use ryo_language::domain::files::types::FilePath;
use ryo_values::domain::files::service::input_path;
use ryo_values::domain::files::types::{CorpusFile, ExecutablePermission, FileBytes};
use ryo_values::domain::plan_parts::types::QueryText;
use ryo_values::domain::plans::types::Plan;
use ryo_values::domain::records::types::Freshness;
use ryo_values::domain::rule_requests::types::{RuleParameters, RuleSpec};
use ryo_values::domain::runs::types::RuleId;
use ryo_values::domain::stored_facts::types::Digest;
use ryo_values::domain::stores::types::{Crossing, Reuse, Stored, StoredFile, StoredRule};
use std::sync::Arc;

/// Which port of the listing a row makes fail.
#[derive(Clone, Copy, Debug)]
enum Failing {
    /// None: the listing answers.
    Nothing,
    /// The corpus refuses to list.
    Corpus,
    /// The store cannot be read.
    Store,
    /// The memory budget cannot be read.
    Memory,
    /// The machine has one byte to spare.
    Budget,
    /// The scheduler refuses to start.
    Scheduler,
}

/// The order the listing answers its files in.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Order {
    /// Each path after the one before it.
    ByPath,
    /// Some other order.
    Other,
}

/// The plan a warm run compiles the same rule text to, beside the plan the store was written under.
#[derive(Clone, Copy, Debug)]
enum PlanAtRead {
    /// The plan is the one the store was written under.
    Same,
    /// A rewrite toggled: the same text lowers to a plan with one more step, so the frontier slots hold other steps.
    Rewritten,
}

/// Which changed inputs produced a reusable record during the preliminary visit.
#[derive(Clone, Copy, Debug)]
enum Recorded {
    /// Both files had the same bytes despite a change to their stamps.
    Both,
    /// The second file produced no record.
    First,
    /// Neither file produced a record.
    Neither,
    /// A duplicate record cannot account for the other changed file.
    Duplicate,
}

/// What a row of the cases does.
#[derive(Clone, Copy, Debug)]
enum Scenario {
    /// Lists the repository, with the port named failing.
    Listing(Failing),
    /// Writes the store under one plan, then decides a warm run over the same rule id and text under the plan named.
    Rerun(PlanAtRead),
    /// Compare the preliminary records with the files selected for a cross-file check.
    Changed(Recorded),
}

/// What a warm run does with what the store kept.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kept {
    /// What the store kept is used again.
    Reused,
    /// Every file is read again and every rule run again.
    Rebuilt,
}

/// What a row answers.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Answer {
    /// How many files were listed, and in which order.
    Listed(usize, Order),
    /// What the warm run did with the store.
    Rerun(Kept),
}

type Input = Scenario;
type Value = Answer;
type Failure = StoringError;

/// A file of the fake corpus at `path`.
fn file(path: &str) -> CorpusFile {
    CorpusFile {
        executable: ExecutablePermission::Unknown,
        path: FilePath(path.into()),
        bytes: FileBytes(b"text".to_vec()),
    }
}

/// A rule over the same text under every plan.
fn rule() -> RuleSpec {
    RuleSpec {
        id: RuleId("same-rule".into()),
        query: ryo_values::domain::query_tokens::types::QueryBundle::from(QueryText(
            "the same text".into(),
        )),
        applicability: ryo_values::domain::runs::types::RuleApplicability::Always,
        given: Vec::new(),
        observations: Vec::new(),
        spelled: RuleParameters("".into()),
        include: Vec::new(),
        exclude: Vec::new(),
    }
}

/// The plan the store is written under, and the plan a warm run compiles the same text to.
fn plan(at: PlanAtRead) -> Plan {
    match at {
        PlanAtRead::Same => QueryLanguageFake::selecting().plan,
        PlanAtRead::Rewritten => QueryLanguageFake::selecting_twice().plan,
    }
}

/// The storing service over fakes, with the port named failing.
fn storing(failing: Failing) -> Storing {
    Storing::new(
        Arc::new(CorpusFake {
            files: vec![file("b.txt"), file("a.txt")],
            fails: matches!(failing, Failing::Corpus),
            ..CorpusFake::default()
        }),
        Arc::new(DigestFake),
        Arc::new(LintStoreFake {
            unreadable: matches!(failing, Failing::Store),
            ..LintStoreFake::default()
        }),
        Arc::new(MemoryFake {
            fails: matches!(failing, Failing::Memory),
            available: if matches!(failing, Failing::Budget) {
                1
            } else {
                1 << 30
            },
            ..MemoryFake::default()
        }),
        Arc::new(SchedulerFake {
            fails: matches!(failing, Failing::Scheduler),
        }),
        WorkerCount(1),
    )
}

/// Writes the store's rules under the first plan, then decides a warm run under the plan `at`.
fn rerun(at: PlanAtRead) -> Result<Value, Failure> {
    let storing = storing(Failing::Nothing);
    let rules = [rule()];
    let identify = |plan: Plan| storing.stored_rules(&rules, &[&plan], &[], Digest([0; 16]), None);
    let mut listing = storing.listing(&Answering::Findings)?;
    listing.stored = Stored {
        rules: identify(plan(PlanAtRead::Same)),
        ..Stored::default()
    };
    let decided = Storing::decision(&Answering::Findings, &listing, &identify(plan(at)));
    Ok(Answer::Rerun(match decided.decision {
        Decision::Whole => Kept::Rebuilt,
        Decision::Again | Decision::Check(_) | Decision::Cross => Kept::Reused,
    }))
}

/// A cross-file rule over two edited files. Only complete observations can establish reuse.
fn changed(recorded: Recorded) -> Result<Value, Failure> {
    use ryo_values::domain::files::types::{FileSize, Nanoseconds};
    let mut listing = storing(Failing::Nothing).listing(&Answering::Findings)?;
    let ids = [RuleId("cross".into())];
    listing.stored = Stored {
        rules: vec![StoredRule {
            rule: RuleId("cross".into()),
            digest: Digest([1; 16]),
            crossing: Crossing::Across,
        }],
        files: listing
            .files
            .iter()
            .map(|input| StoredFile {
                executable: ExecutablePermission::Unknown,
                path: input_path(input).clone(),
                size: FileSize(4),
                modified: Nanoseconds(0),
                digest: Digest([2; 16]),
                interface: Digest([3; 16]),
                noted: Digest([4; 16]),
            })
            .collect(),
        ..Stored::default()
    };
    let decided = Storing::decision(&Answering::Findings, &listing, &listing.stored.rules);
    assert_eq!(decided.changed.len(), 2);
    let mut records = records_from(&listing.stored, &ids).unwrap_or_default();
    assert_eq!(records.len(), 2);
    match recorded {
        Recorded::Both => {}
        Recorded::First => records.truncate(1),
        Recorded::Neither => records.clear(),
        Recorded::Duplicate => {
            records.truncate(1);
            records.extend_from_within(..);
        }
    }
    let reuse = Storing::reused(
        decided,
        Freshness::AsItWas,
        ReadAlone {
            records,
            ..ReadAlone::default()
        },
        &listing,
        &[],
        &[],
        &ids,
    );
    assert_eq!(
        reuse.read_again,
        [FilePath("a.txt".into()), FilePath("b.txt".into())]
    );
    Ok(Answer::Rerun(match reuse.again {
        Reuse::Whole => {
            assert_eq!(reuse.records.len(), 0);
            Kept::Rebuilt
        }
        Reuse::Again => Kept::Reused,
        Reuse::Cross(_) => panic!("identical digests need no cross-file recomputation"),
    }))
}

fn subject(scenario: Input) -> Result<Value, Failure> {
    let failing = match scenario {
        Scenario::Listing(failing) => failing,
        Scenario::Rerun(at) => return rerun(at),
        Scenario::Changed(recorded) => return changed(recorded),
    };
    let listing = storing(failing).listing(&Answering::Findings)?;
    let paths: Vec<&FilePath> = listing.files.iter().map(input_path).collect();
    let order = if paths.is_sorted_by(|left, right| left < right) {
        Order::ByPath
    } else {
        Order::Other
    };
    Ok(Answer::Listed(paths.len(), order))
}

const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("the_files_are_listed_in_the_order_of_their_paths"),
        word: Word::Succeeds,
        input: || Scenario::Listing(Failing::Nothing),
        expect: Expect::Value(Answer::Listed(2, Order::ByPath)),
    },
    Case {
        name: CaseName("a_corpus_that_cannot_list_fails_the_listing"),
        word: Word::Fails,
        input: || Scenario::Listing(Failing::Corpus),
        expect: Expect::Refusal(|error| selects(Matched(matches!(error, StoringError::Corpus(_))))),
    },
    Case {
        name: CaseName("a_store_that_cannot_be_read_fails_the_listing"),
        word: Word::Fails,
        input: || Scenario::Listing(Failing::Store),
        expect: Expect::Refusal(|error| selects(Matched(matches!(error, StoringError::Store(_))))),
    },
    Case {
        name: CaseName("a_budget_that_cannot_be_read_fails_the_listing"),
        word: Word::Fails,
        input: || Scenario::Listing(Failing::Memory),
        expect: Expect::Refusal(|error| selects(Matched(matches!(error, StoringError::Memory(_))))),
    },
    Case {
        name: CaseName("a_repository_larger_than_the_budget_is_refused"),
        word: Word::Refuses,
        input: || Scenario::Listing(Failing::Budget),
        expect: Expect::Refusal(|error| selects(Matched(matches!(error, StoringError::Budget(_))))),
    },
    Case {
        name: CaseName("a_scheduler_that_cannot_start_fails_the_listing"),
        word: Word::Fails,
        input: || Scenario::Listing(Failing::Scheduler),
        expect: Expect::Refusal(|error| {
            selects(Matched(matches!(error, StoringError::Scheduler(_))))
        }),
    },
    Case {
        name: CaseName("a_store_written_under_another_plan_of_the_same_rule_text_is_rebuilt"),
        word: Word::Succeeds,
        input: || Scenario::Rerun(PlanAtRead::Rewritten),
        expect: Expect::Value(Answer::Rerun(Kept::Rebuilt)),
    },
    Case {
        name: CaseName("a_store_written_under_the_same_plan_is_used_again"),
        word: Word::Succeeds,
        input: || Scenario::Rerun(PlanAtRead::Same),
        expect: Expect::Value(Answer::Rerun(Kept::Reused)),
    },
    Case {
        name: CaseName("missing_changed_records_invalidate_cross_file_findings"),
        word: Word::Succeeds,
        input: || Scenario::Changed(Recorded::Neither),
        expect: Expect::Value(Answer::Rerun(Kept::Rebuilt)),
    },
    Case {
        name: CaseName("one_missing_record_invalidates_the_whole_comparison"),
        word: Word::Succeeds,
        input: || Scenario::Changed(Recorded::First),
        expect: Expect::Value(Answer::Rerun(Kept::Rebuilt)),
    },
    Case {
        name: CaseName("equal_record_counts_do_not_prove_path_coverage"),
        word: Word::Succeeds,
        input: || Scenario::Changed(Recorded::Duplicate),
        expect: Expect::Value(Answer::Rerun(Kept::Rebuilt)),
    },
    Case {
        name: CaseName("complete_unchanged_digests_preserve_reuse"),
        word: Word::Succeeds,
        input: || Scenario::Changed(Recorded::Both),
        expect: Expect::Value(Answer::Rerun(Kept::Reused)),
    },
];

#[test]
fn succeeds() {
    run(CASES, Word::Succeeds, subject);
}
#[test]
fn refuses() {
    run(CASES, Word::Refuses, subject);
}
#[test]
fn fails() {
    run(CASES, Word::Fails, subject);
}
