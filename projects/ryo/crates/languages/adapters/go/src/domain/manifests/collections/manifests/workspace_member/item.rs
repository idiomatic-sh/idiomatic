//! The `workspace_member` relation of the language: each module a `go.work` uses, by the directories it lists.

use crate::domain::links::types::Linked;
use crate::domain::manifests::types::ManifestModules as _;
use crate::domain::modules::interface::ModuleProjection as _;
use crate::domain::modules::types::{Wired, WorkspaceMembership};
use ryo_language::{Missing, WorkspaceMember};

/// The reader the `project` contract hands the `workspace_member` relation to, which reads its rows from the repository's manifests.
pub(crate) struct WorkspaceMemberItem;

// A manifest the tool refused declares nothing, so what it would have said is missing.
ryo_language::reads! {
    WorkspaceMemberItem => WorkspaceMember, manifests(Linked) |input, symbols|
    model wired: Wired<WorkspaceMembership> = (Some(Self::MODULES.holdings_in(&input.derived.modules, input.request.files))) {
        each (&wired.refused) as refused {
            partial refused.0 => Missing::Any;
        }
        each (&wired.rows) as holding {
            row { workspace: value(holding.workspace), package: value(holding.module) }
        }
    }
}
