//! Files belong to the nearest enclosing package manifest.

use crate::domain::links::types::Linked;
use crate::domain::packages::types::PackageView;

/// Answers the `file-package` rows of the repository's TypeScript manifests and files.
pub(crate) struct FilePackageItem;

ryo_language::reads! {
    FilePackageItem => ryo_language::FilePackage, manifests(Linked) |input, _symbols|
    model view: PackageView<'_> = (Some(PackageView::from(input))) {
        each (&view.packages.refused) as refused {
            partial refused.reason.as_ref() => ryo_language::Missing::Any;
        }
        each (&Vec::<ryo_language::FilePackageRow>::from(*view)) as ownership {
            row { path: value(ownership.path), package: value(ownership.package) }
        }
    }
}
