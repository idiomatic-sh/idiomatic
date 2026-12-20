// ignore: idiomatic.arch/file-length - the report operation is exercised with the same injected port harness across template mismatches, imports, suppressions, fingerprints and late source failures; keeping the case setup and observations together makes substitutions auditable.
//! What the `reporting` service makes of the lint call's answer, on values alone.

use std::collections::BTreeSet;
use std::sync::Arc;

use super::types::SourceFiles;
use crate::cases::{Case, CaseName, Expect, Word, run};
use crate::domain::reporting::service::fingerprinted;
use crate::domain::reporting::types::{Candidate, Reported, Reuse, Standing};
use crate::outbound::matching::interface::MatchingPort as _;
use tastemaker_values::domain::applications::types::Plan;
use tastemaker_values::domain::findings::service::{error, whole_identity};
use tastemaker_values::domain::findings::types::{Fingerprint, Identifying, Reason};
use tastemaker_values::domain::governance::types::Answers;
use tastemaker_values::domain::paths::types::RepoPath;
use tastemaker_values::domain::selectors::types::{PathSet, PatternFailure, SetGlob};

/// The matching adapter's compile of a set of globs, as the service is handed it.
fn sets(globs: &[SetGlob]) -> Result<Arc<dyn PathSet>, PatternFailure> {
    crate::outbound::matching::factory::globset().compile_set(globs)
}

/// `report` with the chain of what files had before their ignores hashed by the length of its parts: findings that differ in
/// length differ in the chain.
fn report<E>(
    reported: Reported<'_>,
    read: &impl Fn(&[RepoPath]) -> Result<SourceFiles, E>,
    sets: &dyn tastemaker_values::domain::selectors::types::SetCompiler,
    fingerprint: &dyn Fn(&Identifying) -> Fingerprint,
) -> Result<tastemaker_values::domain::findings::types::Report, E> {
    super::service::report(reported, read, sets, fingerprint, &|identity| {
        Fingerprint(
            u64::try_from(identity.parts.0[0].len() * 31 + identity.parts.0[1].len()).unwrap_or(0),
        )
    })
}

/// What a row of the cases does.
#[derive(Clone, Copy)]
enum Scenario {
    /// A finding made before the lint call, with no answer: it stands, fingerprinted, and `ignore` is evaluated.
    Stands,
    /// The same, with the report limited to a directory it is not in.
    Outside,
    /// One finding an ignore accepts and one that stands.
    Accepted,
}

type Input = Scenario;
/// What the report holds, written out.
type Value = String;
type Failure = ();

const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("a_finding_made_before_the_call_stands_fingerprinted"),
        word: Word::Succeeds,
        input: || Scenario::Stands,
        expect: Expect::Value(String::new()),
    },
    Case {
        name: CaseName("a_finding_outside_within_is_left_out"),
        word: Word::Succeeds,
        input: || Scenario::Outside,
        expect: Expect::Value(String::new()),
    },
    Case {
        name: CaseName("an_accepted_finding_is_suppressed_with_its_reason"),
        word: Word::Succeeds,
        input: || Scenario::Accepted,
        expect: Expect::Value(String::new()),
    },
];

fn seven(_: &Identifying) -> Fingerprint {
    Fingerprint(7)
}

