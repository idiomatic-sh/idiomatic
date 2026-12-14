//! Rule-language spellings of this relation and its columns.

use crate::catalog::constants;
use crate::catalog::types::ProjectNamespaceMembershipColumn;
use crate::catalog::types::{NameRef, wrap_name_ref};

/// The relation spelling accepted in queries and printed in listings.
pub(crate) const NAME: NameRef<'static> = wrap_name_ref("project-namespace-membership");

/// The spelling of one typed column.
pub(crate) const fn column_name(column: ProjectNamespaceMembershipColumn) -> NameRef<'static> {
    match column {
        ProjectNamespaceMembershipColumn::File => constants::FILE,
        ProjectNamespaceMembershipColumn::Root => constants::ROOT,
        ProjectNamespaceMembershipColumn::Path => constants::PATH,
        ProjectNamespaceMembershipColumn::Membership => wrap_name_ref("membership"),
        ProjectNamespaceMembershipColumn::Kind => constants::KIND,
    }
}
