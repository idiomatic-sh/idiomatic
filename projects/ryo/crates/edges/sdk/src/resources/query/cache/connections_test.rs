//! Exercise the filesystem resolver opened by the production edge.
use crate::cases;
use crate::cases::{Case, CaseName, Expect, Word};
use std::io::ErrorKind;
use std::path::Path;

type Input = &'static str;
type Value = Option<&'static str>;
type Failure = ErrorKind;

const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("resolves a missing directory beneath the connected working directory"),
        word: Word::Succeeds,
        input: || "cache/subdir",
        expect: Expect::Value(Some("./cache/subdir")),
    },
    Case {
        name: CaseName("does not skip the working directory itself"),
        word: Word::Succeeds,
        input: || ".",
        expect: Expect::Value(None),
    },
];

fn subject(input: Input) -> Result<Value, Failure> {
    let root = std::env::current_dir().map_err(|error| error.kind())?;
    let opened = super::connect();
    match opened
        .store_skip(Path::new(input), &root)
        .as_ref()
        .map(AsRef::as_ref)
    {
        Some("./cache/subdir") => Ok(Some("./cache/subdir")),
        Some(_) => Err(ErrorKind::InvalidData),
        None => Ok(None),
    }
}

#[test]
fn succeeds() {
    cases::run(CASES, Word::Succeeds, subject);
}