/// What the scenario gave, and what it should give.
fn said(scenario: Scenario) -> (String, &'static str) {
    let plan = Plan::default();
    let finding = error(
        tastemaker_values::domain::findings::service::check_id("p/r", "count"),
        RepoPath("src/lib.txt".into()),
        "wrong",
    );
    let within = match scenario {
        Scenario::Outside => vec![RepoPath("docs".into())],
        Scenario::Stands | Scenario::Accepted => Vec::new(),
    };
    match scenario {
        Scenario::Stands | Scenario::Outside => {
            let made = report(
                Reported {
                    reuse: &Reuse::default(),
                    plan: &plan,
                    answers: Answers::default(),
                    findings: vec![finding],
                    within: &within,
                },
                &|_| Ok::<_, std::convert::Infallible>(SourceFiles::default()),
                &sets,
                &seven,
            );
            let made = made.unwrap_or_else(|error| panic!("report failed: {error}"));
            let findings = made
                .findings
                .iter()
                .map(|each| {
                    format!(
                        "{}@{}#{}",
                        tastemaker_values::domain::findings::service::printed(&each.rule).0,
                        each.path.0,
                        each.fingerprint.0
                    )
                })
                .collect::<Vec<_>>()
                .join(",");
            let evaluated = made
                .evaluated
                .iter()
                .map(|rule| tastemaker_values::domain::findings::service::printed(rule).0)
                .collect::<Vec<_>>()
                .join(",");
            (
                format!("{findings}|{evaluated}"),
                match scenario {
                    Scenario::Outside => "|tastemaker#delete,tastemaker#ignore",
                    Scenario::Stands | Scenario::Accepted => {
                        "p/r#count@src/lib.txt#7|tastemaker#delete,tastemaker#ignore"
                    }
                },
            )
        }
        Scenario::Accepted => accepted(finding),
    }
}

/// Observe both accepted and standing findings from the same suppression decision.
fn accepted(
    finding: tastemaker_values::domain::findings::types::Finding,
) -> (String, &'static str) {
    source_lines_survive_settlement();
    let other = error(
        tastemaker_values::domain::findings::service::check_id("p/s", "count"),
        RepoPath("src/lib.txt".into()),
        "also wrong",
    );
    let identified = vec![whole_identity(&finding), whole_identity(&other)];
    let made = fingerprinted(
        vec![
            Candidate {
                finding,
                line: tastemaker_values::domain::findings::types::FirstLine::default(),
                acceptance: Standing::Accepted(Reason("why".into())),
            },
            Candidate {
                finding: other,
                line: tastemaker_values::domain::findings::types::FirstLine::default(),
                acceptance: Standing::Stands,
            },
        ],
        identified,
        &seven,
    );
    (
        format!(
            "{}:{}|{}",
            made.accepted
                .iter()
                .map(
                    |each| tastemaker_values::domain::findings::service::printed(
                        &each.finding.rule
                    )
                    .0
                )
                .collect::<Vec<_>>()
                .join(","),
            made.accepted
                .iter()
                .map(|each| &*each.reason.0)
                .collect::<Vec<_>>()
                .join(","),
            made.standing
                .iter()
                .map(|each| tastemaker_values::domain::findings::service::printed(&each.rule).0)
                .collect::<Vec<_>>()
                .join(","),
        ),
        "p/r#count:why|p/s#count",
    )
}

/// The comment the shared `comment` relation gives of `path`, answered to the comments rule `comments`: an ignore of
/// `p/r`, at the span of the whole comment.
fn ignoring_comment(
    comments: tastemaker_values::domain::applications::types::LintRuleId,
    path: &RepoPath,
) -> Answers {
    Answers {
        answers: vec![tastemaker_values::domain::applications::types::LintAnswer {
            rule: comments,
            path: path.clone(),
            cells: vec![
                cell(
                    "span",
                    tastemaker_values::domain::applications::types::CellValue::Span(
                        tastemaker_values::domain::comments::types::ByteSpan {
                            start: tastemaker_values::domain::findings::types::ByteOffset(10),
                            end: tastemaker_values::domain::findings::types::ByteOffset(47),
                        },
                    ),
                ),
                cell("doc", text_cell("false")),
                cell("text", text_cell(" tastemaker-ignore[p/r]: valid value")),
            ],
        }],
        ..Answers::default()
    }
}

