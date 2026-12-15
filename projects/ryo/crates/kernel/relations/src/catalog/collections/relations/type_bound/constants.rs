//! Rule-language spellings of this relation and its columns.
use super::item::Declaration;
use crate::catalog::collections::relations::interface::RelationDeclaration;
use crate::catalog::interface::RelationsItem;
use crate::catalog::{constants, types as catalog_types};
use crate::catalog::{
    schema::TypeBoundColumn,
    types::{NameRef, Relation},
};

/// Identity paired with this spelling in the catalog.
pub(crate) const ID: Relation = Declaration::ID;

/// The relation spelling accepted in queries and printed in listings.
pub(crate) const NAME: NameRef<'static> = catalog_types::wrap_name_ref("type-bound");

/// The spelling of one typed column.
pub(crate) const fn column_name(
    column: <<Declaration as RelationDeclaration>::Item as RelationsItem>::Column,
) -> NameRef<'static> {
    match column {
        TypeBoundColumn::Occurrence => constants::OCCURRENCE,
        TypeBoundColumn::Owner => constants::OWNER,
        TypeBoundColumn::Param => catalog_types::wrap_name_ref("param"),
        TypeBoundColumn::Bound => catalog_types::wrap_name_ref("bound"),
        TypeBoundColumn::File => constants::FILE,
        TypeBoundColumn::Span => constants::SPAN,
    }
}
