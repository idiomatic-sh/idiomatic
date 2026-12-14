//! The repository packages selected by each workspace's globs.

use crate::domain::links::types::Linked;
use crate::domain::packages::types::PackageView;

/// Answers the `workspace-member` rows of the repository's TypeScript manifests and files.
pub(crate) struct WorkspaceMemberItem;

ryo_language::reads! {
    WorkspaceMemberItem => ryo_language::WorkspaceMember, manifests(Linked) |input, _symbols|
    model view: PackageView<'_> = (Some(PackageView::from(input))) {
        each (&view.packages.refused) as refused {
            partial refused.reason.as_ref() => ryo_language::Missing::Any;
        }
        each (&Vec::<ryo_language::WorkspaceMemberRow>::from(*view)) as membership {
            row { workspace: value(membership.workspace), package: value(membership.package) }
        }
    }
}
