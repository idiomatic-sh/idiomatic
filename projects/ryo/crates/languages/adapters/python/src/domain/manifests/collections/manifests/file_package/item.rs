//! The `file_package` relation of the language: the package each file of the repository belongs to, the one whose directory is the
//! nearest above it.

use crate::domain::links::interface::Links as _;
use crate::domain::links::service::LinksService;
use crate::domain::links::types::Linked;
use crate::domain::packages::interface::{Packages as _, ReadPackages as _};
use crate::domain::packages::service::PackagesService;

use crate::domain::packages::types::{FilePlacement, Wired};

/// Answers the `file-package` rows of the repository's Python manifests and files.
pub(crate) struct FilePackageItem;

// A manifest the tool refused declares nothing, so the files it would have held are missing.
ryo_language::reads! {
    FilePackageItem => ryo_language::FilePackage, manifests(Linked) |input, symbols, kit|
    model wired: Wired<FilePlacement> = (Some(PackagesService.reader(kit).placed_in(input.request.files, LinksService.packages_in(input)))) {
        each (&wired.refused) as refused {
            partial refused.0 => ryo_language::Missing::Any;
        }
        each (&wired.rows) as placed {
            row { path: value(placed.path), package: value(placed.package) }
        }
    }
}
