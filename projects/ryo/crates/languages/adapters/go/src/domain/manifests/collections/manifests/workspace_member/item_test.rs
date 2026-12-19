//! The `workspace_member` item's cases, every row in full.

use super::item::WorkspaceMemberItem;
use crate::cases;
use crate::cases::{Case, CaseName, Expect, Word};
use crate::fixtures::manifest as projects;
use crate::fixtures::manifest::{Reading, WITH_A_BROKEN_MANIFEST, WORKSPACE};
use ryo_language::Relation;
/// The manifests and files of a repository: each file with its path and its text.
type Input = &'static [(&'static str, &'static str)];
/// What the item writes for it: every row, every column shown, and why it reads the relation only in part.
type Value = Reading;
type Failure = ();

/// The rows of this part's cases.
const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("a_workspace_and_its_modules"),
        word: Word::Succeeds,
        input: || WORKSPACE,
        expect: Expect::Value(Reading {
            rows: &[
                "go.work holds app/go.mod",
                "go.work holds libs/core/go.mod",
                "go.work holds libs/util/go.mod",
            ],
            causes: &[],
        }),
    },
    Case {
        name: CaseName("a_manifest_the_tool_cannot_read_leaves_the_relation_read_in_part"),
        word: Word::Succeeds,
        input: || WITH_A_BROKEN_MANIFEST,
        expect: Expect::Value(Reading {
            rows: &[],
            causes: &["b/go.mod: line 2: the `require (` block is not closed"],
        }),
    },
];

fn subject(files: Input) -> Value {
    projects::reading::<WorkspaceMemberItem, _>(&crate::fixtures::manifest::worker(), files)
}

#[test]
fn succeeds() {
    cases::run(CASES, Word::Succeeds, |input| Ok(subject(input)));
    crate::fixtures::manifest::check(
        &crate::fixtures::manifest::worker(),
        &WorkspaceMemberItem,
        Relation::WorkspaceMember,
        CASES,
    );
}
