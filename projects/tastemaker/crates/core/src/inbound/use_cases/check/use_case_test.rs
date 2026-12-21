// tastemaker-ignore[idiomatic.arch/file-length]: the check case matrix and its subject jointly specify complete reports, refusal context, and cache effects for one public workflow.
//! What the `check` use case promises, against the fakes of the ports it calls.

use crate::outbound::analysis::errors::AnalysisError;
use crate::outbound::analysis::interface::AnalysisPort;
use crate::outbound::analysis::types::{AnalysisReport, AnalysisRequest, QueryVerdict};
use crate::outbound::repository::interface::Repository as _;
use std::sync::Arc;
use tastemaker_values::domain::catalog::types::{
    CatalogEntries, CatalogName, Grammar, OperatorAnswer, RelationAnswer,
};
use tastemaker_values::domain::definitions::types::QueryText;

use super::errors::CheckError;
use super::fixtures::StoreFake;
use super::fixtures::{
    FOUND, TWO_VERSIONS_APART, TWO_VERSIONS_TOGETHER, analysis, repository, request, selection,
    two_versions_analysis, two_versions_package, two_versions_repository, two_versions_validation,
    use_case, use_case_of,
};
use super::interface::CheckUseCase as _;
use super::types::{CheckRequest, Fixing, RuleFilter};
use super::use_case::CheckUseCaseImpl;
use crate::cases::{Case, CaseName, Expect, Word, run};
use crate::outbound::analysis::fixtures::fake::AnalysisFake;
use crate::outbound::packages::fixtures::fake::PackagesFake;
use crate::outbound::repository::fixtures::fake::RepositoryFake;

mod governed_answers;
mod handed_rules;
mod lint_plan;
mod matched_rules;
mod named_by_selectors;
mod placed_files;
mod reached_files;

/// What a row changes about the fixture.
#[derive(Clone, Copy, Debug)]
enum Scenario {
    /// The fixture as it is, its lock rewritten.
    Placed,
    /// Checked again with nothing changed: the run answers what the one before kept, and keeps nothing new.
    Twice,
    /// Checked again after the lock's text changed: a file the answer rests on changed, so the check runs again.
    Relocked,
    /// Checked again with `--fix` after the lock became text that is not a lock: an error, never a lock rewritten as if
    /// it were missing.
    CorruptLock,
    /// No lock, and no `--fix`.
    Unlocked,
    /// The engine fails.
    EngineFails,
    /// No workspace at the start.
    Nowhere,
    /// The root `tastemaker.toml` declares a variable nothing refers to.
    UnusedVariable,
    /// The rule's entry excludes the directory its finding is in.
    EntryExcluded,
    /// The workspace's `rules-exclude` names the directory the finding is in, so ryo is not handed its files.
    RulesExcluded,
    /// Checked again after a part was added: the walk finds it, and the check runs again.
    Added,
    /// Checked again with no file moved, by an engine that would fail: the last report is the answer.
    Unmoved,
    /// Checked again after a file's text changed, by an engine that fails: the lint call is made again.
    Moved,
    /// Compare scoped cache hits with cold reports and invalidate them on an out-of-scope edit.
    Rescoped,
    /// The engine cannot run the rule, which governs files: the rule is refused with a `#query` error.
    Unrunnable,
    /// The engine cannot run the rule, which governs none of the files: it is left out, with no finding.
    Idle,
    /// A previously checked workspace loses its validation proofs.
    Stale,
    /// The root `tastemaker.toml` is text the manifest port cannot read.
    Broken,
    /// The nearest `tastemaker.toml` is a local one: it declares no `workspace`.
    Local,
    /// A member's local `tastemaker.toml` declares a `workspace`, which only the root file does.
    MemberWithWorkspace,
    /// Checked within a path that holds no file of the workspace.
    Nonexistent,
    /// Checked many times in a row, a file added before each.
    Many,
    /// Checked again with nothing changed: the kept answer, and no file read but the workspace's `tastemaker.toml`
    /// files and its lock.
    ReadsNothing,
    /// Checked again after one file's text changed: of the files the answer rests on, only that one's row moves.
    OneEdit,
    /// Checked again after a file's text changed, by an engine that fails: the store keeps the answer it held.
    FailedKeeps,
    /// Analysis has read a file when an edit replaces it.
    EditedDuringLint,
    /// A part applies the marker rule at two versions, each over its own file.
    TwoVersionsApart,
    /// A part applies the marker rule at two versions, both over one file.
    TwoVersionsTogether,
    /// A store copied to a worktree with fresh mtimes and a relocated package directory hits cache.
    PortableCache,
    /// Modifying a package file in a relocated worktree invalidates the copied cache.
    RelocatedPackageEdit,
    /// `--rule` prunes Ryo rules before analysis and reports only matched rules (exact and leaf).
    RuleFilterCold,
    /// `--rule` with an unknown pattern fails with `CheckError::UnknownRule`.
    UnknownRule,
    /// A cold or edited `--rule` run never pollutes `check.store`.
    RuleFilterDoesNotPolluteCache,
    /// A `--rule` run on a warm `check.store` hits cache without running analysis.
    RuleFilterWarmCache,
    /// Filtered runs match full and warm-cached runs identically with suppressions, `#ignore`, and `#delete`.
    RuleFilterSuppressions,
}

/// What a row changes about the fixture.
type Input = Scenario;

/// The rule ids found, sorted and joined, and whether the plan was kept.
type Value = String;
type Failure = CheckError;

