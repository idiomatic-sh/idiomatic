//! The repository packages selected by each workspace's globs.

use crate::domain::links::types::Linked;
use crate::domain::packages::types::PackageView;
use ryo_language::Missing;
use ryo_language::WorkspaceMember;
use ryo_language::WorkspaceMemberRow;

/// Answers the `workspace-member` rows of the repository's TypeScript manifests and files.
pub(crate) struct WorkspaceMemberItem;

ryo_language::reads! {
    WorkspaceMemberItem => WorkspaceMember, manifests(Linked) |input, _symbols, _kit, _worker|
    model view: PackageView<'_> = (Some(PackageView::from(input))) {
        each (&view.packages.refused) as refused {
            partial refused.reason.as_ref() => Missing::Any;
        }
        each (&Vec::<WorkspaceMemberRow>::from(*view)) as membership {
            row { workspace: value(membership.workspace), package: value(membership.package) }
        }
    }
}
