//! Check which batches require dispatch.
use super::super::fixtures::request;
use super::super::types::QueryRequest;
use super::{LintSchema, LintSchemaError};
use crate::cases;
use crate::cases::{Case, CaseName, Expect, Word};

type Input = Vec<QueryRequest>;
type Value = usize;
type Failure = LintSchemaError;

const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("both submitted requests survive"),
        word: Word::Succeeds,
        input: || vec![request(), request()],
        expect: Expect::Value(2),
    },
    Case {
        name: CaseName("empty batches require no workflow dispatch"),
        word: Word::Refuses,
        input: Vec::new,
        expect: Expect::Error(LintSchemaError::Empty),
    },
];

fn subject(input: Input) -> Result<Value, Failure> {
    let batch = Vec::try_from(LintSchema(input))?;
    Ok(batch.len())
}

#[test]
fn succeeds() {
    cases::run(CASES, Word::Succeeds, subject);
}
#[test]
fn refuses() {
    cases::run(CASES, Word::Refuses, subject);
}
