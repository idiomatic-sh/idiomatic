//! The `file_package` relation of the language: the package each file of the repository belongs to, the innermost one whose
//! directory holds it.

use crate::domain::links::interface::Links as _;
use crate::domain::links::service::LinksService;
use crate::domain::links::types::{Linked, Packaged};
use crate::domain::package_index::interface::{BuildIndex as _, PackageIndex as _};
use crate::domain::package_index::service::PackageIndexService;
use crate::domain::packages::interface::Packages as _;
use crate::domain::packages::service::PackagesService;

/// The reader the `ryo_language::reads!` below binds the `file_package` relation's rows to.
pub(crate) struct FilePackageItem;

// A manifest Cargo refused declares nothing, so the files it would have held are missing.
ryo_language::reads! {
    FilePackageItem => ryo_language::FilePackage, manifests(Linked) |input, symbols, kit|
    model packaged: Packaged = (input.derived.packages.as_ref().map(|packages| {
        let files = input.request.files;
        let indexed = PackageIndexService.builder(kit.clone())
            .build(files, &packages.outputs, &packages.roots);
        LinksService.packaged_in(files, packages, indexed)
    })) {
        each (&packaged.refused) as refused {
            partial PackagesService.refusal_cause(refused).to_string() => ryo_language::Missing::Any;
        }
        each (&packaged.files) as placed {
            given package = packaged.listed.get(&placed.package).copied()?;
            row {
                path: value(LinksService.file_id(placed.place)),
                package: value(package),
            }
        }
    }
}
