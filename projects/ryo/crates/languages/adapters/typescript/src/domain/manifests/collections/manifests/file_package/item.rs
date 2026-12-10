//! Files belong to the nearest enclosing package manifest.

use crate::domain::links::interface::Links as _;
use crate::domain::links::service::LinksService;
use crate::domain::links::types::Linked;
use crate::domain::packages::interface::Packages as _;
use crate::domain::packages::service::PackagesService;
use crate::domain::packages::types::PackageProjection;

/// Answers the `file-package` rows of the repository's TypeScript manifests and files.
pub(crate) struct FilePackageItem;

ryo_language::reads! {
    FilePackageItem => ryo_language::FilePackage, manifests(Linked) |input, _symbols|
    model projection: PackageProjection<ryo_language::FilePackageRow> = (Some(PackagesService.projected(
        LinksService.packages_in(input),
        PackagesService.ownership(&input.request.files, LinksService.packages_in(input)),
    ))) {
        each (&projection.refused) as refused {
            partial refused.reason.as_ref() => ryo_language::Missing::Any;
        }
        each (&projection.rows) as ownership {
            row { path: value(ownership.path), package: value(ownership.package) }
        }
    }
}