const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("a_placed_workspace_reports_its_stray_file_its_missing_count_and_its_rule"),
        word: Word::Succeeds,
        input: || Scenario::Placed,
        expect: Expect::Value(String::new()),
    },
    Case {
        name: CaseName("a_second_run_with_nothing_changed_answers_the_kept_answer"),
        word: Word::Succeeds,
        input: || Scenario::Twice,
        expect: Expect::Value(String::new()),
    },
    Case {
        name: CaseName("a_second_run_after_the_lock_changed_checks_again"),
        word: Word::Succeeds,
        input: || Scenario::Relocked,
        expect: Expect::Value(String::new()),
    },
    Case {
        name: CaseName("a_root_variable_nothing_refers_to_is_a_format_finding"),
        word: Word::Succeeds,
        input: || Scenario::UnusedVariable,
        expect: Expect::Value(String::new()),
    },
    Case {
        name: CaseName("an_exclude_of_a_rule_entry_is_handed_to_ryo"),
        word: Word::Succeeds,
        input: || Scenario::EntryExcluded,
        expect: Expect::Value(String::new()),
    },
    Case {
        name: CaseName("a_file_under_rules_exclude_is_not_handed_to_ryo"),
        word: Word::Succeeds,
        input: || Scenario::RulesExcluded,
        expect: Expect::Value(String::new()),
    },
    Case {
        name: CaseName("a_file_added_since_the_last_run_is_listed"),
        word: Word::Succeeds,
        input: || Scenario::Added,
        expect: Expect::Value(String::new()),
    },
    Case {
        name: CaseName("many_runs_in_a_row_leave_a_bounded_store"),
        word: Word::Succeeds,
        input: || Scenario::Many,
        expect: Expect::Value(String::new()),
    },
    Case {
        name: CaseName("a_run_with_no_file_moved_answers_the_last_report"),
        word: Word::Succeeds,
        input: || Scenario::Unmoved,
        expect: Expect::Value(String::new()),
    },
    Case {
        name: CaseName("a_run_after_a_file_moved_asks_the_engine_again"),
        word: Word::Fails,
        input: || Scenario::Moved,
        expect: Expect::Refusal(|error| selection(matches!(error, CheckError::Analysis(_)))),
    },
    Case {
        name: CaseName("scoped_hits_match_cold_checks_and_require_an_unchanged_workspace"),
        word: Word::Succeeds,
        input: || Scenario::Rescoped,
        expect: Expect::Value(String::new()),
    },
    Case {
        name: CaseName("a_rule_the_engine_cannot_run_is_a_query_finding"),
        word: Word::Succeeds,
        input: || Scenario::Unrunnable,
        expect: Expect::Value(String::new()),
    },
    Case {
        name: CaseName(
            "a_rule_entry_that_governs_no_file_is_a_coverage_error_and_its_unrunnable_query_no_finding",
        ),
        word: Word::Succeeds,
        input: || Scenario::Idle,
        expect: Expect::Value(String::new()),
    },
    Case {
        name: CaseName("check_refuses_when_the_validation_proofs_are_missing"),
        word: Word::Refuses,
        input: || Scenario::Stale,
        expect: Expect::Refusal(|error| selection(matches!(error, CheckError::Proof { .. }))),
    },
    Case {
        name: CaseName("a_missing_lock_without_fix_is_refused"),
        word: Word::Refuses,
        input: || Scenario::Unlocked,
        expect: Expect::Refusal(|error| selection(matches!(error, CheckError::Lock { .. }))),
    },
    Case {
        name: CaseName("no_workspace_is_refused"),
        word: Word::Refuses,
        input: || Scenario::Nowhere,
        expect: Expect::Refusal(|error| selection(matches!(error, CheckError::Repository(_)))),
    },
    Case {
        name: CaseName("an_engine_that_fails_fails_the_check"),
        word: Word::Fails,
        input: || Scenario::EngineFails,
        expect: Expect::Refusal(|actual| {
            if actual
                == &(CheckError::Analysis(AnalysisError::Engine {
                    reason: "the fake fails".into(),
                }))
            {
                crate::cases::Selection::Matches
            } else {
                crate::cases::Selection::Differs
            }
        }),
    },
    Case {
        name: CaseName("a_root_file_the_manifest_cannot_read_fails_the_check"),
        word: Word::Fails,
        input: || Scenario::Broken,
        expect: Expect::Refusal(|error| selection(matches!(error, CheckError::Manifest { .. }))),
    },
    Case {
        name: CaseName("a_local_tastemaker_toml_is_no_root_to_check_from"),
        word: Word::Refuses,
        input: || Scenario::Local,
        expect: Expect::Refusal(|error| selection(matches!(error, CheckError::NotARoot { .. }))),
    },
    Case {
        name: CaseName("a_member_file_that_declares_a_workspace_is_refused"),
        word: Word::Refuses,
        input: || Scenario::MemberWithWorkspace,
        expect: Expect::Refusal(|error| selection(matches!(error, CheckError::Resolution { .. }))),
    },
    Case {
        name: CaseName("a_path_that_holds_no_file_of_the_workspace_is_refused"),
        word: Word::Refuses,
        input: || Scenario::Nonexistent,
        expect: Expect::Refusal(|error| {
            selection(matches!(error, CheckError::Within { path } if path == "nowhere"))
        }),
    },
    Case {
        name: CaseName("a_lock_that_does_not_read_is_refused_not_rewritten"),
        word: Word::Refuses,
        input: || Scenario::CorruptLock,
        expect: Expect::Refusal(|error| selection(matches!(error, CheckError::Manifest { .. }))),
    },
    Case {
        name: CaseName("an_unchanged_check_answers_the_kept_answer_reading_no_governed_file"),
        word: Word::Succeeds,
        input: || Scenario::ReadsNothing,
        expect: Expect::Value(String::new()),
    },
    Case {
        name: CaseName("one_edited_file_moves_only_its_own_row"),
        word: Word::Succeeds,
        input: || Scenario::OneEdit,
        expect: Expect::Value(String::new()),
    },
    Case {
        name: CaseName("an_edit_during_lint_cannot_cache_old_findings_for_the_new_source"),
        word: Word::Succeeds,
        input: || Scenario::EditedDuringLint,
        expect: Expect::Value(String::new()),
    },
    Case {
        name: CaseName("a_failed_check_keeps_the_answer_the_store_held"),
        word: Word::Succeeds,
        input: || Scenario::FailedKeeps,
        expect: Expect::Value(String::new()),
    },
    Case {
        name: CaseName("two_versions_reaching_one_file_with_one_finding_report_it_once"),
        word: Word::Succeeds,
        input: || Scenario::TwoVersionsTogether,
        expect: Expect::Value(String::new()),
    },
    Case {
        name: CaseName("a_rule_placed_at_two_versions_reports_the_findings_of_both"),
        word: Word::Succeeds,
        input: || Scenario::TwoVersionsApart,
        expect: Expect::Value(String::new()),
    },
    Case {
        name: CaseName(
            "a_store_copied_across_worktrees_with_new_stamps_and_relocated_packages_hits_cache",
        ),
        word: Word::Succeeds,
        input: || Scenario::PortableCache,
        expect: Expect::Value(String::new()),
    },
    Case {
        name: CaseName(
            "editing_a_package_file_in_a_relocated_worktree_invalidates_the_copied_cache",
        ),
        word: Word::Succeeds,
        input: || Scenario::RelocatedPackageEdit,
        expect: Expect::Value(String::new()),
    },
    Case {
        name: CaseName("rule_filter_runs_only_matched_rules_and_omits_others"),
        word: Word::Succeeds,
        input: || Scenario::RuleFilterCold,
        expect: Expect::Value(String::new()),
    },
    Case {
        name: CaseName("rule_filter_with_unknown_rule_is_refused"),
        word: Word::Refuses,
        input: || Scenario::UnknownRule,
        expect: Expect::Refusal(|error| {
            selection(matches!(error, CheckError::UnknownRule { rule } if rule == "no-such-rule"))
        }),
    },
    Case {
        name: CaseName("rule_filter_cache_miss_does_not_pollute_check_store"),
        word: Word::Succeeds,
        input: || Scenario::RuleFilterDoesNotPolluteCache,
        expect: Expect::Value(String::new()),
    },
    Case {
        name: CaseName("rule_filter_hits_warm_check_store_and_filters_findings"),
        word: Word::Succeeds,
        input: || Scenario::RuleFilterWarmCache,
        expect: Expect::Value(String::new()),
    },
    Case {
        name: CaseName(
            "rule_filter_matches_full_and_warm_reports_with_suppressions_and_directives",
        ),
        word: Word::Succeeds,
        input: || Scenario::RuleFilterSuppressions,
        expect: Expect::Value(String::new()),
    },
];

