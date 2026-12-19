//! The `file_package` reader's decoded rows and partial reports.
use super::item::FilePackageItem;
use crate::cases;
use crate::cases::{Case, CaseName, Expect, Word};
use crate::fixtures::contract;
use crate::fixtures::contract::Reading;
use crate::fixtures::project::{RepositoryCase, Wrote};
use ryo_language::Relation;
use ryo_language::connection::errors::ProjectError;

type Input = RepositoryCase;
type Value = Wrote;
type Failure = ProjectError;

/// The expected result of reading just this item from the repository.
const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("assigns_each_file_to_its_package"),
        word: Word::Succeeds,
        input: || RepositoryCase::Linked,
        expect: Expect::Value(Wrote {
            relation: Relation::FilePackage,
            reading: Reading {
                rows: &[
                    &[
                        contract::want_file("Cargo.toml"),
                        contract::want_file("Cargo.toml"),
                    ],
                    &[
                        contract::want_file("a/Cargo.toml"),
                        contract::want_file("a/Cargo.toml"),
                    ],
                    &[
                        contract::want_file("a/src/b.rs"),
                        contract::want_file("a/Cargo.toml"),
                    ],
                    &[
                        contract::want_file("a/src/c.rs"),
                        contract::want_file("a/Cargo.toml"),
                    ],
                    &[
                        contract::want_file("a/src/lib.rs"),
                        contract::want_file("a/Cargo.toml"),
                    ],
                    &[
                        contract::want_file("b/Cargo.toml"),
                        contract::want_file("b/Cargo.toml"),
                    ],
                ],
                causes: &[],
            },
        }),
    },
    Case {
        name: CaseName("a_refused_manifest_reports_the_reason_for_missing_rows"),
        word: Word::Succeeds,
        input: || RepositoryCase::Broken,
        expect: Expect::Value(Wrote {
            relation: Relation::FilePackage,
            reading: Reading {
                rows: &[],
                causes: &["`Cargo.toml` was refused: unclosed table, expected `]`"],
            },
        }),
    },
    Case {
        name: CaseName("reads_the_project_without_the_declared_child"),
        word: Word::Succeeds,
        input: || RepositoryCase::MissingChild,
        expect: Expect::Value(Wrote {
            relation: Relation::FilePackage,
            reading: Reading {
                rows: &[
                    &[
                        contract::want_file("Cargo.toml"),
                        contract::want_file("Cargo.toml"),
                    ],
                    &[
                        contract::want_file("a/Cargo.toml"),
                        contract::want_file("a/Cargo.toml"),
                    ],
                    &[
                        contract::want_file("a/src/c.rs"),
                        contract::want_file("a/Cargo.toml"),
                    ],
                    &[
                        contract::want_file("a/src/lib.rs"),
                        contract::want_file("a/Cargo.toml"),
                    ],
                    &[
                        contract::want_file("b/Cargo.toml"),
                        contract::want_file("b/Cargo.toml"),
                    ],
                ],
                causes: &[],
            },
        }),
    },
];

fn subject(input: Input) -> Result<Value, Failure> {
    crate::fixtures::project::read_item::<FilePackageItem, _>(
        &crate::fixtures::project::worker(),
        input,
    )
}

#[test]
fn succeeds() {
    cases::run(CASES, Word::Succeeds, subject);
    crate::fixtures::manifest::check(
        &crate::fixtures::project::worker(),
        &FilePackageItem,
        Relation::FilePackage,
        CASES,
    );
}
