//! Tests for `ManifestsService`.

use super::interface::Manifests as _;
use super::service::ManifestsService;
use crate::cases::{Case, CaseName, Expect, Word, run};
use ryo_language::ManifestName;

type Input = ();
type Value = usize;
type Failure = ();

const CASES: &[Case<Input, Value, Failure>] = &[Case {
    name: CaseName("names_lists_go_mod_and_go_work"),
    word: Word::Succeeds,
    input: || (),
    expect: Expect::Value(2),
}];

fn subject((): Input) -> Result<Value, Failure> {
    let names = ManifestsService::new(crate::fixtures::contract::QuietKit).names();
    if names
        == [
            ManifestName::literal(b"go.mod"),
            ManifestName::literal(b"go.work"),
        ]
    {
        Ok(names.len())
    } else {
        Err(())
    }
}

#[test]
fn succeeds() {
    run(CASES, Word::Succeeds, subject);
}
