//! What every `junit` adapter must pass: passing reports return no failures, failing and erroring test cases are
//! extracted with their identifiers and messages, and empty or non-`JUnit` output is refused.

use crate::cases::{Case, CaseName, Expect, Selection, Word, run};
use crate::outbound::junit::errors::JunitError;
use crate::outbound::junit::interface::JunitPort;
use crate::outbound::junit::types::JunitText;

/// Which question is asked.
#[derive(Clone, Copy, Debug)]
pub enum Question {
    /// A passing `<testsuite>` yields zero failures.
    PassingSuite,
    /// A failing `<testcase>` yields its identifier and message.
    FailingCase,
    /// An erroring `<testcase>` yields its identifier and message.
    ErrorCase,
    /// Empty output is refused.
    Empty,
    /// Non-`JUnit` XML is refused.
    WrongRoot,
    /// Malformed markup is refused.
    Malformed,
}

/// The output a row reads, named by its question.
type Input = Question;
/// The failures read back, formatted compactly.
type Value = std::borrow::Cow<'static, str>;
/// The refusal a row without a valid `JUnit` report expects.
type Failure = JunitError;

/// The contract's rows: every implementation runs them.
pub const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("a_passing_suite_has_no_failures"),
        word: Word::Succeeds,
        input: || Question::PassingSuite,
        expect: Expect::Value(std::borrow::Cow::Borrowed("")),
    },
    Case {
        name: CaseName("a_failing_testcase_reads_back_with_its_message"),
        word: Word::Succeeds,
        input: || Question::FailingCase,
        expect: Expect::Value(std::borrow::Cow::Borrowed("suite::broken=expected 1")),
    },
    Case {
        name: CaseName("an_erroring_testcase_reads_back_with_its_message"),
        word: Word::Succeeds,
        input: || Question::ErrorCase,
        expect: Expect::Value(std::borrow::Cow::Borrowed("suite::boom=runtime panic")),
    },
    Case {
        name: CaseName("empty_output_is_not_a_junit_report"),
        word: Word::Refuses,
        input: || Question::Empty,
        expect: Expect::Refusal(|actual| {
            if matches!(actual, JunitError::Unparsable { .. }) {
                Selection::Matches
            } else {
                Selection::Differs
            }
        }),
    },
    Case {
        name: CaseName("a_non_junit_root_element_is_refused"),
        word: Word::Refuses,
        input: || Question::WrongRoot,
        expect: Expect::Refusal(|actual| {
            if matches!(actual, JunitError::Unparsable { .. }) {
                Selection::Matches
            } else {
                Selection::Differs
            }
        }),
    },
    Case {
        name: CaseName("unclosed_markup_is_refused"),
        word: Word::Refuses,
        input: || Question::Malformed,
        expect: Expect::Refusal(|actual| {
            if matches!(actual, JunitError::Unparsable { .. }) {
                Selection::Matches
            } else {
                Selection::Differs
            }
        }),
    },
];

/// Runs the contract's rows against one implementation.
///
/// # Panics
///
/// When the implementation breaks the contract.
pub fn check(adapter: &impl JunitPort) {
    let subject = |question: Input| -> Result<Value, Failure> {
        let text = match question {
            Question::PassingSuite => {
                r#"<testsuite name="unit" tests="1"><testcase classname="suite" name="ok"/></testsuite>"#
            }
            Question::FailingCase => {
                r#"<testsuite name="unit" tests="1" failures="1"><testcase classname="suite" name="broken"><failure message="expected 1"/></testcase></testsuite>"#
            }
            Question::ErrorCase => {
                r#"<testsuites><testsuite name="unit" tests="1" errors="1"><testcase classname="suite" name="boom"><error message="runtime panic"/></testcase></testsuite></testsuites>"#
            }
            Question::Empty => "",
            Question::WrongRoot => "<report><ok/></report>",
            Question::Malformed => "<testsuite><testcase>",
        };
        let read = adapter.read(&JunitText(text.into()))?;
        Ok(std::borrow::Cow::Owned(
            read.0
                .iter()
                .map(|each| format!("{}::{}={}", each.classname.0, each.name.0, each.message.0))
                .collect::<Vec<_>>()
                .join(" "),
        ))
    };
    run(CASES, Word::Succeeds, subject);
    run(CASES, Word::Refuses, subject);
}
