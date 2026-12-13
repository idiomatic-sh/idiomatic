//! The repository packages selected by each workspace's globs.

use crate::domain::manifests::interface::{ProjectRows, RowReaders};
use crate::domain::packages::interface::Packages as _;
use crate::domain::packages::types::PackageProjection;

/// Answers the `workspace-member` rows of the repository's TypeScript manifests and files.
pub(crate) struct WorkspaceMemberItem<R>(pub(crate) core::marker::PhantomData<fn() -> R>);

ryo_language::reads! {
    WorkspaceMemberItem<R: RowReaders> => ryo_language::WorkspaceMember, manifests(ProjectRows<R>) |input, _symbols|
    model projection: PackageProjection<ryo_language::WorkspaceMemberRow> = (Some(input.derived.readers.packages().projected(
        &input.derived.linked.packages,
        input.derived.readers.packages().members(input.request.files, &input.derived.linked.packages),
    ))) {
        each (&projection.refused) as refused {
            partial refused.reason.as_ref() => ryo_language::Missing::Any;
        }
        each (&projection.rows) as membership {
            row { workspace: value(membership.workspace), package: value(membership.package) }
        }
    }
}
