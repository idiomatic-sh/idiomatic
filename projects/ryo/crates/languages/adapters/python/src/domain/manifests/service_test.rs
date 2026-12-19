//! Unit cases for `ManifestsService`.
use super::interface::{LinksDemand, ManifestsServicePort};
use crate::cases;
use crate::cases::{Case, CaseName, Expect, Word};
use crate::fixtures::contract::QuietKit;
use ryo_language::Relation;

type Input = &'static [Relation];
type Value = LinksDemand;
type Failure = ();

const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("source_dependency_needs_links"),
        word: Word::Succeeds,
        input: || &[Relation::SourceDependency],
        expect: Expect::Value(LinksDemand::Needed),
    },
    Case {
        name: CaseName("analyzed_source_needs_links"),
        word: Word::Succeeds,
        input: || &[Relation::AnalyzedSource],
        expect: Expect::Value(LinksDemand::Needed),
    },
    Case {
        name: CaseName("package_dependency_alone_skips_links"),
        word: Word::Succeeds,
        input: || &[Relation::PackageDependency, Relation::ModuleIdentity],
        expect: Expect::Value(LinksDemand::Unneeded),
    },
];

fn subject(wanted: Input) -> Value {
    super::factory::new(QuietKit).links_demand(wanted)
}

#[test]
fn succeeds() {
    check(&super::factory::new(QuietKit));
    cases::run(CASES, Word::Succeeds, |wanted| Ok(subject(wanted)));
}

/// Request order and unrelated project relations cannot suppress a source request.
fn check(service: &impl ManifestsServicePort) {
    assert_eq!(
        service.links_demand(&[Relation::FilePackage, Relation::SourceDependency]),
        LinksDemand::Needed
    );
    assert_eq!(
        service.links_demand(&[Relation::AnalyzedSource, Relation::ManifestDiagnostic]),
        LinksDemand::Needed
    );
    assert_eq!(
        service.links_demand(&[
            Relation::ProjectNamespaceMembership,
            Relation::ManifestDiagnostic
        ]),
        LinksDemand::Unneeded
    );
    assert_eq!(service.links_demand(&[]), LinksDemand::Unneeded);
}
