//! Rule-language spellings of this relation and its columns.

use super::item::Declaration;
use crate::catalog::collections::relations::interface::RelationDeclaration;
use crate::catalog::constants;
use crate::catalog::interface::RelationsItem;
use crate::catalog::types::BraceFormatFieldColumn;
use crate::catalog::types::{NameRef, wrap_name_ref};

/// Identity paired with this spelling in the catalog.
pub(crate) const ID: crate::catalog::types::Relation = Declaration::ID;

/// The relation spelling accepted in queries and printed in listings.
pub(crate) const NAME: NameRef<'static> = wrap_name_ref("brace-format-field");

/// The spelling of one typed column.
pub(crate) const fn column_name(
    column: <<Declaration as RelationDeclaration>::Item as RelationsItem>::Column,
) -> NameRef<'static> {
    match column {
        BraceFormatFieldColumn::Id => constants::ID,
        BraceFormatFieldColumn::Ordinal => constants::ORDINAL,
        BraceFormatFieldColumn::Context => constants::CONTEXT,
        BraceFormatFieldColumn::ParentOrdinal => constants::PARENT_ORDINAL,
        BraceFormatFieldColumn::SelectorKind => wrap_name_ref("selector-kind"),
        BraceFormatFieldColumn::SelectorIndex => wrap_name_ref("selector-index"),
        BraceFormatFieldColumn::IndexOverflow => wrap_name_ref("index-overflow"),
        BraceFormatFieldColumn::SelectorName => wrap_name_ref("selector-name"),
        BraceFormatFieldColumn::File => constants::FILE,
        BraceFormatFieldColumn::Span => constants::SPAN,
    }
}