/// Suppression and first-line identity share source text without changing global order.
fn source_lines_survive_settlement() {
    use tastemaker_values::domain::files::types::FileText;
    use tastemaker_values::domain::findings::types::{Column, Line, Place, Region, RuleId};
    let rule = RuleId("p/r".into());
    let path = RepoPath("a.toml".into());
    let other = RepoPath("z.toml".into());
    let unplanned = RepoPath("outside.toml".into());
    let finding_at = |located: &RepoPath, line| {
        let mut finding = error(
            tastemaker_values::domain::findings::service::of_rule(rule.clone()),
            located.clone(),
            "wrong",
        );
        finding.place = Place::At(Region {
            start_line: Line(line),
            start_column: Column(1),
            end_line: Line(line),
            end_column: Column(10),
        });
        finding
    };
    let comments = tastemaker_values::domain::applications::types::LintRuleId(
        tastemaker_values::domain::applications::constants::COMMENTS.into(),
    );
    let mut plan = Plan {
        known: BTreeSet::from([rule.clone()]),
        files: vec![path.clone(), other.clone()],
        ..Plan::default()
    };
    drop(plan.purposes.insert(
        comments.clone(),
        tastemaker_values::domain::applications::types::Purpose::Comments,
    ));
    let answers = ignoring_comment(comments, &path);
    let made = report(
        Reported {
            reuse: &Reuse::default(),
            plan: &plan,
            answers,
            findings: vec![
                finding_at(&unplanned, 1),
                finding_at(&other, 1),
                finding_at(&path, 2),
                finding_at(&path, 1),
            ],
            within: &[],
        },
        &|_| {
            Ok::<_, std::convert::Infallible>(SourceFiles(
                [
                    (
                        unplanned.clone(),
                        "outside = 4 # tastemaker-ignore[p/r]: not in plan\n",
                    ),
                    (
                        path.clone(),
                        "first = 1 # tastemaker-ignore[p/r]: valid value\nsecond = 2\n",
                    ),
                    (other.clone(), "last = 3\n"),
                ]
                .into_iter()
                .map(|(at, text)| (at, super::service::source(FileText(text.into()))))
                .collect(),
            ))
        },
        &sets,
        &|identity| match &*identity.parts.0[2] {
            "first = 1 # tastemaker-ignore[p/r]: valid value" => Fingerprint(11),
            "second = 2" => Fingerprint(22),
            "last = 3" => Fingerprint(33),
            "outside = 4 # tastemaker-ignore[p/r]: not in plan" => Fingerprint(44),
            text => panic!("unexpected source identity: {text}"),
        },
    )
    .unwrap_or_else(|error| panic!("report failed: {error}"));
    assert_eq!(made.suppressed.len(), 1);
    assert_eq!(made.suppressed[0].finding.fingerprint, Fingerprint(11));
    assert_eq!(made.suppressed[0].reason, Reason("valid value".into()));
    assert_eq!(
        made.findings
            .iter()
            .map(|finding| (&finding.path, finding.fingerprint))
            .collect::<Vec<_>>(),
        vec![
            (&path, Fingerprint(22)),
            (&unplanned, Fingerprint(44)),
            (&other, Fingerprint(33))
        ],
        "cross-file order and standing identities survive per-file settlement"
    );
}

/// What the report said for `scenario`: nothing when it said what the row wants, else what it said.
fn subject(scenario: Input) -> Value {
    let (said, wanted) = said(scenario);
    if said == wanted { String::new() } else { said }
}

#[test]
fn succeeds() {
    name_only_import_is_found_at_its_target();
    a_file_that_has_what_it_had_is_not_read_again();
    an_allow_pattern_that_does_not_compile_is_refused();
    injected_sources_change_identity();
    contract_dependencies();
    unreadable_contract_target_reports_unknown();
    run(CASES, Word::Succeeds, |scenario| {
        Ok::<_, Failure>(subject(scenario))
    });
}

