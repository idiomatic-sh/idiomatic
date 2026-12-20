//! Exercise normalization independently of the project linker.
use super::interface::SpecifiersServicePort;
use super::types::Candidate;
use crate::cases;
use crate::cases::{Case, CaseName, Expect, Word};
use crate::domain::packages::types::{Directory, RepositoryPath};
use crate::fixtures::contract::QuietKit;
type Input = &'static str;
type Value = bool;
type Failure = ();
const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("parent_of_the_importing_directory"),
        word: Word::Succeeds,
        input: || "../dep",
        expect: Expect::Value(true),
    },
    Case {
        name: CaseName("parent_outside_the_repository"),
        word: Word::Succeeds,
        input: || "../../dep",
        expect: Expect::Value(false),
    },
];
fn subject(service: &impl SpecifiersServicePort, path: &str) -> bool {
    Option::<Candidate>::from(service.normalized(Directory("src"), RepositoryPath(path)))
        .is_some_and(|candidate| candidate.0.as_ref() == "dep")
}
#[test]
fn succeeds() {
    let service = super::factory::new(QuietKit);
    check(&service);
    cases::run(CASES, Word::Succeeds, |path| Ok(subject(&service, path)));
}
fn check(service: &impl SpecifiersServicePort) {
    assert_eq!(
        service.normalized(Directory(""), RepositoryPath("..")),
        super::types::NormalizedCandidate::EscapesRoot
    );
}
