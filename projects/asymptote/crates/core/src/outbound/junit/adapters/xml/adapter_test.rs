//! The XML adapter of the junit port: the contract, then real `JUnit` XML reports and malformed inputs it refuses.

use super::adapter::JunitXmlAdapter;
use crate::cases::{Case, CaseName, Expect, Selection, Word, run};
use crate::outbound::junit::errors::JunitError;
use crate::outbound::junit::fixtures::contract::check;
use crate::outbound::junit::interface::JunitPort as _;
use crate::outbound::junit::types::JunitText;

/// A realistic multi-suite report with one pass, one failure, and one error.
const MULTI_SUITE: &str = r#"<?xml version="1.0" encoding="utf-8"?>
<testsuites tests="3" failures="1" errors="1">
  <testsuite name="unit" tests="3" failures="1" errors="1">
    <testcase classname="auth.login" name="test_ok" file="tests/auth.py" line="10"/>
    <testcase classname="auth.login" name="test_bad" file="tests/auth.py" line="24">
      <failure message="expected 200 &lt; 400 &amp; ok" type="AssertionError"><![CDATA[assert 401 < 400 & ok]]></failure>
    </testcase>
    <testcase classname="auth.token" name="test_crash">
      <error message="timeout">connection dropped</error>
    </testcase>
  </testsuite>
</testsuites>"#;

/// What is read: the contract, or a text.
#[derive(Clone, Copy, Debug)]
enum Question {
    /// The port's contract.
    Contract,
    /// A text.
    Text(&'static str),
}

type Input = Question;
type Value = usize;
type Failure = JunitError;

const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("the_adapter_keeps_the_contract"),
        word: Word::Succeeds,
        input: || Question::Contract,
        expect: Expect::Value(0),
    },
    Case {
        name: CaseName("a_multi_suite_report_extracts_failures_and_errors"),
        word: Word::Succeeds,
        input: || Question::Text(MULTI_SUITE),
        expect: Expect::Value(2),
    },
    Case {
        name: CaseName("plain_text_that_is_not_xml_is_refused"),
        word: Word::Refuses,
        input: || Question::Text("plain error text"),
        expect: Expect::Refusal(|actual| {
            if matches!(actual, JunitError::Unparsable { .. }) {
                Selection::Matches
            } else {
                Selection::Differs
            }
        }),
    },
    Case {
        name: CaseName("whitespace_only_output_is_refused"),
        word: Word::Refuses,
        input: || Question::Text("   \n\t "),
        expect: Expect::Refusal(|actual| {
            if matches!(actual, JunitError::Unparsable { .. }) {
                Selection::Matches
            } else {
                Selection::Differs
            }
        }),
    },
];

fn subject(question: Input) -> Result<Value, Failure> {
    match question {
        Question::Contract => {
            check(&JunitXmlAdapter);
            Ok(0)
        }
        Question::Text(text) => JunitXmlAdapter
            .read(&JunitText(text.into()))
            .map(|read| read.0.len()),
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
