//! Rule-language spellings of this relation and its columns.

use super::item::Schema;
use crate::catalog::constants;
use crate::catalog::interface::RelationsItem;
use crate::catalog::types::ModuleIdentityColumn;
use crate::catalog::types::{NameRef, wrap_name_ref};

/// The relation spelling accepted in queries and printed in listings.
pub(crate) const NAME: NameRef<'static> = wrap_name_ref("module-identity");

/// The spelling of one typed column.
pub(crate) const fn column_name(column: <Schema as RelationsItem>::Column) -> NameRef<'static> {
    match column {
        ModuleIdentityColumn::File => constants::FILE,
        ModuleIdentityColumn::Path => constants::PATH,
        ModuleIdentityColumn::ModuleName => wrap_name_ref("module-name"),
        ModuleIdentityColumn::PackageName => wrap_name_ref("package-name"),
        ModuleIdentityColumn::PackageRootName => wrap_name_ref("package-root-name"),
    }
}
