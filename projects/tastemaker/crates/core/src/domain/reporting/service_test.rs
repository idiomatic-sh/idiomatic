//! Pure settlement preserves suppression identity and ordering; a placed manifest's variables are its own.
use std::collections::{BTreeMap, BTreeSet};

use super::service::{candidates, fingerprinted, mismatch};
use crate::cases::{Case, CaseName, Expect, Word, run};
use tastemaker_values::domain::applications::types::Compared;
use tastemaker_values::domain::contracts::types::{
    Contract, DataRow, RenderedContent, RowKey, RowNode, RowPlace, Syntax, SyntaxKind,
    TemplateIdentity, WrittenValue,
};
use tastemaker_values::domain::definitions::types::Exactness;
use tastemaker_values::domain::files::types::BorrowedText;
use tastemaker_values::domain::findings::service::{error, identified};
use tastemaker_values::domain::findings::types::{
    Fingerprint, PreparedIdentity, Reason, Suppression,
};
use tastemaker_values::domain::paths::types::RepoPath;

/// What a row asks.
#[derive(Clone, Copy, Debug)]
enum Question {
    /// What a settlement of one standing and one suppressed finding keeps.
    Settled,
    /// How many findings an exact template's file that adds a value to its `variables` has, as a manifest and not.
    Variables,
    /// A verbatim contract whose target file could not be read emits `#unknown` instead of a false `#template` mismatch.
    UnreadableVerbatim,
    /// A document contract whose target file could not be read emits `#unknown` instead of a false `#template` mismatch.
    UnreadableDocument,
    /// A non-verbatim unanswered contract whose target file could not be read emits `#unknown` with unreadable reason.
    UnreadableNonVerbatim,
    /// A verbatim contract with matching data rows whose target file could not be read emits `#unknown`.
    UnreadableVerbatimWithRows,
    /// A dropped contract with absent text preserves the `Dropped` reason.
    DroppedPrecedence,
}

type Input = Question;
/// What the row said.
#[derive(Debug, PartialEq, Eq)]
enum Answer {
    /// The standing and accepted findings, and the accepted one's fingerprint.
    Settled(usize, usize, Fingerprint),
    /// The findings of a `tastemaker.toml` and of another file.
    Reported(usize, usize),
    /// Whether the unreadable contract emitted `#unknown` with the expected message.
    Unreadable(bool),
}
type Value = Answer;
type Failure = ();
const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("suppressed_and_standing_findings_keep_their_identities"),
        word: Word::Succeeds,
        input: || Question::Settled,
        expect: Expect::Value(Answer::Settled(1, 1, Fingerprint(7))),
    },
    Case {
        name: CaseName("a_manifest_adds_values_to_its_variables_and_another_file_may_not"),
        word: Word::Succeeds,
        input: || Question::Variables,
        expect: Expect::Value(Answer::Reported(0, 1)),
    },
    Case {
        name: CaseName("an_unreadable_verbatim_contract_reports_unknown_not_departure"),
        word: Word::Succeeds,
        input: || Question::UnreadableVerbatim,
        expect: Expect::Value(Answer::Unreadable(true)),
    },
    Case {
        name: CaseName("an_unreadable_document_contract_reports_unknown_not_mismatch"),
        word: Word::Succeeds,
        input: || Question::UnreadableDocument,
        expect: Expect::Value(Answer::Unreadable(true)),
    },
    Case {
        name: CaseName("an_unreadable_non_verbatim_contract_reports_unreadable_unknown"),
        word: Word::Succeeds,
        input: || Question::UnreadableNonVerbatim,
        expect: Expect::Value(Answer::Unreadable(true)),
    },
    Case {
        name: CaseName("an_unreadable_verbatim_contract_with_matching_rows_reports_unknown"),
        word: Word::Succeeds,
        input: || Question::UnreadableVerbatimWithRows,
        expect: Expect::Value(Answer::Unreadable(true)),
    },
    Case {
        name: CaseName("a_dropped_contract_with_absent_text_keeps_the_dropped_reason"),
        word: Word::Succeeds,
        input: || Question::DroppedPrecedence,
        expect: Expect::Value(Answer::Unreadable(true)),
    },
];

/// The rows of `variables = { libraries = [...] }` with `libraries`, as a data language gives them.
fn variables(libraries: &[&str]) -> Vec<DataRow> {
    let row = |syntax, (id, owner): (&str, &str), (key, kind, text): (&str, &str, &str)| DataRow {
        syntax,
        id: RowNode(id.into()),
        owner: RowNode(owner.into()),
        key: RowKey(key.into()),
        kind: SyntaxKind(kind.into()),
        text: WrittenValue(text.into()),
        span: RowPlace::Unplaced,
    };
    let mut rows = vec![
        row(Syntax::Entries, ("#v", "#0"), ("variables", "mapping", "")),
        row(Syntax::Mappings, ("#vm", "#v"), ("0", "standard", "")),
        row(
            Syntax::Entries,
            ("#vl", "#vm"),
            ("libraries", "sequence", ""),
        ),
    ];
    for (place, library) in libraries.iter().enumerate() {
        rows.push(row(
            Syntax::Elements,
            (&format!("#vl{place}"), "#vl"),
            (&place.to_string(), "string", &format!("\"{library}\"")),
        ));
    }
    rows
}

/// The findings of an exact template's file at `target` that adds a library to its template's.
fn reported(target: &str) -> usize {
    let rendered = RepoPath(format!("rendered/{target}").into());
    let target = RepoPath(target.into());
    let data = BTreeMap::from([
        (rendered.clone(), variables(&["a"])),
        (target.clone(), variables(&["a", "b"])),
    ]);
    let none = BTreeSet::new();
    let contract = Contract {
        target,
        rendered,
        text: RenderedContent("".into()),
        identity: TemplateIdentity("demo".into()),
        exact: Exactness::Exact,
    };
    let compared = Compared {
        data: &data,
        unread: &none,
        dropped: &none,
    };
    mismatch(&contract, &compared, Some(BorrowedText(""))).len()
}

