//! The `file_package` relation of the language: the package each file of the repository belongs to, the innermost one whose
//! directory holds it.

use crate::domain::links::interface::Links as _;
use crate::domain::links::service::LinksService;
use crate::domain::links::types::{Linked, Packaged};
use crate::domain::packages::interface::Packages as _;
use crate::domain::packages::service::PackagesService;

/// The reader the `ryo_language::reads!` below binds the `file_package` relation's rows to.
pub(crate) struct FilePackageItem;

// A manifest Cargo refused declares nothing, so the files it would have held are missing.
ryo_language::reads! {
    FilePackageItem => ryo_language::FilePackage, manifests(Linked) |input, symbols|
    model packaged: Packaged = (input.derived.packages.as_ref().map(|_| &input.derived.placement)) {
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
