//! Private case tables for the measurement contract.

use std::{fmt::Debug, io::Write};

/// Selects the operation's successful cases.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Word {
    /// The subject produces the expected answer.
    Succeeds,
}

/// Identifies a row in failure reports.
#[derive(Clone, Copy, Debug)]
pub struct CaseName(pub &'static str);

/// The value or failure expected from the subject.
#[derive(Debug, PartialEq, Eq)]
pub enum Expect<Value, Failure> {
    /// The subject completed.
    Value(Value),
    /// The subject returned the indicated failure.
    Error(Failure),
}

impl<Value, Failure> From<Result<Value, Failure>> for Expect<Value, Failure> {
    fn from(result: Result<Value, Failure>) -> Self {
        match result {
            Ok(value) => Self::Value(value),
            Err(failure) => Self::Error(failure),
        }
    }
}

/// One named input and its expected answer.
#[derive(Debug)]
pub struct Case<Input, Value, Failure> {
    /// Identifies the failed row.
    pub name: CaseName,
    /// Selects the runner.
    pub word: Word,
    /// Builds the subject's input.
    pub input: fn() -> Input,
    /// Answer asserted by the runner.
    pub expect: Expect<Value, Failure>,
}

/// Runs the selected rows and compares their answers.
///
/// # Errors
///
/// Reports a failure writing a completed row to the test evidence stream.
///
/// # Panics
///
/// Panics when the word selects no rows or a subject produces an unexpected answer.
#[cfg(test)]
pub fn run<Input, Value, Failure>(
    cases: &[Case<Input, Value, Failure>],
    word: Word,
    subject: fn(Input) -> Result<Value, Failure>,
    evidence: &mut impl Write,
) -> std::io::Result<()>
where
    Value: PartialEq + Debug,
    Failure: PartialEq + Debug,
{
    let mut selected = cases.iter().filter(|case| case.word == word).peekable();
    assert!(
        selected.peek().is_some(),
        "no cases matched the requested word"
    );
    for case in selected {
        assert_eq!(
            Expect::from(subject((case.input)())),
            case.expect,
            "{}",
            case.name.0
        );
        writeln!(evidence, "case passed: {}", case.name.0)?;
    }
    Ok(())
}
