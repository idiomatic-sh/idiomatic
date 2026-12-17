//! The `workspace_member` reader's decoded rows and partial reports.
use super::item::WorkspaceMemberItem;
use crate::cases;
use crate::cases::{Case, CaseName, Expect, Word};
use crate::fixtures::contract::Reading;
use crate::fixtures::project;
use crate::fixtures::project::{RepositoryCase, TWO_MEMBERS, Wrote};
use ryo_language::Relation;
use ryo_language::connection::errors::ProjectError;

type Input = RepositoryCase;
type Value = Wrote;
type Failure = ProjectError;

/// The expected result of reading just this item from the repository.
const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("lists_both_members_of_the_workspace"),
        word: Word::Succeeds,
        input: || RepositoryCase::Linked,
        expect: Expect::Value(TWO_MEMBERS),
    },
    Case {
        name: CaseName("a_refused_manifest_reports_the_reason_for_missing_rows"),
        word: Word::Succeeds,
        input: || RepositoryCase::Broken,
        expect: Expect::Value(Wrote {
            relation: Relation::WorkspaceMember,
            reading: Reading {
                rows: &[],
                causes: &["`Cargo.toml` was refused: unclosed table, expected `]`"],
            },
        }),
    },
];

fn subject(input: Input) -> Result<Value, Failure> {
    project::read_item::<WorkspaceMemberItem, _>(&project::worker(), input)
}

#[test]
fn succeeds() {
    cases::run(CASES, Word::Succeeds, subject);
    crate::fixtures::manifest::check(
        &project::worker(),
        &WorkspaceMemberItem,
        Relation::WorkspaceMember,
        CASES,
    );
}
