//! The `manifest_diagnostic` reader's decoded rows and partial reports.
use super::item::ManifestDiagnosticItem;
use crate::cases;
use crate::cases::{Case, CaseName, Expect, Word};
use crate::fixtures::contract::Reading;
use crate::fixtures::project::{RepositoryCase, Wrote};
use crate::fixtures::{contract, project};
use ryo_language::Relation;
use ryo_language::connection::errors::ProjectError;

type Input = RepositoryCase;
type Value = Wrote;
type Failure = ProjectError;

/// The expected result of reading just this item from the repository.
const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("describes_the_refused_manifest_at_its_origin"),
        word: Word::Succeeds,
        input: || RepositoryCase::Broken,
        expect: Expect::Value(Wrote {
            relation: Relation::ManifestDiagnostic,
            reading: Reading {
                rows: &[&[
                    contract::want_file("Cargo.toml"),
                    contract::want_span((1, 1), (1, 1)),
                    contract::want_name("file-origin"),
                    contract::want_name("parse"),
                    contract::want_name("cargo-manifest"),
                    contract::want_name("unreadable-manifest"),
                    contract::want_name("unclosed table, expected `]`"),
                ]],
                causes: &[],
            },
        }),
    },
    Case {
        name: CaseName("valid_workspace_has_no_manifest_diagnostic"),
        word: Word::Succeeds,
        input: || RepositoryCase::Linked,
        expect: Expect::Value(project::nothing(Relation::ManifestDiagnostic)),
    },
];

fn subject(input: Input) -> Result<Value, Failure> {
    project::read_item::<ManifestDiagnosticItem, _>(&project::worker(), input)
}

#[test]
fn succeeds() {
    cases::run(CASES, Word::Succeeds, subject);
    crate::fixtures::manifest::check(
        &project::worker(),
        &ManifestDiagnosticItem,
        Relation::ManifestDiagnostic,
        CASES,
    );
}
