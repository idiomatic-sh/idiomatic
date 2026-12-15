//! Rule-language spellings of this relation and its columns.
use super::item::Declaration;
use crate::catalog::collections::relations::interface::RelationDeclaration;
use crate::catalog::interface::RelationsItem;
use crate::catalog::{constants, types as catalog_types};
use crate::catalog::{
    schema::SourceLocationColumn,
    types::{NameRef, Relation},
};

/// Identity paired with this spelling in the catalog.
pub(crate) const ID: Relation = Declaration::ID;

/// The relation spelling accepted in queries and printed in listings.
pub(crate) const NAME: NameRef<'static> = catalog_types::wrap_name_ref("source-location");

/// The spelling of one typed column.
pub(crate) const fn column_name(
    column: <<Declaration as RelationDeclaration>::Item as RelationsItem>::Column,
) -> NameRef<'static> {
    match column {
        SourceLocationColumn::Id => constants::ID,
        SourceLocationColumn::File => constants::FILE,
        SourceLocationColumn::Span => constants::SPAN,
        SourceLocationColumn::StartLine => catalog_types::wrap_name_ref("start-line"),
        SourceLocationColumn::EndLine => catalog_types::wrap_name_ref("end-line"),
        SourceLocationColumn::StartByte => catalog_types::wrap_name_ref("start-byte"),
        SourceLocationColumn::EndByte => catalog_types::wrap_name_ref("end-byte"),
        SourceLocationColumn::StartColumn => catalog_types::wrap_name_ref("start-column"),
        SourceLocationColumn::EndColumn => catalog_types::wrap_name_ref("end-column"),
    }
}
