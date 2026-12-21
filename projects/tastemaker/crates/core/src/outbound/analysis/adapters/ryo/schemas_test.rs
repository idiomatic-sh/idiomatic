//! What the ryo adapter's schemas bind a param to, and what they refuse of a rule.

use super::super::adapter::AnalysisRyoAdapter;
use super::{cell, parameter, placed, request, subject_path};
use crate::cases::{Case, CaseName, Expect, Selection, Word, run};
use crate::outbound::analysis::errors::AnalysisError;
use crate::outbound::analysis::interface::AnalysisPort as _;
use crate::outbound::analysis::types::{AnalysisRequest, Corpus, Hosted, Memory};
use tastemaker_values::domain::applications::types::PlannedRule;
use tastemaker_values::domain::applications::types::{GlobText, LintRuleId};
use tastemaker_values::domain::definitions::types::QueryText;
use tastemaker_values::domain::entries::types::Value as Param;
use tastemaker_values::domain::files::types::MachinePath;
use tastemaker_values::domain::scalars::types::{TextValue, ValueKey, WholeValue};

/// Which question is asked.
#[derive(Clone, Copy, Debug)]
enum Question {
    Numbers,
    Texts,
    Sets,
    Tables,
    BadGlob,
    RefusedQuery(&'static str),
    Cells,
    /// A node subject extracts its known file path while cell formatting keeps `path:id`.
    NodeSubject,
    /// The `spec` cell of a placed row, with a spec and without one.
    PlacedSpec,
}

/// The question a row asks.
type Input = Question;
/// What the param binds, as its debug text, when it is not the one the row expects; empty when it is.
type Value = String;
type Failure = AnalysisError;

const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("a_list_of_whole_numbers_binds_numbers"),
        word: Word::Succeeds,
        input: || Question::Numbers,
        expect: Expect::Value(String::new()),
    },
    Case {
        name: CaseName("a_list_of_text_binds_texts"),
        word: Word::Succeeds,
        input: || Question::Texts,
        expect: Expect::Value(String::new()),
    },
    Case {
        name: CaseName("a_list_of_lists_binds_sets_of_text_in_order"),
        word: Word::Succeeds,
        input: || Question::Sets,
        expect: Expect::Value(String::new()),
    },
    Case {
        name: CaseName("a_list_of_tables_binds_rows_of_text_by_key"),
        word: Word::Succeeds,
        input: || Question::Tables,
        expect: Expect::Value(String::new()),
    },
    Case {
        name: CaseName(
            "a_cell_is_read_by_the_kind_the_sdk_typed_it_and_a_string_that_looks_like_a_span_stays_text",
        ),
        word: Word::Succeeds,
        input: || Question::Cells,
        expect: Expect::Value(String::new()),
    },
    Case {
        name: CaseName(
            "a_node_subject_uses_its_known_file_path_while_a_node_cell_keeps_path_and_id",
        ),
        word: Word::Succeeds,
        input: || Question::NodeSubject,
        expect: Expect::Value(String::new()),
    },
    Case {
        name: CaseName(
            "a_placed_row_of_no_spec_crosses_as_an_empty_spec_cell_and_one_of_a_spec_as_its_name",
        ),
        word: Word::Succeeds,
        input: || Question::PlacedSpec,
        expect: Expect::Value(String::new()),
    },
    Case {
        name: CaseName("a_syntax_refusal_keeps_the_query_byte_offset"),
        word: Word::Refuses,
        input: || Question::RefusedQuery(r#"let p = select * from "file"; broken"#),
        expect: Expect::Refusal(|error| {
            refusal(
                error,
                "expected an `import`, `param`, `let`, `observe` or `emit` line at byte 30",
            )
        }),
    },
    Case {
        name: CaseName("an_unknown_relation_refusal_names_the_missing_relation"),
        word: Word::Refuses,
        input: || {
            Question::RefusedQuery(
                r#"let p = select * from "missing"; emit p subject "file" key("file");"#,
            )
        },
        expect: Expect::Refusal(|error| refusal(error, "no relation named `missing`")),
    },
    Case {
        name: CaseName("a_glob_that_does_not_compile_is_refused"),
        word: Word::Refuses,
        input: || Question::BadGlob,
        expect: Expect::Refusal(|error| {
            if matches!(error, AnalysisError::Rule { .. }) {
                Selection::Matches
            } else {
                Selection::Differs
            }
        }),
    },
];

fn refusal(error: &AnalysisError, expected: &str) -> Selection {
    match error {
        AnalysisError::Rule { rule, reason } if &*rule.0 == "rule-0" && reason == expected => {
            Selection::Matches
        }
        AnalysisError::Rule { .. } | AnalysisError::Engine { .. } => Selection::Differs,
    }
}

fn rule_request(text: &str, include: &str) -> AnalysisRequest {
    AnalysisRequest {
        root: MachinePath("/repo".into()),
        rules: vec![PlannedRule {
            id: LintRuleId("rule-0".into()),
            query: QueryText(text.into()),
            parameters: std::collections::BTreeMap::new(),
            include: vec![GlobText(include.into())],
            exclude: Vec::new(),
        }],
        placed: Vec::new(),
        corpus: Corpus::Given(Vec::new()),
        beside: Vec::new(),
        hosted: Hosted::Nothing,
    }
}