/// The lifecycle rows: what a row answers, or nothing for a row of the others.
fn lifecycle(scenario: Scenario) -> Option<Result<Value, Failure>> {
    use crate::outbound::check_store::interface::CheckStorePort as _;
    match scenario {
        Scenario::EditedDuringLint => return Some(edited_during_lint()),
        Scenario::PortableCache => return Some(portable_cache()),
        Scenario::RelocatedPackageEdit => return Some(relocated_package_edit()),
        Scenario::RuleFilterCold => return Some(rule_filter_cold()),
        Scenario::UnknownRule => return Some(unknown_rule()),
        Scenario::RuleFilterDoesNotPolluteCache => return Some(rule_filter_does_not_pollute()),
        Scenario::RuleFilterWarmCache => return Some(rule_filter_warm_cache()),
        Scenario::RuleFilterSuppressions => return Some(rule_filter_suppressions()),
        Scenario::ReadsNothing | Scenario::OneEdit | Scenario::FailedKeeps => {}
        Scenario::Placed
        | Scenario::Twice
        | Scenario::Relocked
        | Scenario::CorruptLock
        | Scenario::Unlocked
        | Scenario::EngineFails
        | Scenario::Nowhere
        | Scenario::UnusedVariable
        | Scenario::EntryExcluded
        | Scenario::RulesExcluded
        | Scenario::Added
        | Scenario::Unmoved
        | Scenario::Moved
        | Scenario::Rescoped
        | Scenario::Unrunnable
        | Scenario::Idle
        | Scenario::Stale
        | Scenario::Broken
        | Scenario::Local
        | Scenario::MemberWithWorkspace
        | Scenario::Nonexistent
        | Scenario::Many
        | Scenario::TwoVersionsApart
        | Scenario::TwoVersionsTogether => return None,
    }
    let store = Arc::new(StoreFake::default());
    let files = repository();
    let held = files.clone();
    let answer = (|| -> Result<Value, Failure> {
        let check = use_case(files, analysis(), &store)?;
        let _first = check.check(request(Fixing::Fix))?;
        let kept = store.answers.checked();
        held.reads
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .clear();
        if !matches!(scenario, Scenario::ReadsNothing)
            && let Ok(mut texts) = held.files.lock()
        {
            drop(texts.insert(
                tastemaker_values::domain::paths::types::RepoPath("src/a/errors.txt".into()),
                tastemaker_values::domain::files::types::FileText(
                    "// edited, and longer than the text it replaces\n".into(),
                ),
            ));
        }
        let now = if matches!(scenario, Scenario::FailedKeeps) {
            let failing = AnalysisFake {
                fails: true,
                ..AnalysisFake::default()
            };
            let refused = use_case(held.clone(), failing, &store)?.check(request(Fixing::Report));
            if !matches!(refused, Err(CheckError::Analysis(_))) {
                return Ok(format!("the failing engine answered {refused:?}"));
            }
            store.answers.checked()
        } else {
            let _again = check.check(request(Fixing::Report))?;
            store.answers.checked()
        };
        let read = held
            .reads
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .clone();
        let moved = now
            .files
            .iter()
            .filter(|file| !kept.files.contains(file))
            .map(|file| match &file.location {
                crate::outbound::check_store::types::CheckedLocation::Repository(path) => {
                    path.0.to_string()
                }
                crate::outbound::check_store::types::CheckedLocation::Package { package, path } => {
                    format!("{}/{}", package.0, path.0)
                }
            })
            .collect::<Vec<_>>();
        let only_tomls = read
            .iter()
            .all(|path| path.0.ends_with("tastemaker.toml") || path.0.ends_with("tastemaker.lock"));
        let holds = (matches!(scenario, Scenario::ReadsNothing) && now == kept && only_tomls)
            || (matches!(scenario, Scenario::OneEdit) && moved == ["src/a/errors.txt"])
            || (matches!(scenario, Scenario::FailedKeeps) && now == kept);
        Ok(if holds {
            String::new()
        } else {
            format!("read {read:?}, moved {moved:?}")
        })
    })();
    Some(answer)
}

fn subject(scenario: Input) -> Result<Value, Failure> {
    if let Some(answer) = lifecycle(scenario) {
        return answer;
    }
    if let Some(answer) = two_versions(scenario) {
        return answer;
    }
    if matches!(scenario, Scenario::Placed) {
        super::fixtures::serial_and_parallel_agree()?;
    }
    let store = Arc::new(StoreFake::default());
    let mut files = repository();
    if matches!(scenario, Scenario::Nowhere) {
        files.workspace = crate::outbound::repository::fixtures::fake::FakeWorkspace::Missing;
    }
    let edited = edited_workspace(scenario, &files);
    if let Some(text) = edited
        && let Ok(mut root) = files.files.lock()
    {
        drop(root.insert(
            tastemaker_values::domain::paths::types::RepoPath("tastemaker.toml".into()),
            tastemaker_values::domain::files::types::FileText(text.into()),
        ));
    }
    let engine = engine_for(scenario);
    let fixing = if matches!(scenario, Scenario::Unlocked) {
        Fixing::Report
    } else {
        Fixing::Fix
    };
    let held = files.clone();
    let check = use_case(files, engine, &store)?;
    if matches!(scenario, Scenario::Nonexistent) {
        let _checked = check.check(CheckRequest {
            within: vec![tastemaker_values::domain::paths::types::RepoPath(
                "nowhere".into(),
            )],
            ..request(fixing)
        })?;
        return Ok("a check within no file unexpectedly succeeded".to_owned());
    }
    let mut report = check.check(request(fixing))?;
    if matches!(scenario, Scenario::Added) {
        return added(&check, &held, &store, report.report.findings.len());
    }
    if matches!(scenario, Scenario::Many) {
        return many(&check, &held, &store);
    }
    if matches!(
        scenario,
        Scenario::Unmoved | Scenario::Moved | Scenario::Rescoped
    ) {
        report = rechecked(scenario, &check, &held, &store)?;
    }
    if matches!(scenario, Scenario::Stale) {
        if let Ok(mut rows) = store.proofs.tables.lock() {
            rows.clear();
        }
        let _refused = check.check(request(Fixing::Report))?;
        return Ok("a check without proofs unexpectedly succeeded".to_owned());
    }
    if matches!(scenario, Scenario::Relocked) {
        return relocked(&check, &held, &store);
    }
    if matches!(scenario, Scenario::CorruptLock) {
        if let Ok(mut held_files) = held.files.lock() {
            drop(held_files.insert(
                tastemaker_values::domain::paths::types::RepoPath("tastemaker.lock".into()),
                tastemaker_values::domain::files::types::FileText("not a lock [[".into()),
            ));
        }
        let _rewritten = check.check(request(Fixing::Fix))?;
        return Ok("a lock that does not read was rewritten".to_owned());
    }
    if matches!(scenario, Scenario::Twice) {
        // The first run rewrote its lock and kept its answer resting on it, so the second answers that.
        let before = kept(&store);
        report = check.check(request(Fixing::Report))?;
        if kept(&store) != before {
            return Ok("the second run checked again".to_owned());
        }
    }
    let mut found = report
        .report
        .findings
        .iter()
        .map(|finding| {
            tastemaker_values::domain::findings::service::printed(&finding.rule)
                .0
                .to_string()
        })
        .collect::<Vec<_>>();
    found.sort();
    let found = found.join(" ");
    let expected = expected_rules(scenario);
    Ok(if found == expected {
        String::new()
    } else {
        found
    })
}

/// The two-versions rows: the marker findings of a part that applies the rule at two versions, or nothing for a row of
/// the others.
fn two_versions(scenario: Scenario) -> Option<Result<Value, Failure>> {
    let (rules, paths, expected): (fn() -> PackagesFake, &[&str], &str) =
        if matches!(scenario, Scenario::TwoVersionsApart) {
            (
                || two_versions_package(TWO_VERSIONS_APART),
                &["src/a/one.txt", "src/b/two.txt"],
                "p/marker src/a/one.txt; p/marker src/b/two.txt",
            )
        } else if matches!(scenario, Scenario::TwoVersionsTogether) {
            (
                || two_versions_package(TWO_VERSIONS_TOGETHER),
                &["src/a/one.txt"],
                "p/marker src/a/one.txt",
            )
        } else {
            return None;
        };
    let store = Arc::new(StoreFake::default());
    let answer = (|| -> Result<Value, Failure> {
        let check = use_case_of(
            rules,
            two_versions_validation,
            two_versions_repository(),
            two_versions_analysis(paths),
            &store,
        )?;
        let report = check.check(request(Fixing::Fix))?;
        let mut found = report
            .report
            .findings
            .iter()
            .map(|finding| {
                format!(
                    "{} {}",
                    tastemaker_values::domain::findings::service::printed(&finding.rule).0,
                    finding.path.0
                )
            })
            .filter(|found| found.starts_with("p/marker "))
            .collect::<Vec<_>>();
        found.sort();
        let found = found.join("; ");
        Ok(if found == expected {
            String::new()
        } else {
            found
        })
    })();
    Some(answer)
}

