//! Unit cases for `ManifestsService`.

use super::interface::{LinksDemand, Manifests as _};
use super::service::ManifestsService;
use crate::cases::{Case, CaseName, Expect, Word, run};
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
    ManifestsService::new(crate::fixtures::contract::QuietKit).links_demand(wanted)
}

#[test]
fn succeeds() {
    run(CASES, Word::Succeeds, |wanted| Ok(subject(wanted)));
}