fn subject(question: Input) -> Result<Value, Failure> {
    let (said, expected) = match question {
        Question::Numbers => (
            format!(
                "{:?}",
                parameter(&Param::List(vec![Param::Whole(WholeValue(1))]))
            ),
            "Numbers(ParameterNumbers([ParameterNumber(1)]))",
        ),
        Question::Texts => (
            format!(
                "{:?}",
                parameter(&Param::List(vec![Param::Text(TextValue("a".into()))]))
            ),
            "Texts([ParameterText(\"a\")])",
        ),
        Question::Sets => (
            format!(
                "{:?}",
                parameter(&Param::List(vec![
                    Param::List(vec![Param::Text(TextValue("app".into()))]),
                    Param::List(vec![Param::Text(TextValue("leaf".into()))]),
                ]))
            ),
            "TextSets([[ParameterText(\"app\")], [ParameterText(\"leaf\")]])",
        ),
        Question::Tables => (
            format!(
                "{:?}",
                parameter(&Param::List(vec![Param::Table(
                    [(
                        ValueKey("path".into()),
                        Param::Text(TextValue("a::B".into()))
                    )]
                    .into_iter()
                    .collect()
                )]))
            ),
            "Tables([ParameterTable { entries: {ColumnName(\"path\"): Text(ParameterText(\"a::B\"))} }])",
        ),
        Question::Cells => {
            use ryo::query::{Cell, CellNumber, CellText, FilePath, Slot};
            let file = tastemaker_values::domain::paths::types::RepoPath("src/a.rs".into());
            let cell_of = |value: Slot| {
                cell(
                    &file,
                    tastemaker_values::domain::definitions::types::ColumnName("c".into()),
                    value,
                )
                .value
            };
            let said = format!(
                "{:?}|{:?}|{:?}|{:?}|{:?}",
                cell_of(Slot::Value(Cell::Symbol(CellText::from("12..40")))),
                cell_of(Slot::Value(Cell::File(FilePath::from(String::from(
                    "src/a.rs"
                ))))),
                cell_of(Slot::Value(Cell::File(FilePath::from(String::from(
                    "src/b.rs"
                ))))),
                cell_of(Slot::Value(Cell::Number(CellNumber(7)))),
                cell_of(Slot::Nothing),
            );
            (
                said,
                "Text(CellText(\"12..40\"))|File(RepoPath(\"src/a.rs\"))|Text(CellText(\"src/b.rs\"))|Text(CellText(\"7\"))|Text(CellText(\"\"))",
            )
        }
        Question::NodeSubject => node_subject(),
        Question::PlacedSpec => placed_spec(),
        Question::RefusedQuery(text) => {
            let adapter = AnalysisRyoAdapter::inline(
                ryo::query::LanguageRegistrations::new().into_bundle(),
                Memory::Machine,
            );
            drop(adapter.lint(rule_request(text, "**"))?);
            (String::new(), "")
        }
        Question::BadGlob => {
            drop(request(rule_request(
                r#"let x = select * from "comment"; emit x subject "file" key("span");"#,
                "[",
            ))?);
            (String::new(), "")
        }
    };
    Ok(if said == expected {
        String::new()
    } else {
        said
    })
}

/// Subject path and rendered answer cell for known-file and unknown-file `Cell::Node` values.
fn node_subject() -> (String, &'static str) {
    use ryo::query::{Cell, CellNode, FilePath, NodeFile, Slot};
    let known = CellNode {
        id: 123_u64.into(),
        file: NodeFile::Known(FilePath::from(String::from("src/lib.rs"))),
    };
    let unknown = CellNode {
        id: 456_u64.into(),
        file: NodeFile::Unknown,
    };
    let known_path = subject_path(Slot::Value(Cell::Node(known.clone())));
    let unknown_path = subject_path(Slot::Value(Cell::Node(unknown)));
    let known_cell = cell(
        &known_path,
        tastemaker_values::domain::definitions::types::ColumnName("node".into()),
        Slot::Value(Cell::Node(known)),
    )
    .value;
    (
        format!("{known_path:?}|{unknown_path:?}|{known_cell:?}"),
        "RepoPath(\"src/lib.rs\")|RepoPath(\"456\")|Text(CellText(\"src/lib.rs:123\"))",
    )
}

/// The `spec` cell of a placed row of no spec and of one of a spec, and what each should be.
fn placed_spec() -> (String, &'static str) {
    use tastemaker_values::domain::applications::types::{PlacedRow, PlacingSpec};
    use tastemaker_values::domain::packages::types::{DefinitionName, PackageName, VersionText};
    let row = |spec: Option<&str>| PlacedRow {
        path: tastemaker_values::domain::paths::types::RepoPath("src/a.txt".into()),
        entry: DefinitionName("p/errors".into()),
        package: PackageName("p".into()),
        template: DefinitionName("errors".into()),
        version: VersionText("0.1.0".into()),
        spec: spec.map_or(PlacingSpec::Workspace, |name| {
            PlacingSpec::Instance(DefinitionName(name.into()))
        }),
    };
    let relation = placed(&[row(None), row(Some("part"))]);
    let said = relation
        .rows
        .iter()
        .map(|each| format!("{:?}", each.cells.last()))
        .collect::<Vec<_>>()
        .join("|");
    (
        said,
        "Some(Text(HostText(\"\")))|Some(Text(HostText(\"part\")))",
    )
}

#[test]
fn succeeds() {
    run(CASES, Word::Succeeds, subject);
}

#[test]
fn refuses() {
    run(CASES, Word::Refuses, subject);
}