/// A file whose comment holds an ignore of a finding it has is read, and its report says what it had before the ignore. A report told
/// that the file has that still, with the findings it came to, does not read it, and says the same; a file that has more is read.
fn a_file_that_has_what_it_had_is_not_read_again() {
    use tastemaker_values::domain::files::types::FileText;
    use tastemaker_values::domain::findings::types::{Column, Line, Place, Region, RuleId};
    let rule = RuleId("p/r".into());
    let path = RepoPath("a.toml".into());
    let comments = tastemaker_values::domain::applications::types::LintRuleId(
        tastemaker_values::domain::applications::constants::COMMENTS.into(),
    );
    let mut plan = Plan {
        known: BTreeSet::from([rule.clone()]),
        files: vec![path.clone()],
        ..Plan::default()
    };
    drop(plan.purposes.insert(
        comments.clone(),
        tastemaker_values::domain::applications::types::Purpose::Comments,
    ));
    let finding_at = |line| {
        let mut finding = error(
            tastemaker_values::domain::findings::service::of_rule(rule.clone()),
            path.clone(),
            "wrong",
        );
        finding.place = Place::At(Region {
            start_line: Line(line),
            start_column: Column(1),
            end_line: Line(line),
            end_column: Column(10),
        });
        finding
    };
    let reads = std::cell::RefCell::new(Vec::new());
    let report_with =
        |reuse: &Reuse, findings: Vec<tastemaker_values::domain::findings::types::Finding>| {
            reads.borrow_mut().clear();
            report(
                Reported {
                    plan: &plan,
                    answers: ignoring_comment(comments.clone(), &path),
                    findings,
                    within: &[],
                    reuse,
                },
                &|wanted: &[RepoPath]| {
                    reads.borrow_mut().extend(wanted.iter().cloned());
                    Ok::<_, std::convert::Infallible>(SourceFiles(
                        wanted
                            .iter()
                            .map(|at| {
                                (
                                    at.clone(),
                                    super::service::source(FileText(
                                        "first = 1 # tastemaker-ignore[p/r]: valid value\nsecond = 2\n"
                                            .into(),
                                    )),
                                )
                            })
                            .collect(),
                    ))
                },
                &sets,
                &|identity| {
                    Fingerprint(u64::try_from(identity.parts.0[1].len()).unwrap_or(0) + 100)
                },
            )
            .unwrap_or_else(|error| panic!("report failed: {error}"))
        };
    let first = report_with(&Reuse::default(), vec![finding_at(1)]);
    assert_eq!(
        *reads.borrow(),
        vec![path.clone()],
        "a file with an ignore is read"
    );
    assert_eq!(first.suppressed.len(), 1, "its ignore accepts its finding");
    let had = Reuse {
        incoming: first.sourced.clone(),
        findings: first.findings.clone(),
        suppressed: first.suppressed.clone(),
    };
    let again = report_with(&had, vec![finding_at(1)]);
    assert!(
        reads.borrow().is_empty(),
        "a file that has what it had is not read again"
    );
    assert_eq!(
        again.suppressed, first.suppressed,
        "and its findings are those kept"
    );
    assert_eq!(again.sourced, first.sourced, "and has what it had");
    let more = report_with(&had, vec![finding_at(1), finding_at(2)]);
    assert_eq!(*reads.borrow(), vec![path], "a file that has more is read");
    assert_eq!(more.findings.len(), 1, "and its new finding stands");
}