/// How many times the check kept its answer: a run that checks again keeps it again.
fn kept(store: &StoreFake) -> usize {
    *store
        .answers
        .check_saves
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

/// Checks again after the lock's text changed: the kept answer rests on the lock before, so the check runs again.
fn relocked(
    check: &CheckUseCaseImpl,
    held: &RepositoryFake,
    store: &StoreFake,
) -> Result<Value, Failure> {
    let before = kept(store);
    let lock = tastemaker_values::domain::paths::types::RepoPath("tastemaker.lock".into());
    if let Ok(mut files) = held.files.lock()
        && let Some(text) = files.get(&lock).cloned()
    {
        drop(files.insert(
            lock,
            tastemaker_values::domain::files::types::FileText(
                format!("{}# relocked\n", text.0).into(),
            ),
        ));
    }
    let _report = check.check(request(Fixing::Report))?;
    Ok(if kept(store) == before {
        "the run after the lock changed answered the answer resting on the lock before".to_owned()
    } else {
        String::new()
    })
}

/// Checks again after a part was added to the files: the walk must find it, and the check run again.
fn added(
    check: &CheckUseCaseImpl,
    held: &RepositoryFake,
    store: &StoreFake,
    before: usize,
) -> Result<Value, Failure> {
    let planned = kept(store);
    if let Ok(mut files) = held.files.lock() {
        drop(files.insert(
            tastemaker_values::domain::paths::types::RepoPath("src/c/notes.txt".into()),
            tastemaker_values::domain::files::types::FileText("c\n".into()),
        ));
    }
    let report = check.check(request(Fixing::Report))?;
    Ok(
        if kept(store) != planned && report.report.findings.len() > before {
            String::new()
        } else {
            "the added part was not listed".to_owned()
        },
    )
}

/// Checks twelve times in a row, a file added before each: what the store keeps is the last run's, every file it rests
/// on named once, and validation's proofs as many as after the first run, never a copy for each run.
fn many(
    check: &CheckUseCaseImpl,
    held: &RepositoryFake,
    store: &StoreFake,
) -> Result<Value, Failure> {
    use crate::outbound::check_store::interface::CheckStorePort as _;
    let proofs = store.proofs.held();
    for run in 0_u8..12 {
        if let Ok(mut files) = held.files.lock() {
            drop(files.insert(
                tastemaker_values::domain::paths::types::RepoPath(
                    format!("src/c/note-{run}.txt").into(),
                ),
                tastemaker_values::domain::files::types::FileText("c\n".into()),
            ));
        }
        drop(check.check(request(Fixing::Report))?);
    }
    let kept = store.answers.checked();
    let named = kept
        .files
        .iter()
        .map(|file| &file.location)
        .collect::<std::collections::BTreeSet<_>>()
        .len();
    Ok(
        if store.proofs.held() == proofs && named == kept.files.len() {
            String::new()
        } else {
            format!(
                "the store grew: {} proofs (from {proofs}), {} files kept, {named} of them named once",
                store.proofs.held(),
                kept.files.len()
            )
        },
    )
}

/// Checks again with nothing changed, or a file's text changed, by an engine that fails: the answer is the last
/// report unless the lint call must be made again.
fn rechecked(
    scenario: Scenario,
    check: &CheckUseCaseImpl,
    held: &RepositoryFake,
    store: &Arc<StoreFake>,
) -> Result<super::types::CheckReport, Failure> {
    let _first = check.check(request(Fixing::Report))?;
    if matches!(scenario, Scenario::Moved)
        && let Ok(mut files) = held.files.lock()
    {
        drop(files.insert(
            tastemaker_values::domain::paths::types::RepoPath("src/a/errors.txt".into()),
            tastemaker_values::domain::files::types::FileText(
                "// moved, and longer than the text it replaces\n".into(),
            ),
        ));
    }
    let failing = AnalysisFake {
        fails: true,
        ..AnalysisFake::default()
    };
    let cached = use_case(held.clone(), failing, store)?;
    if matches!(scenario, Scenario::Rescoped) {
        compare_scopes(&cached, held)?;
    }
    cached.check(request(Fixing::Report))
}

/// A failing engine proves that the full answer served every unchanged scope.
fn compare_scopes(cached: &CheckUseCaseImpl, held: &RepositoryFake) -> Result<(), Failure> {
    use tastemaker_values::domain::files::types::FileText;
    use tastemaker_values::domain::paths::types::RepoPath;
    let scoped = |paths: &[&str]| CheckRequest {
        within: paths.iter().map(|path| RepoPath((*path).into())).collect(),
        ..request(Fixing::Report)
    };
    let full = cached.check(request(Fixing::Report))?.report;
    for (paths, expected_paths) in [
        (&["src/a"][..], &["src/a/errors.txt", "src/a/stray.txt"][..]),
        (&["src/a/errors.txt"], &["src/a/errors.txt"]),
        (&["src/b/notes.txt"], &["src/b/notes.txt"]),
        (
            &["src/a", "src/a/errors.txt", "src/b/notes.txt"],
            &["src/a/errors.txt", "src/a/stray.txt", "src/b/notes.txt"],
        ),
    ] {
        let cold_store = StoreFake::default();
        let fresh = use_case(held.clone(), analysis(), &cold_store)?;
        let expected = fresh.check(scoped(paths))?.report;
        let observed = cached.check(scoped(paths))?.report;
        assert_eq!(observed, expected);
        let mut found = observed
            .findings
            .iter()
            .map(|f| &*f.path.0)
            .collect::<Vec<_>>();
        found.sort_unstable();
        assert_eq!(found, expected_paths);
        assert!(observed.sourced.is_empty());
        let failing = AnalysisFake {
            fails: true,
            ..AnalysisFake::default()
        };
        let next = use_case(held.clone(), failing, &cold_store)?;
        assert_eq!(next.check(request(Fixing::Report))?.report, full);
    }
    // Suppressions follow the finding path even if two findings share a rule.
    let mut suppressed = full;
    suppressed.suppressed = suppressed
        .findings
        .drain(..)
        .map(
            |finding| tastemaker_values::domain::findings::types::Suppression {
                finding,
                reason: tastemaker_values::domain::findings::types::Reason("test exemption".into()),
            },
        )
        .collect();
    let one = super::service::scoped(suppressed, &[RepoPath("src/a/errors.txt".into())]);
    assert_eq!(one.suppressed.len(), 1);
    assert!(
        one.suppressed
            .iter()
            .all(|item| &*item.finding.path.0 == "src/a/errors.txt")
    );
    let outside = RepoPath("src/b/notes.txt".into());
    let original = held.read(&outside)?;
    held.write(&outside, &FileText("changed outside the filter".into()))?;
    assert!(matches!(
        cached.check(scoped(&["src/a"])),
        Err(CheckError::Analysis(_))
    ));
    held.write(&outside, &original)?;
    Ok(())
}

/// The root `tastemaker.toml` the row edits the fixture's to, none when it keeps it.
fn edited_workspace(scenario: Scenario, files: &RepositoryFake) -> Option<String> {
    match scenario {
        Scenario::UnusedVariable => Some(super::fixtures::WORKSPACE.replace(
            "closed = false\n",
            "closed = false\nvariables = { unused = [\"x\"] }\n",
        )),
        Scenario::EntryExcluded => Some(super::fixtures::WORKSPACE.replace(
            "rule = \"p/marker\", include = [\"**\"]",
            "rule = \"p/marker\", include = [\"**\"], exclude = [\"src/a\"]",
        )),
        Scenario::RulesExcluded => Some(super::fixtures::WORKSPACE.replace(
            "name = \"w\",",
            "name = \"w\", rules-exclude = [\"src/a/errors.txt\"],",
        )),
        Scenario::Idle => Some(super::fixtures::WORKSPACE.replace(
            "rule = \"p/marker\", include = [\"**\"]",
            "rule = \"p/marker\", include = [\"nowhere/**\"]",
        )),
        Scenario::Broken => Some(super::fixtures::BROKEN_WORKSPACE.to_owned()),
        Scenario::Local => Some("closed = false\n".to_owned()),
        Scenario::MemberWithWorkspace => Some(super::fixtures::member_workspace(files)),
        Scenario::Placed
        | Scenario::Twice
        | Scenario::Relocked
        | Scenario::CorruptLock
        | Scenario::Unmoved
        | Scenario::Moved
        | Scenario::Rescoped
        | Scenario::Added
        | Scenario::Unlocked
        | Scenario::Unrunnable
        | Scenario::EngineFails
        | Scenario::Nowhere
        | Scenario::Stale
        | Scenario::Nonexistent
        | Scenario::Many
        | Scenario::ReadsNothing
        | Scenario::OneEdit
        | Scenario::FailedKeeps
        | Scenario::EditedDuringLint
        | Scenario::TwoVersionsApart
        | Scenario::TwoVersionsTogether
        | Scenario::PortableCache
        | Scenario::RelocatedPackageEdit
        | Scenario::RuleFilterCold
        | Scenario::UnknownRule
        | Scenario::RuleFilterDoesNotPolluteCache
        | Scenario::RuleFilterWarmCache
        | Scenario::RuleFilterSuppressions => None,
    }
}

/// The engine the row runs the check over.
fn engine_for(scenario: Scenario) -> AnalysisFake {
    if matches!(scenario, Scenario::EngineFails) {
        AnalysisFake {
            fails: true,
            ..AnalysisFake::default()
        }
    } else if matches!(scenario, Scenario::Unrunnable | Scenario::Idle) {
        AnalysisFake {
            unrunnable: vec!["MARKER".into()],
            ..analysis()
        }
    } else {
        analysis()
    }
}

/// The rules the row expects the check to find, sorted and joined by a space.
fn expected_rules(scenario: Scenario) -> String {
    match scenario {
        Scenario::UnusedVariable => format!("{FOUND} tastemaker#format"),
        Scenario::EntryExcluded | Scenario::RulesExcluded => FOUND.replace("p/marker ", ""),
        Scenario::Unrunnable => FOUND.replace("p/marker ", "p/marker#query "),
        // An entry that reaches no file is a `#coverage` error; the rule the engine cannot run there has nothing to find.
        Scenario::Idle => FOUND.replace("p/marker ", "p/marker#coverage "),
        Scenario::Placed
        | Scenario::Twice
        | Scenario::Relocked
        | Scenario::CorruptLock
        | Scenario::Unmoved
        | Scenario::Moved
        | Scenario::Rescoped
        | Scenario::Added
        | Scenario::Unlocked
        | Scenario::EngineFails
        | Scenario::Nowhere
        | Scenario::Stale
        | Scenario::Broken
        | Scenario::Local
        | Scenario::MemberWithWorkspace
        | Scenario::Nonexistent
        | Scenario::Many
        | Scenario::ReadsNothing
        | Scenario::OneEdit
        | Scenario::FailedKeeps
        | Scenario::EditedDuringLint
        | Scenario::TwoVersionsApart
        | Scenario::TwoVersionsTogether
        | Scenario::PortableCache
        | Scenario::RelocatedPackageEdit
        | Scenario::RuleFilterCold
        | Scenario::UnknownRule
        | Scenario::RuleFilterDoesNotPolluteCache
        | Scenario::RuleFilterWarmCache
        | Scenario::RuleFilterSuppressions => FOUND.to_owned(),
    }
}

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

/// Edit the marker file just after the engine produces its findings.
struct EditingAnalysis {
    engine: AnalysisFake,
    files: RepositoryFake,
}

impl AnalysisPort for EditingAnalysis {
    fn lint(&self, request: AnalysisRequest) -> Result<AnalysisReport, AnalysisError> {
        use tastemaker_values::domain::files::types::FileText;
        use tastemaker_values::domain::paths::types::RepoPath;
        let report = self.engine.lint(request)?;
        self.files
            .write(
                &RepoPath("src/a/errors.txt".into()),
                &FileText("errors\n".into()),
            )
            .map_err(|error| AnalysisError::Engine {
                reason: error.to_string(),
            })?;
        Ok(report)
    }

    fn validate(&self, query: &QueryText) -> Result<QueryVerdict, AnalysisError> {
        self.engine.validate(query)
    }

    fn relations(&self) -> Result<CatalogEntries, AnalysisError> {
        self.engine.relations()
    }

    fn relation(&self, name: &CatalogName) -> Result<RelationAnswer, AnalysisError> {
        self.engine.relation(name)
    }

    fn operators(&self) -> Result<CatalogEntries, AnalysisError> {
        self.engine.operators()
    }

    fn operator(&self, name: &CatalogName) -> Result<OperatorAnswer, AnalysisError> {
        self.engine.operator(name)
    }

    fn grammar(&self) -> Result<Grammar, AnalysisError> {
        self.engine.grammar()
    }
}

/// The interrupted run must leave no answer, and only the stable replacement is reusable.
fn edited_during_lint() -> Result<Value, Failure> {
    use tastemaker_values::domain::findings::service::printed;
    use tastemaker_values::domain::paths::types::RepoPath;
    let files = repository();
    let store = StoreFake::default();
    let source = [RepoPath("src/a/errors.txt".into())];
    let before = files.stamps(&source)?;
    let editing = EditingAnalysis {
        engine: analysis(),
        files: files.clone(),
    };
    let first = use_case(files.clone(), editing, &store)?.check(request(Fixing::Fix))?;
    let marker = |finding: &tastemaker_values::domain::findings::types::Finding| {
        &*printed(&finding.rule).0 == "p/marker"
    };
    assert!(first.report.findings.iter().any(marker));
    assert_ne!(files.stamps(&source)?, before);
    assert_eq!(kept(&store), 0);
    let second =
        use_case(files.clone(), AnalysisFake::default(), &store)?.check(request(Fixing::Report))?;
    assert!(!second.report.findings.iter().any(marker));
    assert_eq!(kept(&store), 1);

    // The next unchanged check must still reuse the stable result.
    let failing = AnalysisFake {
        fails: true,
        ..AnalysisFake::default()
    };
    let third = use_case(files, failing, &store)?.check(request(Fixing::Report))?;
    assert_eq!(third.report, second.report);
    Ok(String::new())
}

/// Directory under `/fake` where `PackagesFake::locate` resolves relative `path = "p"`,
/// distinct from `/p` where `super::fixtures::package()` lives.
fn relocated_package_root() -> Box<str> {
    format!("{}/p", std::path::Path::new("/fake").join("").display()).into()
}

/// Package `p` placed at a relocated directory relative to the `/p` where the cache was built.
fn relocated_package() -> PackagesFake {
    let root = relocated_package_root();
    let mut moved = super::fixtures::package();
    moved.files = moved
        .files
        .into_iter()
        .map(|((_, path), text)| ((root.clone(), path), text))
        .collect();
    moved
}

/// Relocated package `p` with a modified `package.toml`.
fn edited_relocated_package() -> PackagesFake {
    let root = relocated_package_root();
    let mut moved = relocated_package();
    drop(moved.files.insert(
        (root, "package.toml".into()),
        format!("{}# edited\n", super::fixtures::PACKAGE).into(),
    ));
    moved
}

/// Builds a `CheckUseCaseImpl` reusing an existing `StoreFake` (both `check.store` and
/// `validate.store`) without re-running validation, simulating a copied `.tastemaker_cache`.
fn check_with_copied_store(
    repository: RepositoryFake,
    packages: PackagesFake,
    analysis: impl AnalysisPort + 'static,
    store: &StoreFake,
) -> CheckUseCaseImpl {
    use super::use_case::CheckPorts;
    use crate::outbound::check_store::fixtures::fake::CheckStoreFake;
    use crate::outbound::digest::fixtures::fake::DigestFake;
    use crate::outbound::validate_store::fixtures::fake::ValidateStoreFake;

    let scheduler: Arc<dyn crate::outbound::scheduler::interface::SchedulerPort> =
        Arc::new(crate::outbound::scheduler::fixtures::fake::SchedulerFake);
    let matching: Arc<dyn crate::outbound::matching::interface::MatchingPort> =
        Arc::new(crate::outbound::matching::factory::globset());
    let digest: Arc<dyn crate::outbound::digest::interface::DigestPort> = Arc::new(DigestFake);
    let reporting = Arc::new(
        crate::application::reporting::service::ReportingService::new(
            scheduler,
            Arc::clone(&matching),
            Arc::clone(&digest),
        ),
    );
    let analysis: Arc<dyn AnalysisPort> = Arc::new(analysis);
    CheckUseCaseImpl::new(CheckPorts {
        reporting,
        repository: Arc::new(repository),
        manifest: Arc::new(crate::outbound::manifest::factory::toml()),
        packages: Arc::new(packages),
        counting: Arc::clone(&analysis),
        analysis,
        store: Arc::<CheckStoreFake>::clone(&store.answers),
        proofs: Arc::<ValidateStoreFake>::clone(&store.proofs),
        digest,
        matching,
        templates: Arc::new(crate::outbound::templates::factory::minijinja()),
    })
}

/// Copying `check.store` to a worktree with fresh mtimes and relocated package directories hits cache
/// without running analysis, and refreshes the kept stamps so later runs read no governed files.
fn portable_cache() -> Result<Value, Failure> {
    use crate::outbound::check_store::interface::CheckStorePort as _;
    use crate::outbound::check_store::types::CheckedLocation;
    use tastemaker_values::domain::files::types::ModifiedTime;

    let store = StoreFake::default();
    let files = repository();
    let first = use_case(files.clone(), analysis(), &store)?.check(request(Fixing::Fix))?;

    // Mutate every kept file stamp to simulate fresh checkout mtimes in a second worktree.
    let mut copied = store.answers.checked();
    assert!(
        copied
            .files
            .iter()
            .any(|file| matches!(file.location, CheckedLocation::Package { .. })),
        "the store must record package definition files"
    );
    for file in &mut copied.files {
        file.stamp.modified = ModifiedTime(999_999_999);
    }
    store
        .answers
        .keep_checked(&copied)
        .map_err(|error| CheckError::Resolution {
            message: error.to_string(),
        })?;

    // Check against the relocated package with a failing analysis port: must hit cache without re-validating.
    let failing = AnalysisFake {
        fails: true,
        ..AnalysisFake::default()
    };
    let relocated = check_with_copied_store(files.clone(), relocated_package(), failing, &store);
    let second = relocated.check(request(Fixing::Report))?;
    assert_eq!(second.report, first.report);

    // Stamps were refreshed on the hit, so the next check reads only workspace metadata.
    assert!(
        store
            .answers
            .checked()
            .files
            .iter()
            .all(|file| file.stamp.modified != ModifiedTime(999_999_999)),
        "the hit must refresh moved stamps in the store"
    );
    files
        .reads
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .clear();
    let third = relocated.check(request(Fixing::Report))?;
    assert_eq!(third.report, first.report);
    let read = files
        .reads
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .clone();
    assert!(
        read.iter()
            .all(|path| path.0.ends_with("tastemaker.toml") || path.0.ends_with("tastemaker.lock")),
        "refreshed stamps must skip reading governed files: {read:?}"
    );
    // Unreadable files (empty digest) must still require matching stamps so edits never hit stale cache.
    let unreadable = |digest: &str, modified: u64| {
        use crate::outbound::check_store::types::{CheckedFile, CheckedPath};
        use tastemaker_values::domain::digests::types::Digest;
        use tastemaker_values::domain::files::types::Stamp;
        CheckedFile {
            location: CheckedLocation::Repository(CheckedPath("src/bin.dat".into())),
            digest: Digest(digest.into()),
            stamp: Stamp {
                modified: ModifiedTime(modified),
                ..Stamp::default()
            },
        }
    };
    let symlink = crate::outbound::check_store::types::CheckedFile {
        location: CheckedLocation::Repository(crate::outbound::check_store::types::CheckedPath(
            "src/link".into(),
        )),
        digest: tastemaker_values::domain::digests::types::Digest::default(),
        stamp: tastemaker_values::domain::files::types::Stamp::default(),
    };
    assert_eq!(
        super::service::inventory_match(&[unreadable("abc123", 10)], &[unreadable("abc123", 20)]),
        super::types::InventoryMatch::Same,
    );
    assert_eq!(
        super::service::inventory_match(
            std::slice::from_ref(&symlink),
            std::slice::from_ref(&symlink),
        ),
        super::types::InventoryMatch::Same,
    );
    assert_eq!(
        super::service::inventory_match(&[unreadable("", 10)], &[unreadable("", 20)]),
        super::types::InventoryMatch::Different,
    );
    Ok(String::new())
}

/// Modifying a package file in a relocated worktree invalidates the copied `check.store`.
fn relocated_package_edit() -> Result<Value, Failure> {
    let store = StoreFake::default();
    let files = repository();
    let _first = use_case(files.clone(), analysis(), &store)?.check(request(Fixing::Fix))?;

    let failing = AnalysisFake {
        fails: true,
        ..AnalysisFake::default()
    };
    let relocated = check_with_copied_store(files, edited_relocated_package(), failing, &store);
    let outcome = relocated.check(request(Fixing::Report));
    assert!(
        matches!(outcome, Err(CheckError::Analysis(_))),
        "editing a package file must miss check.store and invoke analysis, got {outcome:?}"
    );
    Ok(String::new())
}

/// Recording analysis wrapper that captures the rule ids passed to every non-hosted `lint` call.
struct RecordingAnalysis {
    engine: AnalysisFake,
    seen: Arc<std::sync::Mutex<Vec<Vec<String>>>>,
}

impl AnalysisPort for RecordingAnalysis {
    fn lint(&self, request: AnalysisRequest) -> Result<AnalysisReport, AnalysisError> {
        if matches!(
            request.hosted,
            crate::outbound::analysis::types::Hosted::Nothing
        ) {
            let ids = request
                .rules
                .iter()
                .map(|rule| rule.id.0.to_string())
                .collect::<Vec<_>>();
            self.seen
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner)
                .push(ids);
        }
        self.engine.lint(request)
    }

    fn validate(&self, query: &QueryText) -> Result<QueryVerdict, AnalysisError> {
        self.engine.validate(query)
    }

    fn relations(&self) -> Result<CatalogEntries, AnalysisError> {
        self.engine.relations()
    }

    fn relation(&self, name: &CatalogName) -> Result<RelationAnswer, AnalysisError> {
        self.engine.relation(name)
    }

    fn operators(&self) -> Result<CatalogEntries, AnalysisError> {
        self.engine.operators()
    }

    fn operator(&self, name: &CatalogName) -> Result<OperatorAnswer, AnalysisError> {
        self.engine.operator(name)
    }

    fn grammar(&self) -> Result<Grammar, AnalysisError> {
        self.engine.grammar()
    }
}

