//! Private case tables for the measurement contract.

/// The case word selected by a test runner.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Word {
    /// The subject produces the expected value.
    Succeeds,
}

/// One named input and its expected answer.
pub(crate) struct Case<Input, Answer> {
    /// Identifies the failed row.
    pub name: &'static str,
    /// Selects the runner.
    pub word: Word,
    /// Input passed to the subject.
    pub input: Input,
    /// Answer asserted by the runner.
    pub expect: Answer,
}

/// Runs the selected rows and compares their answers.
pub(crate) fn run<Input, Answer>(
    cases: &[Case<Input, Answer>],
    word: Word,
    subject: impl Fn(Input) -> Answer,
) where
    Input: Copy,
    Answer: PartialEq + std::fmt::Debug,
{
    let mut selected = cases.iter().filter(|case| case.word == word).peekable();
    assert!(
        selected.peek().is_some(),
        "no cases matched the requested word"
    );
    for case in selected {
        assert_eq!(subject(case.input), case.expect, "{}", case.name);
    }
}
