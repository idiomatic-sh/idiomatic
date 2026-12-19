//! Files belong to the nearest enclosing package manifest.

use crate::domain::links::types::Linked;
use crate::domain::packages::types::PackageView;
use ryo_language::FilePackage;
use ryo_language::FilePackageRow;
use ryo_language::Missing;

/// Answers the `file-package` rows of the repository's TypeScript manifests and files.
pub(crate) struct FilePackageItem;

ryo_language::reads! {
    FilePackageItem => FilePackage, manifests(Linked) |input, _symbols, _kit, _worker|
    model view: PackageView<'_> = (Some(PackageView::from(input))) {
        each (&view.packages.refused) as refused {
            partial refused.reason.as_ref() => Missing::Any;
        }
        each (&Vec::<FilePackageRow>::from(*view)) as ownership {
            row { path: value(ownership.path), package: value(ownership.package) }
        }
    }
}
