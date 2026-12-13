//! Files belong to the nearest enclosing package manifest.

use crate::domain::manifests::interface::{ProjectRows, RowReaders};
use crate::domain::packages::interface::Packages as _;
use crate::domain::packages::types::PackageProjection;

/// Answers the `file-package` rows of the repository's TypeScript manifests and files.
pub(crate) struct FilePackageItem<R>(pub(crate) core::marker::PhantomData<fn() -> R>);

ryo_language::reads! {
    FilePackageItem<R: RowReaders> => ryo_language::FilePackage, manifests(ProjectRows<R>) |input, _symbols|
    model projection: PackageProjection<ryo_language::FilePackageRow> = (Some(input.derived.readers.packages().projected(
        &input.derived.linked.packages,
        input.derived.readers.packages().ownership(input.request.files, &input.derived.linked.packages),
    ))) {
        each (&projection.refused) as refused {
            partial refused.reason.as_ref() => ryo_language::Missing::Any;
        }
        each (&projection.rows) as ownership {
            row { path: value(ownership.path), package: value(ownership.package) }
        }
    }
}