/// A name-only import, which has no dependency edge or comment row to request its source for it, is found at its target
/// and fingerprinted from its line.
fn name_only_import_is_found_at_its_target() {
    use crate::outbound::repository::interface::Repository as _;
    use tastemaker_values::domain::applications::types::{LintAnswer, LintRuleId, Purpose};
    use tastemaker_values::domain::entries::types::{EntryIdentity, ImportDefault};
    use tastemaker_values::domain::files::types::FileText;
    use tastemaker_values::domain::findings::types::{Column, Line, Place, Region};
    use tastemaker_values::domain::imports::types::{
        EntryImports, InstanceName, Member, Relation, ScopeImports,
    };
    let repository = crate::outbound::repository::fixtures::fake::RepositoryFake::default();
    let path = RepoPath("src/only.txt".into());
    let text = FileText("use serde::Serialize;\n".into());
    let written = repository.write(&path, &text);
    assert_eq!(written.and_then(|()| repository.read(&path)), Ok(text));
    let rule = LintRuleId("imports".into());
    let mut plan = Plan::default();
    drop(
        plan.purposes
            .insert(rule.clone(), Purpose::Imports(Relation::Names)),
    );
    plan.imports.push(ScopeImports {
        checks: vec![EntryImports {
            identity: EntryIdentity("p/entry".into()),
            default: ImportDefault::Deny,
            allow: Vec::new(),
            members: vec![Member {
                instance: InstanceName("only".into()),
                files: BTreeSet::from([path.clone()]),
                extra: Vec::new(),
            }],
        }],
        ..ScopeImports::default()
    });
    let made = report(
        Reported {
            reuse: &Reuse::default(),
            plan: &plan,
            findings: Vec::new(),
            within: &[],
            answers: Answers {
                answers: vec![LintAnswer {
                    rule,
                    path,
                    cells: vec![
                        cell("target", text_cell("serde::Serialize")),
                        cell(
                            "span",
                            tastemaker_values::domain::applications::types::CellValue::Span(
                                tastemaker_values::domain::comments::types::ByteSpan {
                                    start: tastemaker_values::domain::findings::types::ByteOffset(
                                        4,
                                    ),
                                    end: tastemaker_values::domain::findings::types::ByteOffset(20),
                                },
                            ),
                        ),
                    ],
                }],
                ..Answers::default()
            },
        },
        &|paths| {
            Ok::<_, std::convert::Infallible>(SourceFiles(
                paths
                    .iter()
                    .filter_map(|listed| {
                        repository
                            .read(listed)
                            .ok()
                            .map(|loaded| (listed.clone(), super::service::source(loaded)))
                    })
                    .collect(),
            ))
        },
        &sets,
        &|identity| {
            assert_eq!(&*identity.parts.0[2], "use serde::Serialize;");
            Fingerprint(7)
        },
    );
    let made = made.unwrap_or_else(|error| panic!("report failed: {error}"));
    assert_eq!(made.findings.len(), 1);
    assert_eq!(
        made.findings[0].place,
        Place::At(Region {
            start_line: Line(1),
            start_column: Column(5),
            end_line: Line(1),
            end_column: Column(21)
        })
    );
    assert_eq!(made.findings[0].fingerprint, Fingerprint(7));
}

