//! The `file_package` relation of the language: the package each file of the repository belongs to, the innermost one whose
//! directory holds it.

use crate::domain::links::types::Linked;
use crate::domain::packages::types::Cause;
use crate::domain::packages::types::Located;
use ryo_language::FileId;

/// The reader the `ryo_language::reads!` below binds the `file_package` relation's rows to.
pub(crate) struct FilePackageItem;

// A manifest Cargo refused declares nothing, so the files it would have held are missing.
ryo_language::reads! {
    FilePackageItem => ryo_language::FilePackage, manifests(Linked) |input, symbols|
    model located: Located = (input.derived.located.as_ref()) {
        each (&located.packages.refused) as refused {
            partial Cause::from(refused).to_string() => ryo_language::Missing::Any;
        }
        each (&input.derived.placement) as placed {
            given listed = located.listed.as_ref()?;
            given package = listed.get(&placed.package).copied()?;
            row {
                path: value(FileId::from(placed.place)),
                package: value(package),
            }
        }
    }
}
