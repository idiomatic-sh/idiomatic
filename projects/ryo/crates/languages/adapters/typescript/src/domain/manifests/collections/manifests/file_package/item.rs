//! Files belong to the nearest enclosing package manifest.

use crate::domain::links::types::Linked;
use crate::domain::manifests::interface::RowReaders;
use crate::domain::packages::interface::Packages as _;
use crate::domain::packages::types::PackageProjection;

/// Answers the `file-package` rows of the repository's TypeScript manifests and files.
pub(crate) struct FilePackageItem<R>(pub(crate) core::marker::PhantomData<R>);

ryo_language::reads! {
    FilePackageItem<R: RowReaders> => ryo_language::FilePackage, manifests(Linked) |input, _symbols, readers|
    model projection: PackageProjection<ryo_language::FilePackageRow> = (Some(readers.packages().projected(
        &input.derived.packages,
        readers.packages().ownership(input.request.files, &input.derived.packages),
    ))) {
        each (&projection.refused) as refused {
            partial refused.reason.as_ref() => ryo_language::Missing::Any;
        }
        each (&projection.rows) as ownership {
            row { path: value(ownership.path), package: value(ownership.package) }
        }
    }
}
