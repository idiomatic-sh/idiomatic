//! Test support local to the `project` use case tests.
use crate::fixtures::contract::QuietKit;
use crate::fixtures::project::Wrote;
use crate::fixtures::{consulted_test, contracts};
use ryo_language::{LinkedProject, NameText, Relation};

/// Reads two independent workspaces through a single `ProjectUseCase` instance.
#[must_use = "returns the workspace_member rows read from two distinct roots"]
pub(crate) fn two_roots(
    first_member: NameText<'static>,
    second_member: NameText<'static>,
) -> &'static [Wrote] {
    let first_name: &'static str = first_member.into();
    let second_name: &'static str = second_member.into();
    let contract = LinkedProject::new(contracts::project(), QuietKit);
    let (first, second) = (
        consulted_test::workspace_with(first_name),
        consulted_test::workspace_with(second_name),
    );
    Box::leak(Box::new([
        Wrote {
            relation: Relation::WorkspaceMember,
            reading: consulted_test::members_at(&contract, first.path(), first_name),
        },
        Wrote {
            relation: Relation::WorkspaceMember,
            reading: consulted_test::members_at(&contract, second.path(), second_name),
        },
    ]))
}
