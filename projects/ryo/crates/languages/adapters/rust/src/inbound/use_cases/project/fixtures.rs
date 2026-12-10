//! Test support local to the `project` use case tests.

use crate::fixtures::consulted_test::{members_at, workspace_with};
use crate::fixtures::contracts::project;
use crate::fixtures::project::Wrote;
use ryo_language::{NameText, Relation};

/// Reads two independent workspaces through a single `ProjectContract` instance.
#[must_use = "returns the workspace_member rows read from two distinct roots"]
pub(crate) fn two_roots(
    first_member: NameText<'static>,
    second_member: NameText<'static>,
) -> &'static [Wrote] {
    let first_name: &'static str = first_member.into();
    let second_name: &'static str = second_member.into();
    let contract = ryo_language::LinkedProject::new(project(), crate::fixtures::contract::QuietKit);
    let (first, second) = (workspace_with(first_name), workspace_with(second_name));
    Box::leak(Box::new([
        Wrote {
            relation: Relation::WorkspaceMember,
            reading: members_at(&contract, first.path(), first_name),
        },
        Wrote {
            relation: Relation::WorkspaceMember,
            reading: members_at(&contract, second.path(), second_name),
        },
    ]))
}
