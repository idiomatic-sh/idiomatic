//! Rule-language spellings of this relation and its columns.

use super::item::ScopeColumn;
use crate::catalog::constants;
use crate::catalog::types::NameRef;

/// The relation spelling accepted in queries and printed in listings.
pub(crate) const NAME: NameRef<'static> = constants::SCOPE;

/// The spelling of one typed column.
pub(crate) const fn column_name(column: ScopeColumn) -> NameRef<'static> {
    match column {
        ScopeColumn::Parent => constants::PARENT,
        ScopeColumn::Child => constants::CHILD,
        ScopeColumn::File => constants::FILE,
        ScopeColumn::Span => constants::SPAN,
    }
}
