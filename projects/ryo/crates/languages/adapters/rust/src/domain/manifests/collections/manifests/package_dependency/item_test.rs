//! The `package_dependency` reader's decoded rows and partial reports.

use super::item::PackageDependencyItem;
use crate::cases::{Case, CaseName, Expect, Word, run};
use crate::fixtures::project::{A_DEPENDS_ON_B, RepositoryCase, Wrote, read_item};

type Input = RepositoryCase;
type Value = Wrote;
type Failure = ryo_language::ProjectError;

/// The expected result of reading just this item from the repository.
const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("resolves_the_path_dependency_between_members"),
        word: Word::Succeeds,
        input: || RepositoryCase::Linked,
        expect: Expect::Value(A_DEPENDS_ON_B),
    },
    Case {
        name: CaseName("a_refused_manifest_reports_the_reason_for_missing_rows"),
        word: Word::Succeeds,
        input: || RepositoryCase::Broken,
        expect: Expect::Value(Wrote {
            relation: ryo_language::Relation::PackageDependency,
            reading: crate::fixtures::contract::Reading {
                rows: &[],
                causes: &["`Cargo.toml` was refused: unclosed table, expected `]`"],
            },
        }),
    },
];

fn subject(input: Input) -> Result<Value, Failure> {
    read_item::<PackageDependencyItem<crate::CargoRows<crate::fixtures::contract::QuietKit>>>(input)
}

#[test]
fn succeeds() {
    run(CASES, Word::Succeeds, subject);
    crate::fixtures::manifest::check(
        &PackageDependencyItem::<crate::CargoRows<crate::fixtures::contract::QuietKit>>(
            core::marker::PhantomData,
        ),
        ryo_language::Relation::PackageDependency,
        CASES,
    );
}
