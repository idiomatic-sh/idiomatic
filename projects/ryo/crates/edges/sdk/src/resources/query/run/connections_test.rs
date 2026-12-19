//! Check canonical root resolution on opened `query run` connections.

use crate::cases;
use crate::cases::{Case, CaseName, Expect, Word};
use std::path::PathBuf;

/// Input case for `run::connections::connect()`.
#[derive(Clone, Copy)]
enum RootCase {
    /// Existing temporary directory resolves to a canonical UTF-8 root.
    ExistingDir,
    /// Empty path produces no canonical root key.
    EmptyPath,
}

type Input = RootCase;
type Value = bool;
type Failure = &'static str;

const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("existing directory canonicalizes to a non-empty root key"),
        word: Word::Succeeds,
        input: || RootCase::ExistingDir,
        expect: Expect::Value(true),
    },
    Case {
        name: CaseName("empty path returns no canonical root key"),
        word: Word::Succeeds,
        input: || RootCase::EmptyPath,
        expect: Expect::Value(false),
    },
];

fn subject(input: Input) -> Result<Value, Failure> {
    let conn = super::connect();
    match input {
        RootCase::ExistingDir => {
            let dir = tempfile::tempdir().map_err(|_err| "tempdir failed")?;
            Ok(conn.canonical_root_key(dir.path()).is_some())
        }
        RootCase::EmptyPath => Ok(conn.canonical_root_key(&PathBuf::new()).is_some()),
    }
}

#[test]
fn succeeds() {
    cases::run(CASES, Word::Succeeds, subject);
}
