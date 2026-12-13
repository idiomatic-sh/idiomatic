//! The `file_package` reader's decoded rows and partial reports.

use super::item::FilePackageItem;
use crate::cases::{Case, CaseName, Expect, Word, run};
use crate::fixtures::contract::{Reading, want_file};
use crate::fixtures::project::{RepositoryCase, Wrote, read_item};

type Input = RepositoryCase;
type Value = Wrote;
type Failure = ryo_language::ProjectError;

/// The expected result of reading just this item from the repository.
const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("assigns_each_file_to_its_package"),
        word: Word::Succeeds,
        input: || RepositoryCase::Linked,
        expect: Expect::Value(Wrote {
            relation: ryo_language::Relation::FilePackage,
            reading: Reading {
                rows: &[
                    &[want_file("Cargo.toml"), want_file("Cargo.toml")],
                    &[want_file("a/Cargo.toml"), want_file("a/Cargo.toml")],
                    &[want_file("a/src/b.rs"), want_file("a/Cargo.toml")],
                    &[want_file("a/src/c.rs"), want_file("a/Cargo.toml")],
                    &[want_file("a/src/lib.rs"), want_file("a/Cargo.toml")],
                    &[want_file("b/Cargo.toml"), want_file("b/Cargo.toml")],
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
            relation: ryo_language::Relation::FilePackage,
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
            relation: ryo_language::Relation::FilePackage,
            reading: Reading {
                rows: &[
                    &[want_file("Cargo.toml"), want_file("Cargo.toml")],
                    &[want_file("a/Cargo.toml"), want_file("a/Cargo.toml")],
                    &[want_file("a/src/c.rs"), want_file("a/Cargo.toml")],
                    &[want_file("a/src/lib.rs"), want_file("a/Cargo.toml")],
                    &[want_file("b/Cargo.toml"), want_file("b/Cargo.toml")],
                ],
                causes: &[],
            },
        }),
    },
];

fn subject(input: Input) -> Result<Value, Failure> {
    read_item::<FilePackageItem<crate::CargoRows<crate::fixtures::contract::QuietKit>>>(input)
}

#[test]
fn succeeds() {
    run(CASES, Word::Succeeds, subject);
    crate::fixtures::project::check_links(
        &FilePackageItem::<crate::CargoRows<crate::fixtures::contract::QuietKit>>(
            core::marker::PhantomData,
        ),
        CASES,
    );
}
