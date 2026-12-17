//! An archive ending in git is distinct from an ordinary URL.
use super::interface::RequirementsServicePort;
use crate::cases;
use crate::cases::{Case, CaseName, Expect, Word};
use crate::domain::packages::types::{Binding, Directory, Spec};
use crate::fixtures::contract::QuietKit;
use ryo_language::{DependencyKind, DependencyOrigin, Optionality};
type Input = &'static str;
type Value = DependencyOrigin;
type Failure = ();
const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("git_hosted_dependency"),
        word: Word::Succeeds,
        input: || "https://example.org/lib.git#main",
        expect: Expect::Value(DependencyOrigin::Git),
    },
    Case {
        name: CaseName("ordinary_archive"),
        word: Word::Succeeds,
        input: || "https://example.org/lib.tgz#main",
        expect: Expect::Value(DependencyOrigin::Url),
    },
];
fn subject(service: &impl RequirementsServicePort, text: &str) -> DependencyOrigin {
    service
        .requirement(
            Directory(""),
            Binding("dep"),
            Spec(text),
            DependencyKind::Normal,
            Optionality::Required,
        )
        .origin
}
#[test]
fn succeeds() {
    let service = super::factory::new(QuietKit, crate::fixtures::contracts::packages());
    check(&service);
    cases::run(CASES, Word::Succeeds, |text| Ok(subject(&service, text)));
}
fn check(service: &impl RequirementsServicePort) {
    assert_eq!(subject(service, "workspace:^"), DependencyOrigin::Workspace);
}
