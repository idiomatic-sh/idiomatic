//! Rule-language spellings of this relation and its columns.
use super::item::Declaration;
use crate::catalog::collections::relations::interface::RelationDeclaration;
use crate::catalog::interface::RelationsItem;
use crate::catalog::{constants, types as catalog_types};
use crate::catalog::{
    schema::CallArgumentColumn,
    types::{NameRef, Relation},
};

/// Identity paired with this spelling in the catalog.
pub(crate) const ID: Relation = Declaration::ID;

/// The relation spelling accepted in queries and printed in listings.
pub(crate) const NAME: NameRef<'static> = catalog_types::wrap_name_ref("call-argument");

/// The spelling of one typed column.
pub(crate) const fn column_name(
    column: <<Declaration as RelationDeclaration>::Item as RelationsItem>::Column,
) -> NameRef<'static> {
    match column {
        CallArgumentColumn::Call => catalog_types::wrap_name_ref("call"),
        CallArgumentColumn::Position => catalog_types::wrap_name_ref("position"),
        CallArgumentColumn::Expression => catalog_types::wrap_name_ref("expression"),
        CallArgumentColumn::Passes => catalog_types::wrap_name_ref("passes"),
        CallArgumentColumn::File => constants::FILE,
        CallArgumentColumn::Span => constants::SPAN,
    }
}