/// An `imports.allow` module pattern that does not compile is refused as a finding of its entry at the workspace's
/// `tastemaker.toml`, never read as a pattern that matches nothing.
fn an_allow_pattern_that_does_not_compile_is_refused() {
    use crate::outbound::repository::interface::Repository as _;
    use tastemaker_values::domain::applications::types::{LintAnswer, LintRuleId, Purpose};
    use tastemaker_values::domain::entries::types::{EntryIdentity, ImportDefault};
    use tastemaker_values::domain::files::types::FileText;
    use tastemaker_values::domain::imports::types::{
        EntryImports, InstanceName, Member, Relation, ScopeImports,
    };
    let repository = crate::outbound::repository::fixtures::fake::RepositoryFake::default();
    let path = RepoPath("src/only.txt".into());
    let text = FileText("use serde::Serialize;\n".into());
    let written = repository.write(&path, &text);
    assert_eq!(written.and_then(|()| repository.read(&path)), Ok(text));
    let rule = LintRuleId("imports".into());
    let mut plan = Plan::default();
    drop(
        plan.purposes
            .insert(rule.clone(), Purpose::Imports(Relation::Names)),
    );
    plan.imports.push(ScopeImports {
        checks: vec![EntryImports {
            identity: EntryIdentity("p/entry".into()),
            default: ImportDefault::Deny,
            allow: vec!["serde".into()],
            members: vec![Member {
                instance: InstanceName("only".into()),
                files: BTreeSet::from([path.clone()]),
                extra: Vec::new(),
            }],
        }],
        ..ScopeImports::default()
    });
    let made = report(
        Reported {
            reuse: &Reuse::default(),
            plan: &plan,
            findings: Vec::new(),
            within: &[],
            answers: Answers {
                answers: vec![LintAnswer {
                    rule,
                    path,
                    cells: vec![
                        cell("target", text_cell("serde::Serialize")),
                        cell(
                            "span",
                            tastemaker_values::domain::applications::types::CellValue::Span(
                                tastemaker_values::domain::comments::types::ByteSpan {
                                    start: tastemaker_values::domain::findings::types::ByteOffset(
                                        4,
                                    ),
                                    end: tastemaker_values::domain::findings::types::ByteOffset(20),
                                },
                            ),
                        ),
                    ],
                }],
                ..Answers::default()
            },
        },
        &|paths| {
            Ok::<_, std::convert::Infallible>(SourceFiles(
                paths
                    .iter()
                    .filter_map(|listed| {
                        repository
                            .read(listed)
                            .ok()
                            .map(|loaded| (listed.clone(), super::service::source(loaded)))
                    })
                    .collect(),
            ))
        },
        // A module pattern is names and `*` and always compiles with the real matching port, so a compiler that refuses
        // every set stands for one that does not.
        &tastemaker_values::domain::selectors::fixtures::refusing_sets,
        &|_| Fingerprint(7),
    );
    let made = made.unwrap_or_else(|error| panic!("report failed: {error}"));
    assert!(
        made.findings.iter().any(
            |finding| &*tastemaker_values::domain::findings::service::printed(&finding.rule).0
                == "p/entry#imports"
                && &*finding.path.0 == "tastemaker.toml"
                && finding.message.0.contains("is no module pattern")
        ),
        "the pattern that does not compile is a finding: {:?}",
        made.findings
    );
}

fn injected() -> super::service::ReportingService {
    super::service::ReportingService::new(
        Arc::new(crate::outbound::scheduler::fixtures::fake::SchedulerFake),
        Arc::new(crate::outbound::matching::factory::globset()),
        Arc::new(crate::outbound::digest::fixtures::fake::DigestFake),
    )
}

fn injected_sources_change_identity() {
    use tastemaker_values::domain::findings::types::{Column, Line, Place, Region};
    let path = RepoPath("source.toml".into());
    let plan = Plan {
        files: vec![path.clone()],
        ..Plan::default()
    };
    let identity = |text| {
        let repository = Arc::new(
            crate::outbound::repository::fixtures::fake::RepositoryFake::of(&[(
                "source.toml",
                text,
            )]),
        );
        let service = injected();
        let mut finding = error(
            tastemaker_values::domain::findings::service::of_rule(
                tastemaker_values::domain::findings::types::RuleId("test".into()),
            ),
            path.clone(),
            "finding",
        );
        finding.place = Place::At(Region {
            start_line: Line(1),
            end_line: Line(1),
            start_column: Column(1),
            end_column: Column(2),
        });
        let report = service
            .prepare(
                &*repository,
                Reported {
                    reuse: &Reuse::default(),
                    plan: &plan,
                    answers: Answers::default(),
                    findings: vec![finding],
                    within: &[],
                },
            )
            .unwrap_or_else(|error| panic!("prepare: {error}"));
        report.findings[0].fingerprint
    };
    assert_ne!(identity("a=1"), identity("long_name=42"));
}

