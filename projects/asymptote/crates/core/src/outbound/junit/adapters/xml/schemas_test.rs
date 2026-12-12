//! What the `JUnit` XML schemas accept and refuse: roots, locations, entities, CDATA, fail-closed counters, and bounds.

use super::read;
use crate::cases::{Case, CaseName, Expect, Selection, Word, run};
use asymptote_values::domain::judgement::types::{TestLocation, TestOutcome};

/// The input XML text.
type Input = &'static str;
/// Compact rendering of parsed failures for exact comparison.
type Value = std::borrow::Cow<'static, str>;
/// The refusal reason.
type Failure = String;

const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("passing_testsuite_root_with_zero_failures"),
        word: Word::Succeeds,
        input: || {
            r#"<?xml version="1.0" encoding="UTF-8"?>
<testsuite name="pytest" tests="2" failures="0" errors="0">
  <testcase classname="pkg.mod" name="test_a" file="tests/a.py" line="5"/>
  <testcase classname="pkg.mod" name="test_b"><skipped message="todo"/></testcase>
</testsuite>"#
        },
        expect: Expect::Value(std::borrow::Cow::Borrowed("")),
    },
    Case {
        name: CaseName("passing_testsuites_root_with_bom_comment_and_doctype"),
        word: Word::Succeeds,
        input: || "\u{FEFF}<?xml version=\"1.0\"?>\n<!DOCTYPE testsuites [<!ENTITY foo \"bar\">]>\n<!-- comment -->\n<testsuites><testsuite name=\"s\" tests=\"1\"><testcase classname=\"c\" name=\"ok\"><system-out><![CDATA[a < b]]></system-out></testcase></testsuite></testsuites>\n",
        expect: Expect::Value(std::borrow::Cow::Borrowed("")),
    },
    Case {
        name: CaseName("failure_with_file_line_entities_and_numeric_char_refs"),
        word: Word::Succeeds,
        input: || r#"<testsuite name="s" tests="1" failures="1"><testcase classname="pkg.auth" name="test_cmp" file="tests/auth.py" line="42"><failure message="a &lt; b &amp; &quot;c&quot; == &apos;d&apos; &#x21; &#63;" type="AssertionError">line1&#10;x &gt; y &amp;lt;</failure></testcase></testsuite>"#,
        expect: Expect::Value(std::borrow::Cow::Borrowed(
            "failure|tests/auth.py:42|pkg.auth::test_cmp|a < b & \"c\" == 'd' ! ?|line1\nx > y &lt;",
        )),
    },
    Case {
        name: CaseName("error_without_file_with_cdata_preserving_literal_entities"),
        word: Word::Succeeds,
        input: || r#"<testsuites><testsuite name="s"><testcase classname="pkg.db" name="test_conn"><error type="RuntimeError"><![CDATA[raw &lt;tag&gt; &amp; boom]]></error></testcase></testsuite></testsuites>"#,
        expect: Expect::Value(std::borrow::Cow::Borrowed(
            "error|-|pkg.db::test_conn|RuntimeError|raw &lt;tag&gt; &amp; boom",
        )),
    },
    Case {
        name: CaseName("file_without_line_and_self_closing_failure"),
        word: Word::Succeeds,
        input: || r#"<testsuite><testcase name="solo" file="tests/solo.py"><failure message="failed"/></testcase></testsuite>"#,
        expect: Expect::Value(std::borrow::Cow::Borrowed(
            "failure|tests/solo.py|::solo|failed|",
        )),
    },
    Case {
        name: CaseName("suite_declared_failures_without_testcase_details_fails_closed"),
        word: Word::Succeeds,
        input: || r#"<testsuite name="broken_suite" tests="1" failures="2" errors="1"/>"#,
        expect: Expect::Value(std::borrow::Cow::Borrowed(
            "failure|-|::broken_suite|suite reported 2 failure(s) and 1 error(s) without testcase details|",
        )),
    },
    Case {
        name: CaseName("single_quoted_attributes_and_whitespace_around_equals"),
        word: Word::Succeeds,
        input: || "<testsuite><testcase classname = 'mod' name = 'check' file = 'a.rs' line = '7'><failure message = 'bad'/></testcase></testsuite>",
        expect: Expect::Value(std::borrow::Cow::Borrowed("failure|a.rs:7|mod::check|bad|")),
    },
    Case {
        name: CaseName("empty_document_is_refused"),
        word: Word::Refuses,
        input: || "   \n ",
        expect: Expect::Refusal(|actual| selects(actual, "root element")),
    },
    Case {
        name: CaseName("wrong_root_element_is_refused"),
        word: Word::Refuses,
        input: || "<html/>",
        expect: Expect::Refusal(|actual| selects(actual, "root element must be")),
    },
    Case {
        name: CaseName("mismatched_closing_tag_is_refused"),
        word: Word::Refuses,
        input: || "<testsuites><testsuite></testsuites></testsuite>",
        expect: Expect::Refusal(|actual| selects(actual, "mismatched closing tag")),
    },
    Case {
        name: CaseName("unclosed_tag_at_eof_is_refused"),
        word: Word::Refuses,
        input: || "<testsuite><testcase name=\"a\">",
        expect: Expect::Refusal(|actual| selects(actual, "unclosed element")),
    },
    Case {
        name: CaseName("unterminated_cdata_is_refused"),
        word: Word::Refuses,
        input: || "<testsuite><testcase name=\"a\"><failure><![CDATA[oops</failure></testcase></testsuite>",
        expect: Expect::Refusal(|actual| selects(actual, "unterminated CDATA")),
    },
    Case {
        name: CaseName("unterminated_comment_is_refused"),
        word: Word::Refuses,
        input: || "<!-- oops<testsuite/>",
        expect: Expect::Refusal(|actual| selects(actual, "unterminated comment")),
    },
    Case {
        name: CaseName("bad_entity_reference_is_refused"),
        word: Word::Refuses,
        input: || r#"<testsuite><testcase name="a"><failure message="&bogus;"/></testcase></testsuite>"#,
        expect: Expect::Refusal(|actual| selects(actual, "entity reference")),
    },
    Case {
        name: CaseName("null_numeric_char_reference_is_refused"),
        word: Word::Refuses,
        input: || r#"<testsuite><testcase name="a"><failure message="&#0;"/></testcase></testsuite>"#,
        expect: Expect::Refusal(|actual| selects(actual, "entity reference")),
    },
    Case {
        name: CaseName("trailing_garbage_after_root_is_refused"),
        word: Word::Refuses,
        input: || "<testsuite/>trailing",
        expect: Expect::Refusal(|actual| selects(actual, "outside the root")),
    },
    Case {
        name: CaseName("missing_whitespace_between_attributes_is_refused"),
        word: Word::Refuses,
        input: || r#"<testsuite name="a"tests="1"/>"#,
        expect: Expect::Refusal(|actual| selects(actual, "malformed attribute")),
    },
    Case {
        name: CaseName("duplicate_attributes_are_refused"),
        word: Word::Refuses,
        input: || r#"<testsuite failures="0" failures="1"/>"#,
        expect: Expect::Refusal(|actual| selects(actual, "malformed attribute")),
    },
    Case {
        name: CaseName("non_numeric_suite_failure_count_is_refused"),
        word: Word::Refuses,
        input: || r#"<testsuite failures="bogus"/>"#,
        expect: Expect::Refusal(|actual| selects(actual, "malformed attribute")),
    },
];

fn selects(actual: &str, expected: &str) -> Selection {
    if actual.contains(expected) {
        Selection::Matches
    } else {
        Selection::Differs
    }
}

fn subject(text: Input) -> Result<Value, Failure> {
    read(text).map(|parsed| {
        std::borrow::Cow::Owned(
            parsed
                .0
                .iter()
                .map(|entry| {
                    let outcome = match entry.outcome {
                        TestOutcome::Failure => "failure",
                        TestOutcome::Error => "error",
                    };
                    let location = match &entry.location {
                        TestLocation::Unknown => "-".to_owned(),
                        TestLocation::File(path) => path.0.to_string(),
                        TestLocation::Line(path, line) => format!("{}:{}", path.0, line.0),
                    };
                    format!(
                        "{outcome}|{location}|{}::{}|{}|{}",
                        entry.classname.0, entry.name.0, entry.message.0, entry.detail.0
                    )
                })
                .collect::<Vec<_>>()
                .join("\n"),
        )
    })
}

#[test]
fn succeeds() {
    run(CASES, Word::Succeeds, subject);
}

#[test]
fn refuses() {
    run(CASES, Word::Refuses, subject);
}