/// A second rule alongside `p/marker` so `--rule` pruning can be observed directly in `AnalysisRequest`.
const SECOND_RULE: &str = r#"description = "A second marker comment is reported."
why = "A test needs a second rule to prove filtering drops unmatched rules."
query = '''
let found = select * from "comment" where text = " MARKER_TWO";
emit found subject "file" key("span");
'''

[diagnostic]
primary = "span"
message = "a second marker"
help = "Remove the second marker."

[[scenarios]]
id = "second-in-a-comment"
scenario = "A second marker comment is reported."
given.include = ["**"]
given.files."src/a/errors.txt" = "MARKER_TWO\n"
then.findings = [{ path = "src/a/errors.txt", line = 1 }]

[[scenarios]]
id = "second-outside-the-included-files"
scenario = "A second marker outside included files is not reported."
given.include = ["docs/**"]
given.files."src/a/errors.txt" = "MARKER_TWO\n"
given.files."docs/notes.txt" = "notes\n"
"#;

/// Workspace applying both `p/marker` and `p/second` plus the `p/part` spec.
const TWO_RULES_WORKSPACE: &str = r#"workspace = { name = "w", dependencies = [{ package = "p", path = "p" }] }
closed = false
rules = [
  { rule = "p/marker", include = ["**"] },
  { rule = "p/second", include = ["**"] },
]
specs = [{ spec = "p/part", include = ["src/{domain}"] }]
"#;

