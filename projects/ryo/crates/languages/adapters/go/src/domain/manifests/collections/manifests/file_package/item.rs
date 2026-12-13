//! The `file_package` relation of the language: the module each file of the repository belongs to, the one whose directory is the nearest
//! above it.

use crate::domain::links::types::Linked;
use crate::domain::manifests::types::ManifestModules as _;
use crate::domain::modules::interface::ModuleProjection as _;
use crate::domain::modules::types::{FilePlacement, Wired};
use ryo_language::{FilePackage, Missing};

/// The reader the `project` contract hands the `file_package` relation to, which reads its rows from the repository's manifests.
pub(crate) struct FilePackageItem;

// A manifest the tool refused declares nothing, so the files it would have held are missing.
ryo_language::reads! {
    FilePackageItem => FilePackage, manifests(Linked) |input, symbols|
    model wired: Wired<FilePlacement> = (Some(Self::MODULES.placed_in(&input.derived.modules, input.request.files))) {
        each (&wired.refused) as refused {
            partial refused.0 => Missing::Any;
        }
        each (&wired.rows) as placed {
            row { path: value(placed.path), package: value(placed.module) }
        }
    }
}
