//! The `file_package` relation of the language: the package each file of the repository belongs to, the innermost one whose
//! directory holds it.

use crate::domain::links::interface::Links as _;
use crate::domain::links::types::ProjectRows;
use crate::domain::manifests::interface::RowReaders;
use crate::domain::packages::interface::Packages as _;
use crate::domain::packages::types::Located;

/// The reader the `ryo_language::reads!` below binds the `file_package` relation's rows to.
pub(crate) struct FilePackageItem<R>(pub(crate) core::marker::PhantomData<R>);

// A manifest Cargo refused declares nothing, so the files it would have held are missing.
ryo_language::reads! {
    FilePackageItem<R: RowReaders> => ryo_language::FilePackage, manifests(ProjectRows<R>) |input, symbols|
    model located: Located = (input.derived.facts.located.as_ref()) {
        given packages = input.derived.readers.packages();
        given links = input.derived.readers.links();
        each (&located.packages.refused) as refused {
            partial packages.refusal_cause(refused).to_string() => ryo_language::Missing::Any;
        }
        each (&input.derived.facts.placement) as placed {
            given listed = located.listed.as_ref()?;
            given package = listed.get(&placed.package).copied()?;
            row {
                path: value(links.file_id(placed.place)),
                package: value(package),
            }
        }
    }
}