fn is_unknown_with(
    findings: &[tastemaker_values::domain::findings::types::Finding],
    suffix: &str,
) -> bool {
    findings.len() == 1
        && &*tastemaker_values::domain::findings::service::printed(&findings[0].rule).0
            == "demo#unknown"
        && findings[0].message.0.ends_with(suffix)
}

fn unreadable_case(question: Question) -> Answer {
    let target = RepoPath("demo/file.txt".into());
    let rendered = RepoPath("rendered/demo/file.txt".into());
    let none = BTreeSet::new();
    match question {
        Question::UnreadableVerbatim => {
            let data = BTreeMap::new();
            let contract = Contract {
                target,
                rendered,
                text: RenderedContent("expected line\n".into()),
                identity: TemplateIdentity("demo".into()),
                exact: Exactness::Verbatim,
            };
            let compared = Compared {
                data: &data,
                unread: &none,
                dropped: &none,
            };
            Answer::Unreadable(is_unknown_with(
                &mismatch(&contract, &compared, None),
                ": the file could not be read",
            ))
        }
        Question::UnreadableDocument => {
            let prose = vec![DataRow {
                syntax: Syntax::Prose,
                id: RowNode("#p".into()),
                owner: RowNode("#0".into()),
                key: RowKey("heading".into()),
                kind: SyntaxKind("heading".into()),
                text: WrittenValue("Title".into()),
                span: RowPlace::Unplaced,
            }];
            let data = BTreeMap::from([(rendered.clone(), prose.clone()), (target.clone(), prose)]);
            let contract = Contract {
                target,
                rendered,
                text: RenderedContent("# Title\n".into()),
                identity: TemplateIdentity("demo".into()),
                exact: Exactness::Exact,
            };
            let compared = Compared {
                data: &data,
                unread: &none,
                dropped: &none,
            };
            Answer::Unreadable(is_unknown_with(
                &mismatch(&contract, &compared, None),
                ": the file could not be read",
            ))
        }
        Question::UnreadableNonVerbatim => {
            let data = BTreeMap::new();
            let contract = Contract {
                target,
                rendered,
                text: RenderedContent("expected line\n".into()),
                identity: TemplateIdentity("demo".into()),
                exact: Exactness::Contains,
            };
            let compared = Compared {
                data: &data,
                unread: &none,
                dropped: &none,
            };
            Answer::Unreadable(is_unknown_with(
                &mismatch(&contract, &compared, None),
                ": the file could not be read",
            ))
        }
        Question::UnreadableVerbatimWithRows => {
            let rows = variables(&["a"]);
            let data = BTreeMap::from([(rendered.clone(), rows.clone()), (target.clone(), rows)]);
            let contract = Contract {
                target,
                rendered,
                text: RenderedContent("variables = { libraries = [\"a\"] }\n".into()),
                identity: TemplateIdentity("demo".into()),
                exact: Exactness::Verbatim,
            };
            let compared = Compared {
                data: &data,
                unread: &none,
                dropped: &none,
            };
            Answer::Unreadable(is_unknown_with(
                &mismatch(&contract, &compared, None),
                ": the file could not be read",
            ))
        }
        Question::DroppedPrecedence => {
            let data = BTreeMap::new();
            let dropped = BTreeSet::from([target.clone()]);
            let contract = Contract {
                target,
                rendered,
                text: RenderedContent("expected line\n".into()),
                identity: TemplateIdentity("demo".into()),
                exact: Exactness::Contains,
            };
            let compared = Compared {
                data: &data,
                unread: &none,
                dropped: &dropped,
            };
            Answer::Unreadable(is_unknown_with(
                &mismatch(&contract, &compared, None),
                ": a row the comparison reads came back without its node",
            ))
        }
        Question::Settled | Question::Variables => Answer::Unreadable(false),
    }
}

fn subject(question: Input) -> Value {
    match question {
        Question::Settled => settled(),
        Question::Variables => {
            Answer::Reported(reported("demo/tastemaker.toml"), reported("demo/own.toml"))
        }
        Question::UnreadableVerbatim
        | Question::UnreadableDocument
        | Question::UnreadableNonVerbatim
        | Question::UnreadableVerbatimWithRows
        | Question::DroppedPrecedence => unreadable_case(question),
    }
}

/// What settling one standing finding and one suppressed one keeps.
fn settled() -> Value {
    let first = error(
        tastemaker_values::domain::findings::service::of_rule(
            tastemaker_values::domain::findings::types::RuleId("r".into()),
        ),
        RepoPath("a.txt".into()),
        "first",
    );
    let second = error(
        tastemaker_values::domain::findings::service::of_rule(
            tastemaker_values::domain::findings::types::RuleId("s".into()),
        ),
        RepoPath("b.txt".into()),
        "second",
    );
    let all = candidates(
        vec![second],
        vec![Suppression {
            finding: first,
            reason: Reason("valid".into()),
        }],
    );
    let identities = identified(all.iter().map(|candidate| PreparedIdentity {
        finding: &candidate.finding,
        line: candidate.line.clone(),
    }));
    let result = fingerprinted(all, identities, &|_| Fingerprint(7));
    Answer::Settled(
        result.standing.len(),
        result.accepted.len(),
        result.accepted[0].finding.fingerprint,
    )
}
#[test]
fn succeeds() {
    run(CASES, Word::Succeeds, |input| Ok(subject(input)));
}
