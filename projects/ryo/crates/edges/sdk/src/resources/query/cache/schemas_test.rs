//! Schema tests for `query cache`.
use super::{CacheDirectorySchema, CacheDirectorySchemaError};
use crate::cases;
use crate::cases::{Case, CaseName, Expect, Word};
use std::path::PathBuf;

/// Input type alias matching the `schemas-test` template.
type Input = PathBuf;
/// Output value type alias matching the `schemas-test` template.
type Value = &'static str;
/// Failure type alias matching the `schemas-test` template.
type Failure = CacheDirectorySchemaError;

/// Rows testing cache directory schema acceptance and refusal.
const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("accepts a non-empty cache directory path"),
        word: Word::Succeeds,
        input: || PathBuf::from(".ryo-cache"),
        expect: Expect::Value(".ryo-cache"),
    },
    Case {
        name: CaseName("refuses an empty cache directory path"),
        word: Word::Refuses,
        input: PathBuf::new,
        expect: Expect::Error(CacheDirectorySchemaError::Empty),
    },
];

/// Converts one cache directory path through the schema.
fn subject(path: PathBuf) -> Result<&'static str, CacheDirectorySchemaError> {
    let checked = PathBuf::try_from(CacheDirectorySchema { path })?;
    assert_eq!(checked, PathBuf::from(".ryo-cache"));
    Ok(".ryo-cache")
}

#[test]
fn succeeds() {
    cases::run(CASES, Word::Succeeds, subject);
}

#[test]
fn refuses() {
    cases::run(CASES, Word::Refuses, subject);
}