/// Package holding both `p/marker` and `p/second`.
fn two_rules_package() -> PackagesFake {
    PackagesFake::of(
        "p",
        &[
            ("package.toml", super::fixtures::PACKAGE),
            ("rules/marker/0.1.0/rule.toml", super::fixtures::RULE),
            ("rules/second/0.1.0/rule.toml", SECOND_RULE),
            ("specs/part/0.1.0/spec.toml", super::fixtures::SPEC),
            (
                "specs/part/0.1.0/templates/errors/template.toml",
                super::fixtures::TEMPLATE,
            ),
        ],
    )
}

/// Repository for the two-rule workspace.
fn two_rules_repository() -> RepositoryFake {
    RepositoryFake::of(&[
        ("tastemaker.toml", TWO_RULES_WORKSPACE),
        ("src/a/errors.txt", "MARKER\nSECOND\nerrors\n"),
        ("src/a/stray.txt", "stray\n"),
        ("src/b/notes.txt", "b\n"),
    ])
}

/// Sorted printed rule ids from `report.findings`.
fn finding_rules(report: &tastemaker_values::domain::findings::types::Report) -> Vec<String> {
    let mut rules = report
        .findings
        .iter()
        .map(|finding| {
            tastemaker_values::domain::findings::service::printed(&finding.rule)
                .0
                .to_string()
        })
        .collect::<Vec<_>>();
    rules.sort();
    rules
}

