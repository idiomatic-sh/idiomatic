//! Rule-language spellings of this relation and its columns.
use super::item::Declaration;
use crate::catalog::collections::relations::interface::RelationDeclaration;
use crate::catalog::interface::RelationsItem;
use crate::catalog::{constants, types as catalog_types};
use crate::catalog::{
    schema::ExpressionTypeColumn,
    types::{NameRef, Relation},
};

/// Identity paired with this spelling in the catalog.
pub(crate) const ID: Relation = Declaration::ID;

/// The relation spelling accepted in queries and printed in listings.
pub(crate) const NAME: NameRef<'static> = catalog_types::wrap_name_ref("expression-type");

/// The spelling of one typed column.
pub(crate) const fn column_name(
    column: <<Declaration as RelationDeclaration>::Item as RelationsItem>::Column,
) -> NameRef<'static> {
    match column {
        ExpressionTypeColumn::Id => constants::ID,
        ExpressionTypeColumn::Resolution => catalog_types::wrap_name_ref("resolution"),
        ExpressionTypeColumn::Type => catalog_types::wrap_name_ref("type"),
        ExpressionTypeColumn::File => constants::FILE,
        ExpressionTypeColumn::Span => constants::SPAN,
    }
}
