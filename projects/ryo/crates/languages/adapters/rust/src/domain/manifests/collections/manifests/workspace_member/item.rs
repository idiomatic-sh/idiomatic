//! The `workspace_member` relation of the language: each package a workspace holds.

use crate::domain::links::types::ProjectRows;
use crate::domain::manifests::interface::RowReaders;
use crate::domain::packages::interface::Packages as _;
use core::convert::identity;

use crate::domain::packages::types::{Analysis, Located};

/// The reader the `ryo_language::reads!` below binds the `workspace_member` relation's rows to.
pub(crate) struct WorkspaceMemberItem<R>(pub(crate) core::marker::PhantomData<R>);

// A manifest Cargo refused declares nothing, so what it would have said is missing, unless it was refused as in no workspace,
// which is what this relation says of it: no row; a manifest the run does not list is numbered after the files it lists.
ryo_language::reads! {
    WorkspaceMemberItem<R: RowReaders> => ryo_language::WorkspaceMember, manifests(ProjectRows<R>) |input, symbols|
    model located: Located = (input.derived.facts.located.as_ref()) {
        given packages = input.derived.readers.packages();
        each (&located.packages.refused) as refused {
            when identity(packages.refused_membership(refused)) {
                Analysis::Unanalyzed => {
                    partial packages.refusal_cause(refused).to_string() => ryo_language::Missing::Any;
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