/// Builds a `CheckRequest` narrowed to `rules`.
fn request_for_rules(fixing: Fixing, rules: &[&str]) -> CheckRequest {
    CheckRequest {
        rules: rules
            .iter()
            .map(|rule| RuleFilter((*rule).into()))
            .collect(),
        ..request(fixing)
    }
}

/// `--rule` prunes Ryo rules before analysis, supports exact full IDs, leaf names, repeatable flags,
/// non-Ryo structural checks, and rejects partial non-segment suffixes.
fn rule_filter_cold() -> Result<Value, Failure> {
    let store = StoreFake::default();
    let seen = Arc::new(std::sync::Mutex::new(Vec::new()));
    let mut fake = AnalysisFake::default();
    fake.invalid.push("MARKER".into());
    drop(fake.rows.insert(
        "\" MARKER\"".into(),
        vec![("src/a/errors.txt".into(), "0..6".into())],
    ));
    drop(fake.rows.insert(
        "\" MARKER_TWO\"".into(),
        vec![("src/a/errors.txt".into(), "7..17".into())],
    ));
    let recording = RecordingAnalysis {
        engine: fake,
        seen: Arc::clone(&seen),
    };
    let check = use_case_of(
        two_rules_package,
        two_rules_repository,
        two_rules_repository(),
        recording,
        &store,
    )?;

    // Exact full ID: passes only `p/marker` (+ comments), never `p/second`.
    let by_full = check.check(request_for_rules(Fixing::Fix, &["p/marker"]))?;
    assert_eq!(finding_rules(&by_full.report), vec!["p/marker"]);
    let passed = seen
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .clone();
    assert_eq!(passed.len(), 1);
    assert!(passed[0].iter().any(|id| id == "p/marker"));
    assert!(!passed[0].iter().any(|id| id == "p/second"));

    // Leaf name: `second` matches `p/second` and omits `p/marker` and structural checks.
    seen.lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .clear();
    let by_leaf = check.check(request_for_rules(Fixing::Report, &["second"]))?;
    assert_eq!(finding_rules(&by_leaf.report), vec!["p/second"]);
    let passed = seen
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .clone();
    assert_eq!(passed.len(), 1);
    assert!(passed[0].iter().any(|id| id == "p/second"));
    assert!(!passed[0].iter().any(|id| id == "p/marker"));

    // Repeatable `--rule` combining a Ryo rule and a structural count check.
    let combined = check.check(request_for_rules(
        Fixing::Report,
        &["marker", "errors#count"],
    ))?;
    assert_eq!(
        finding_rules(&combined.report),
        vec!["p/marker", "p/part/errors#count"]
    );

    // Non-Ryo `#closed` check prunes user rules while keeping `tastemaker-comments` for suppressions.
    seen.lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .clear();
    let closed = check.check(request_for_rules(Fixing::Report, &["part#closed"]))?;
    assert_eq!(
        finding_rules(&closed.report),
        vec!["p/part#closed", "p/part#closed"]
    );
    let passed = seen
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .clone();
    assert_eq!(
        passed,
        vec![vec!["tastemaker-comments".to_owned()]],
        "filtering to `#closed` must prune query rules while retaining built-in comments"
    );

    // Partial non-segment suffix must not match (`arker` != `p/marker`).
    let partial = check.check(request_for_rules(Fixing::Report, &["arker"]));
    assert!(
        matches!(partial, Err(CheckError::UnknownRule { ref rule }) if rule == "arker"),
        "partial non-segment suffix must fail with UnknownRule, got {partial:?}"
    );
    // One valid rule plus one typo must fail naming the typo.
    let mixed = check.check(request_for_rules(Fixing::Report, &["marker", "typo-rule"]));
    assert!(
        matches!(mixed, Err(CheckError::UnknownRule { ref rule }) if rule == "typo-rule"),
        "mixed valid+typo must fail naming the typo, got {mixed:?}"
    );
    Ok(String::new())
}

/// `--rule` naming a rule not configured in the workspace returns `CheckError::UnknownRule`.
fn unknown_rule() -> Result<Value, Failure> {
    let store = StoreFake::default();
    let check = use_case(repository(), analysis(), &store)?;
    let _refused = check.check(request_for_rules(Fixing::Fix, &["no-such-rule"]))?;
    Ok("an unknown rule unexpectedly succeeded".to_owned())
}

/// Cold or edited `--rule` checks must never write partial findings to `check.store`.
fn rule_filter_does_not_pollute() -> Result<Value, Failure> {
    let store = StoreFake::default();
    let files = repository();
    let check = use_case(files.clone(), analysis(), &store)?;

    // Cold filtered run: must not save into `check.store`.
    let filtered = check.check(request_for_rules(Fixing::Fix, &["marker"]))?;
    assert_eq!(finding_rules(&filtered.report), vec!["p/marker"]);
    assert_eq!(
        kept(&store),
        0,
        "a filtered cold run must never persist partial findings into check.store"
    );

    // Subsequent full check still reports all findings and persists the complete snapshot.
    let full = check.check(request(Fixing::Report))?;
    assert_eq!(finding_rules(&full.report).join(" "), FOUND);
    assert_eq!(kept(&store), 1);

    // Editing a file and running a filtered check must still not overwrite `check.store`.
    if let Ok(mut texts) = files.files.lock() {
        drop(texts.insert(
            tastemaker_values::domain::paths::types::RepoPath("src/a/errors.txt".into()),
            tastemaker_values::domain::files::types::FileText("MARKER\nerrors\n// edit\n".into()),
        ));
    }
    let edited_filtered = check.check(request_for_rules(Fixing::Report, &["marker"]))?;
    assert_eq!(finding_rules(&edited_filtered.report), vec!["p/marker"]);
    assert_eq!(
        kept(&store),
        1,
        "a filtered cache-miss after edit must not overwrite check.store"
    );

    // Full check after the filtered miss still sees all findings for the edited tree.
    let after_full = check.check(request(Fixing::Report))?;
    assert_eq!(finding_rules(&after_full.report).join(" "), FOUND);
    assert_eq!(kept(&store), 2);
    Ok(String::new())
}

