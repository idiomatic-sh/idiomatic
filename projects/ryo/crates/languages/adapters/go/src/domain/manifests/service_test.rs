//! Tests for `ManifestsService`.

use super::interface::{LinksDemand, ManifestsServicePort};
use crate::cases;
use crate::cases::{Case, CaseName, Expect, Word};
use crate::fixtures::contract::QuietKit;
use ryo_language::Relation;
use ryo_language::author::types::ManifestName;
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
    let names = super::factory::new(QuietKit).names();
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

fn check(service: &impl ManifestsServicePort) {
    let expected = [
        ManifestName::literal(b"go.mod"),
        ManifestName::literal(b"go.work"),
    ];
    assert_eq!(service.names(), expected);
    assert_eq!(
        service.links_demand(&[Relation::AnalyzedSource]),
        LinksDemand::Needed
    );
    assert_eq!(
        service.links_demand(&[Relation::SourceDependency]),
        LinksDemand::Needed
    );
    assert_eq!(
        service.links_demand(&[Relation::WorkspaceMember]),
        LinksDemand::Unneeded
    );
}
#[test]
fn succeeds() {
    check(&super::factory::new(QuietKit));
    cases::run(CASES, Word::Succeeds, subject);
}
