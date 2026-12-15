//! Rule-language spellings of this relation and its columns.
use super::item::Declaration;
use crate::catalog::collections::relations::interface::RelationDeclaration;
use crate::catalog::interface::RelationsItem;
use crate::catalog::{constants, types as catalog_types};
use crate::catalog::{
    schema::NumericLiteralColumn,
    types::{NameRef, Relation},
};

/// Identity paired with this spelling in the catalog.
pub(crate) const ID: Relation = Declaration::ID;

/// The relation spelling accepted in queries and printed in listings.
pub(crate) const NAME: NameRef<'static> = catalog_types::wrap_name_ref("numeric-literal");

/// The spelling of one typed column.
pub(crate) const fn column_name(
    column: <<Declaration as RelationDeclaration>::Item as RelationsItem>::Column,
) -> NameRef<'static> {
    match column {
        NumericLiteralColumn::Id => constants::ID,
        NumericLiteralColumn::Kind => constants::KIND,
        NumericLiteralColumn::Value => constants::VALUE,
        NumericLiteralColumn::ExactDigits => catalog_types::wrap_name_ref("exact-digits"),
        NumericLiteralColumn::File => constants::FILE,
        NumericLiteralColumn::Span => constants::SPAN,
    }
}