/// Warm `check.store` answers `--rule` queries directly from cache without running analysis,
/// filters both findings and suppressions, and still rejects unknown rules.
fn rule_filter_warm_cache() -> Result<Value, Failure> {
    let store = StoreFake::default();
    let files = repository();
    let warm = use_case(files.clone(), analysis(), &store)?;
    let _seeded = warm.check(request(Fixing::Fix))?;
    assert_eq!(kept(&store), 1);

    let failing = AnalysisFake {
        fails: true,
        ..AnalysisFake::default()
    };
    let cached = use_case(files.clone(), failing, &store)?;

    // Exact full ID, leaf name, structural check, and repeatable flags all hit warm cache.
    for (filters, expected) in [
        (&["p/marker"][..], &["p/marker"][..]),
        (&["marker"], &["p/marker"]),
        (&["part#closed"], &["p/part#closed", "p/part#closed"]),
        (&["errors#count"], &["p/part/errors#count"]),
        (
            &["marker", "errors#count"],
            &["p/marker", "p/part/errors#count"],
        ),
    ] {
        let cold_store = StoreFake::default();
        let cold = use_case(files.clone(), analysis(), &cold_store)?
            .check(request_for_rules(Fixing::Report, filters))?;
        let hit = cached.check(request_for_rules(Fixing::Report, filters))?;
        assert_eq!(hit.report, cold.report);
        assert_eq!(finding_rules(&hit.report), expected);
        assert!(hit.report.sourced.is_empty());
    }

    // Unknown rule against warm cache must still return `CheckError::UnknownRule` without linting.
    let unknown = cached.check(request_for_rules(Fixing::Report, &["no-such-rule"]));
    assert!(
        matches!(unknown, Err(CheckError::UnknownRule { ref rule }) if rule == "no-such-rule"),
        "unknown rule on warm cache must return UnknownRule, got {unknown:?}"
    );
    Ok(String::new())
}

/// Byte span of `needle` inside `haystack`, formatted as `start..end`.
fn span_of(haystack: &str, needle: &str) -> String {
    let start = haystack
        .find(needle)
        .unwrap_or_else(|| panic!("fixture text must contain `{needle}`"));
    format!("{start}..{}", start + needle.len())
}

/// Proves cold `--rule` checks match both full-run-filtered-afterwards and warm-cache hits
/// identically across query-rule suppressions, structural checks, `tastemaker#ignore`, and `tastemaker#delete`.
fn rule_filter_suppressions() -> Result<Value, Failure> {
    let errors_text = concat!(
        "MARKER\n",
        "MARKER_SUP # tastemaker-ignore[p/marker]: accepted marker\n",
        "SECOND_SUP # tastemaker-ignore[p/second]: accepted second\n",
        "stale # tastemaker-ignore[p/marker]: nothing here\n",
        "# tastemaker-delete: remove placeholder\n",
        "errors\n",
    );
    let stray_text = "# tastemaker-ignore[p/part#closed]: structural note\nstray\n";
    let make_repo = || {
        RepositoryFake::of(&[
            ("tastemaker.toml", TWO_RULES_WORKSPACE),
            ("src/a/errors.txt", errors_text),
            ("src/a/stray.txt", stray_text),
            ("src/b/notes.txt", "b\n"),
        ])
    };
    let make_analysis = || {
        let mut fake = AnalysisFake::default();
        fake.invalid.push("MARKER".into());
        drop(fake.rows.insert(
            "\" MARKER\"".into(),
            vec![
                (
                    "src/a/errors.txt".into(),
                    span_of(errors_text, "MARKER").into(),
                ),
                (
                    "src/a/errors.txt".into(),
                    span_of(errors_text, "MARKER_SUP").into(),
                ),
            ],
        ));
        drop(fake.rows.insert(
            "\" MARKER_TWO\"".into(),
            vec![(
                "src/a/errors.txt".into(),
                span_of(errors_text, "SECOND_SUP").into(),
            )],
        ));
        let comment_row = |haystack: &str, comment: &str| {
            let body = comment.strip_prefix('#').unwrap_or(comment);
            format!("{},false,{body}", span_of(haystack, comment))
        };
        drop(fake.rows.insert(
            "key(\"span\", \"doc\", \"text\")".into(),
            vec![
                    (
                        "src/a/errors.txt".into(),
                        comment_row(
                            errors_text,
                            "# tastemaker-ignore[p/marker]: accepted marker",
                        )
                        .into(),
                    ),
                    (
                        "src/a/errors.txt".into(),
                        comment_row(
                            errors_text,
                            "# tastemaker-ignore[p/second]: accepted second",
                        )
                        .into(),
                    ),
                    (
                        "src/a/errors.txt".into(),
                        comment_row(errors_text, "# tastemaker-ignore[p/marker]: nothing here")
                            .into(),
                    ),
                    (
                        "src/a/errors.txt".into(),
                        comment_row(errors_text, "# tastemaker-delete: remove placeholder").into(),
                    ),
                    (
                        "src/a/stray.txt".into(),
                        comment_row(
                            stray_text,
                            "# tastemaker-ignore[p/part#closed]: structural note",
                        )
                        .into(),
                    ),
                ],
        ));
        fake
    };

    // 1. Seed a full run (also warming `warm_store` and writing `tastemaker.lock`).
    let warm_store = StoreFake::default();
    let warm_repo = make_repo();
    let full = use_case_of(
        two_rules_package,
        two_rules_repository,
        warm_repo.clone(),
        make_analysis(),
        &warm_store,
    )?
    .check(request(Fixing::Fix))?
    .report;
    let failing = AnalysisFake {
        fails: true,
        ..AnalysisFake::default()
    };
    let warm_cached = use_case_of(
        two_rules_package,
        two_rules_repository,
        warm_repo.clone(),
        failing,
        &warm_store,
    )?;

    // 2. Compare cold filtered run, warm-cache filtered run, and full-run-filtered-afterwards.
    for (filters, expected_findings, expected_suppressed) in [
        (&["p/marker"][..], 1_usize, 1_usize),
        (&["p/second"], 0, 1),
        (&["part#closed"], 2, 0),
        (&["errors#count"], 1, 0),
        (&["tastemaker#ignore"], 2, 0),
        (&["tastemaker#delete"], 1, 0),
    ] {
        let cold_store = StoreFake::default();
        let seen = Arc::new(std::sync::Mutex::new(Vec::new()));
        let recording = RecordingAnalysis {
            engine: make_analysis(),
            seen: Arc::clone(&seen),
        };
        let cold = use_case_of(
            two_rules_package,
            two_rules_repository,
            warm_repo.clone(),
            recording,
            &cold_store,
        )?
        .check(request_for_rules(Fixing::Report, filters))?
        .report;
        let warm_hit = warm_cached
            .check(request_for_rules(Fixing::Report, filters))?
            .report;
        let rule_filters = filters
            .iter()
            .map(|rule| RuleFilter((*rule).into()))
            .collect::<Vec<_>>();
        let expected = super::service::filtered_rules(full.clone(), &rule_filters);
        assert_eq!(
            cold, expected,
            "cold --rule {filters:?} must match filtered full run"
        );
        assert_eq!(
            warm_hit, expected,
            "warm --rule {filters:?} must match filtered full run"
        );
        assert_eq!(
            cold.findings.len(),
            expected_findings,
            "standing count for {filters:?}"
        );
        assert_eq!(
            cold.suppressed.len(),
            expected_suppressed,
            "suppressed count for {filters:?}"
        );
        // Verify `tastemaker#ignore` kept the full plan, while `tastemaker#delete` pruned query rules.
        let passed = seen
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .clone();
        assert_eq!(passed.len(), 1);
        assert!(passed[0].iter().any(|id| id == "tastemaker-comments"));
        if filters == ["tastemaker#ignore"] {
            assert!(passed[0].iter().any(|id| id == "p/marker"));
            assert!(passed[0].iter().any(|id| id == "p/second"));
        } else if filters == ["tastemaker#delete"] {
            assert!(!passed[0].iter().any(|id| id == "p/marker"));
            assert!(!passed[0].iter().any(|id| id == "p/second"));
        }
    }
    Ok(String::new())
}
