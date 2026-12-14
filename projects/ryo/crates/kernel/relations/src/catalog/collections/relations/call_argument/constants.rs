//! Rule-language spellings of this relation and its columns.

use super::item::Declaration;
use crate::catalog::collections::relations::interface::RelationDeclaration;
use crate::catalog::constants;
use crate::catalog::interface::RelationsItem;
use crate::catalog::types::CallArgumentColumn;
use crate::catalog::types::{NameRef, wrap_name_ref};

/// Identity paired with this spelling in the catalog.
pub(crate) const ID: crate::catalog::types::Relation = Declaration::ID;

/// The relation spelling accepted in queries and printed in listings.
pub(crate) const NAME: NameRef<'static> = wrap_name_ref("call-argument");

/// The spelling of one typed column.
pub(crate) const fn column_name(
    column: <<Declaration as RelationDeclaration>::Item as RelationsItem>::Column,
) -> NameRef<'static> {
    match column {
        CallArgumentColumn::Call => wrap_name_ref("call"),
        CallArgumentColumn::Position => wrap_name_ref("position"),
        CallArgumentColumn::Expression => wrap_name_ref("expression"),
        CallArgumentColumn::Passes => wrap_name_ref("passes"),
        CallArgumentColumn::File => constants::FILE,
        CallArgumentColumn::Span => constants::SPAN,
    }
}
