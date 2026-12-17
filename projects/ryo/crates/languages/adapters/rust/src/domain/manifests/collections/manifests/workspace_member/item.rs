//! The `workspace_member` relation of the language: each package a workspace holds.

use crate::domain::links::types::Linked;
use crate::domain::packages::types::Cause;
use core::convert::identity;

use crate::domain::packages::types::{Analysis, Located};

/// The reader the `ryo_language::reads!` below binds the `workspace_member` relation's rows to.
pub(crate) struct WorkspaceMemberItem;

// A manifest Cargo refused declares nothing, so what it would have said is missing, unless it was refused as in no workspace,
// which is what this relation says of it: no row; a manifest the run does not list is numbered after the files it lists.
ryo_language::reads! {
    WorkspaceMemberItem => ryo_language::WorkspaceMember, manifests(Linked) |input, symbols|
    model located: Located = (input.derived.located.as_ref()) {
        each (&located.packages.refused) as refused {
            when identity(Analysis::from(refused)) {
                Analysis::Unanalyzed => {
                    partial Cause::from(refused).to_string() => ryo_language::Missing::Any;
                }
                Analysis::Analyzed => {}
            }
        }
        each (&located.packages.members) as member {
            given listed = located.listed.as_ref()?;
            given workspace = listed.get(&member.workspace).copied()?;
            given package = listed.get(&member.package).copied()?;
            row {
                workspace: value(workspace),
                package: value(package),
            }
        }
    }
}