/// A target's own digest can be stable while its rendering or incoming rule answers change.
fn contract_dependencies() {
    use tastemaker_values::domain::contracts::types::{
        Contract, RenderedContent, TemplateIdentity,
    };
    use tastemaker_values::domain::definitions::types::Exactness;
    use tastemaker_values::domain::files::types::FileText;
    let target = RepoPath("demo/file.txt".into());
    let plan = |text: &str| Plan {
        contracts: vec![Contract {
            target: target.clone(),
            rendered: RepoPath("rendered/demo/file.txt".into()),
            text: RenderedContent(text.into()),
            identity: TemplateIdentity("demo".into()),
            exact: Exactness::Verbatim,
        }],
        ..Plan::default()
    };
    let check = |current: &Plan, reuse: &Reuse, read: bool| {
        report(
            Reported {
                plan: current,
                answers: Answers::default(),
                findings: Vec::new(),
                within: &[],
                reuse,
            },
            &|wanted| {
                assert_eq!(
                    wanted,
                    if read {
                        std::slice::from_ref(&target)
                    } else {
                        &[]
                    }
                );
                Ok::<_, std::convert::Infallible>(SourceFiles(
                    wanted
                        .iter()
                        .map(|path| {
                            (
                                path.clone(),
                                super::service::source(FileText("actual\n".into())),
                            )
                        })
                        .collect(),
                ))
            },
            &sets,
            &|_| Fingerprint(1),
        )
        .unwrap_or_else(|error| panic!("report: {error}"))
    };
    let first = check(&plan("expected\n"), &Reuse::default(), true);
    assert_eq!(first.findings.len(), 1);
    let reuse = Reuse {
        incoming: first.sourced.clone(),
        findings: first.findings.clone(),
        suppressed: first.suppressed.clone(),
    };
    assert_eq!(check(&plan("expected\n"), &reuse, false), first);
    let corrected = check(&plan("actual\n"), &reuse, true);
    assert_eq!(corrected.findings, Vec::new());
    assert_eq!(corrected, check(&plan("actual\n"), &Reuse::default(), true));
    assert_eq!(check(&Plan::default(), &reuse, false).findings, Vec::new());
}

/// Application-level `mismatches` reports `#unknown` when `read` returns `None`, never substituting empty text.
fn unreadable_contract_target_reports_unknown() {
    use std::collections::BTreeMap;
    use tastemaker_values::domain::applications::types::Compared;
    use tastemaker_values::domain::contracts::types::{
        Contract, RenderedContent, TemplateIdentity,
    };
    use tastemaker_values::domain::definitions::types::Exactness;
    let plan = Plan {
        contracts: vec![Contract {
            target: RepoPath("demo/file.txt".into()),
            rendered: RepoPath("rendered/demo/file.txt".into()),
            text: RenderedContent("expected\n".into()),
            identity: TemplateIdentity("demo".into()),
            exact: Exactness::Verbatim,
        }],
        ..Plan::default()
    };
    let data = BTreeMap::new();
    let none = BTreeSet::new();
    let findings = super::service::mismatches(
        &plan,
        Compared {
            data: &data,
            unread: &none,
            dropped: &none,
        },
        &|_| None,
    );
    assert_eq!(findings.len(), 1, "one #unknown finding");
    assert_eq!(
        &*tastemaker_values::domain::findings::service::printed(&findings[0].rule).0,
        "demo#unknown"
    );
    assert!(
        findings[0].message.0.contains("could not be read"),
        "expected unreadable reason, got: {}",
        findings[0].message.0
    );
}

/// A cell of a row the lint call answered.
fn cell(
    name: &str,
    value: tastemaker_values::domain::applications::types::CellValue,
) -> tastemaker_values::domain::applications::types::AnswerCell {
    tastemaker_values::domain::applications::types::AnswerCell {
        name: tastemaker_values::domain::definitions::types::ColumnName(name.into()),
        value,
    }
}

/// A cell's value that is text.
fn text_cell(value: &str) -> tastemaker_values::domain::applications::types::CellValue {
    tastemaker_values::domain::applications::types::CellValue::Text(
        tastemaker_values::domain::applications::types::CellText(value.into()),
    )
}
