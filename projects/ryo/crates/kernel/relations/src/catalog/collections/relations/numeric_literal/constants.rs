//! Rule-language spellings of this relation and its columns.

use super::item::Declaration;
use crate::catalog::collections::relations::interface::RelationDeclaration;
use crate::catalog::constants;
use crate::catalog::interface::RelationsItem;
use crate::catalog::types::NumericLiteralColumn;
use crate::catalog::types::{NameRef, wrap_name_ref};

/// Identity paired with this spelling in the catalog.
pub(crate) const ID: crate::catalog::types::Relation = Declaration::ID;

/// The relation spelling accepted in queries and printed in listings.
pub(crate) const NAME: NameRef<'static> = wrap_name_ref("numeric-literal");

/// The spelling of one typed column.
pub(crate) const fn column_name(
    column: <<Declaration as RelationDeclaration>::Item as RelationsItem>::Column,
) -> NameRef<'static> {
    match column {
        NumericLiteralColumn::Id => constants::ID,
        NumericLiteralColumn::Kind => constants::KIND,
        NumericLiteralColumn::Value => constants::VALUE,
        NumericLiteralColumn::ExactDigits => wrap_name_ref("exact-digits"),
        NumericLiteralColumn::File => constants::FILE,
        NumericLiteralColumn::Span => constants::SPAN,
    }
}
