//! Unit cases for `ManifestsService`.
use super::interface::{LinksDemand, ManifestsServicePort};
use crate::cases;
use crate::cases::{Case, CaseName, Expect, Word};
use crate::domain::packages::interface::CombineDeclarationsServicePort;
use crate::domain::packages::types::{Declared, ManifestPath, PackageName};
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
        input: || &[Relation::PackageDependency, Relation::WorkspaceMember],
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

/// Both manifest policy operations use the same project service.
fn check(service: &(impl ManifestsServicePort + CombineDeclarationsServicePort)) {
    assert_eq!(
        service.links_demand(&[Relation::SourceDependency]),
        LinksDemand::Needed
    );
    assert_eq!(
        service.links_demand(&[Relation::WorkspaceMember]),
        LinksDemand::Unneeded
    );
    let left = Declared {
        name: Some(PackageName("app".into())),
        members: vec![ManifestPath("b/package.json".into())],
        ..Declared::default()
    };
    let right = Declared {
        name: Some(PackageName("secondary".into())),
        members: vec![
            ManifestPath("a/package.json".into()),
            ManifestPath("b/package.json".into()),
        ],
        ..Declared::default()
    };
    let expected = Declared {
        name: Some(PackageName("app".into())),
        members: vec![
            ManifestPath("a/package.json".into()),
            ManifestPath("b/package.json".into()),
        ],
        ..Declared::default()
    };
    assert_eq!(service.combined(left, right), expected);
}
