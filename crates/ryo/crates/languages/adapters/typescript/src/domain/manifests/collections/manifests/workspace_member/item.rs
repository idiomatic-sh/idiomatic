//! The repository packages selected by each workspace's globs.

use crate::domain::links::interface::Links as _;
use crate::domain::links::service::LinksService;
use crate::domain::links::types::Linked;
use crate::domain::packages::interface::Packages as _;
use crate::domain::packages::service::PackagesService;
use crate::domain::packages::types::PackageProjection;

/// Answers the `workspace-member` rows of the repository's TypeScript manifests and files.
pub(crate) struct WorkspaceMemberItem;

ryo_language::reads! {
    WorkspaceMemberItem => ryo_language::WorkspaceMember, manifests(Linked) |input, _symbols|
    model projection: PackageProjection<ryo_language::WorkspaceMemberRow> = (Some(PackagesService.projected(
        LinksService.packages_in(input),
        PackagesService.members(&input.request.files, LinksService.packages_in(input)),
    ))) {
        each (&projection.refused) as refused {
            partial refused.reason.as_ref() => ryo_language::Missing::Any;
        }
        each (&projection.rows) as membership {
            row { workspace: value(membership.workspace), package: value(membership.package) }
        }
    }
}
