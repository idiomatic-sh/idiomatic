//! The `manifest_diagnostic` reader's decoded rows and partial reports.

use super::item::ManifestDiagnosticItem;
use crate::cases::{Case, CaseName, Expect, Word, run};
use crate::fixtures::contract::{Reading, want_file, want_name, want_span};
use crate::fixtures::project::{RepositoryCase, Wrote, read_item};

type Input = RepositoryCase;
type Value = Wrote;
type Failure = ryo_language::ProjectError;

/// The expected result of reading just this item from the repository.
const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("describes_the_refused_manifest_at_its_origin"),
        word: Word::Succeeds,
        input: || RepositoryCase::Broken,
        expect: Expect::Value(Wrote {
            relation: ryo_language::Relation::ManifestDiagnostic,
            reading: Reading {
                rows: &[&[
                    want_file("Cargo.toml"),
                    want_span((1, 1), (1, 1)),
                    want_name("file-origin"),
                    want_name("parse"),
                    want_name("cargo-manifest"),
                    want_name("unreadable-manifest"),
                    want_name("unclosed table, expected `]`"),
                ]],
                causes: &[],
            },
        }),
    },
    Case {
        name: CaseName("valid_workspace_has_no_manifest_diagnostic"),
        word: Word::Succeeds,
        input: || RepositoryCase::Linked,
        expect: Expect::Value(crate::fixtures::project::nothing(
            ryo_language::Relation::ManifestDiagnostic,
        )),
    },
];

fn subject(input: Input) -> Result<Value, Failure> {
    read_item::<ManifestDiagnosticItem<crate::CargoRows<crate::fixtures::contract::QuietKit>>>(
        input,
    )
}

#[test]
fn succeeds() {
    run(CASES, Word::Succeeds, subject);
    crate::fixtures::manifest::check(
        &ManifestDiagnosticItem::<crate::CargoRows<crate::fixtures::contract::QuietKit>>(
            core::marker::PhantomData,
        ),
        ryo_language::Relation::ManifestDiagnostic,
        CASES,
    );
}
