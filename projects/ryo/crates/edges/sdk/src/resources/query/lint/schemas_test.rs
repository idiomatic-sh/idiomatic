//! Check which batches require dispatch and which glob patterns are accepted or refused.
use super::super::errors::PathGlobsError;
use super::super::fixtures::request;
use super::super::types::{Glob, GlobSchema, QueryRequest};
use super::{LintSchema, LintSchemaError};
use crate::cases;
use crate::cases::{Case, CaseName, Expect, Word};

type Input = Vec<QueryRequest>;
type Value = usize;
type Failure = LintSchemaError;

const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("both submitted requests survive and valid globs parse"),
        word: Word::Succeeds,
        input: || vec![request(), request()],
        expect: Expect::Value(2),
    },
    Case {
        name: CaseName("empty batches require no workflow dispatch and malformed globs fail"),
        word: Word::Refuses,
        input: Vec::new,
        expect: Expect::Error(LintSchemaError::Empty),
    },
];

fn subject(input: Input) -> Result<Value, Failure> {
    if input.is_empty() {
        for bad in [
            "", "   ", "[", "[]", "[!]", "[z-a]", "[a-z-A]", "{a,b", "a}b", "{a,{b}}", "foo\\",
        ] {
            assert!(
                matches!(
                    Glob::try_from(GlobSchema::from(bad)),
                    Err(PathGlobsError { pattern, .. }) if pattern.as_ref() == bad
                ),
                "malformed glob `{bad}` must be refused with PathGlobsError"
            );
        }
    } else {
        for good in [
            "**/*.rs",
            "src/[a-z]*.{rs,toml}",
            "src/[!_]*.rs",
            "a\\]b",
            "[]]",
            "[!]]",
            "[a-z-]",
            "[a-z0-9]",
        ] {
            let parsed = Glob::try_from(GlobSchema::from(good)).expect("valid glob");
            assert_eq!(parsed.as_ref(), good);
        }
    }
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
