//! The `workspace_member` relation of the language: each module a `go.work` uses, by the directories it lists.

use crate::domain::links::interface::Links as _;
use crate::domain::links::service::LinksService;
use crate::domain::links::types::Linked;
use crate::domain::modules::interface::Modules as _;
use crate::domain::modules::service::ModulesService;
use crate::domain::modules::types::{Wired, WorkspaceMembership};
use ryo_language::{Missing, WorkspaceMember};

/// The reader the `project` contract hands the `workspace_member` relation to, which reads its rows from the repository's manifests.
pub(crate) struct WorkspaceMemberItem;

// A manifest the tool refused declares nothing, so what it would have said is missing.
ryo_language::reads! {
    WorkspaceMemberItem => WorkspaceMember, manifests(Linked) |input, symbols|
    model wired: Wired<WorkspaceMembership> = (Some(ModulesService.holdings_in(&input.request.files, LinksService.modules_in(input)))) {
        each (&wired.refused) as refused {
            partial refused.0 => Missing::Any;
        }
        each (&wired.rows) as holding {
            row { workspace: value(holding.workspace), package: value(holding.module) }
        }
    }
}
