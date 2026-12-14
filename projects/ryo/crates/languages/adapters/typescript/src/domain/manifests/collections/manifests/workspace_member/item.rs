//! The repository packages selected by each workspace's globs.

use crate::domain::links::types::Linked;
use crate::domain::packages::interface::PackageRowsServicePort as _;

/// Answers the `workspace-member` rows of the repository's TypeScript manifests and files.
pub(crate) struct WorkspaceMemberItem;

ryo_language::reads! {
    WorkspaceMemberItem => ryo_language::WorkspaceMember, manifests(Linked) |input, _symbols|
    model linked: Linked = (Some(input.derived)) {
        each (&linked.packages.refused) as refused {
            partial refused.reason.as_ref() => ryo_language::Missing::Any;
        }
        each (&linked.members(input.request.files)) as membership {
            row { workspace: value(membership.workspace), package: value(membership.package) }
        }
    }
}
