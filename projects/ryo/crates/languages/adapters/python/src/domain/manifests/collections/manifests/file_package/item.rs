//! The `file_package` relation of the language: the package each file of the repository belongs to, the one whose directory is the
//! nearest above it.

use crate::domain::links::types::Linked;

use crate::domain::packages::constants::MISSING_PROJECTION;

/// Answers the `file-package` rows of the repository's Python manifests and files.
pub(crate) struct FilePackageItem;

// A manifest the tool refused declares nothing, so the files it would have held are missing.
ryo_language::reads! {
    FilePackageItem => ryo_language::FilePackage, manifests(Linked) |input, symbols|
    model linked: Linked = (Some(input.derived)) {
        each (linked.placements.is_none().then_some(MISSING_PROJECTION)) as reason {
            partial reason => ryo_language::Missing::Any;
        }
        each (linked.placements.as_ref()) as wired {
            each (&wired.refused) as refused {
                partial refused.0 => ryo_language::Missing::Any;
            }
            each (&wired.rows) as placed {
                row { path: value(placed.path), package: value(placed.package) }
            }
        }
    }
}
