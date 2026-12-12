//! The `workspace_member` relation of the language: each package a `uv` workspace holds, by the patterns of its members less those of
//! its exclusions.

use crate::domain::links::interface::Links as _;
use crate::domain::links::service::LinksService;
use crate::domain::links::types::Linked;
use crate::domain::packages::interface::{Packages as _, ReadPackages as _};
use crate::domain::packages::service::PackagesService;

use crate::domain::packages::types::{Wired, WorkspaceMembership};

/// Answers the `workspace-member` rows of the repository's Python manifests and files.
pub(crate) struct WorkspaceMemberItem;

// A manifest the tool refused declares nothing, so what it would have said is missing.
ryo_language::reads! {
    WorkspaceMemberItem => ryo_language::WorkspaceMember, manifests(Linked) |input, symbols, kit|
    model wired: Wired<WorkspaceMembership> = (Some(PackagesService.reader(kit).holdings_in(input.request.files, LinksService.packages_in(input)))) {
        each (&wired.refused) as refused {
            partial refused.0 => ryo_language::Missing::Any;
        }
        each (&wired.rows) as holding {
            row { workspace: value(holding.workspace), package: value(holding.package) }
        }
    }
}
