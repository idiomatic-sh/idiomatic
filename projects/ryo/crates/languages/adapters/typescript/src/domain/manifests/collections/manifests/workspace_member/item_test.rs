//! Workspace package glob selection excludes named nonmembers.

use super::item::WorkspaceMemberItem;
use crate::cases::{Case, CaseName, Expect, Word, run};
use crate::fixtures::projects::{WORKSPACE, read};

type Input = &'static [(&'static str, &'static str)];
type Value = bool;
type Failure = ();
const CASES: &[Case<Input, Value, Failure>] = &[Case {
    name: CaseName("only_matching_workspace_packages_are_members"),
    word: Word::Succeeds,
    input: || WORKSPACE,
    expect: Expect::Value(true),
}];
fn subject(files: Input) -> Value {
    let (written, _) = read::<WorkspaceMemberItem<crate::fixtures::contracts::QuietReaders>>(files);
    written.partial == 0
        && written
            .rows
            .iter()
            .map(|row| (u32::from(row.workspace), u32::from(row.package)))
            .collect::<Vec<_>>()
            == [(1, 3), (1, 6)]
}
#[test]
fn succeeds() {
    run(CASES, Word::Succeeds, |input| Ok(subject(input)));
    crate::fixtures::manifest::check(
        &WorkspaceMemberItem::<crate::fixtures::contracts::QuietReaders>(core::marker::PhantomData),
        ryo_language::Relation::WorkspaceMember,
        &["3 contains 2"],
        &[],
        &[(None, "EOF while parsing an object at line 1 column 1")],
    );
}
