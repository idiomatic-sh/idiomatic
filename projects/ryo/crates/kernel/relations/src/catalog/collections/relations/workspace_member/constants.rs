//! Rule-language spellings of this relation and its columns.

use crate::catalog::constants;
use crate::catalog::types::WorkspaceMemberColumn;
use crate::catalog::types::{NameRef, wrap_name_ref};

/// The relation spelling accepted in queries and printed in listings.
pub(crate) const NAME: NameRef<'static> = wrap_name_ref("workspace-member");

/// The spelling of one typed column.
pub(crate) const fn column_name(column: WorkspaceMemberColumn) -> NameRef<'static> {
    match column {
        WorkspaceMemberColumn::Workspace => wrap_name_ref("workspace"),
        WorkspaceMemberColumn::Package => constants::PACKAGE,
    }
}
