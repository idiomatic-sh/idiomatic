//! Rule-language spellings of this relation and its columns.
use super::item::Declaration;
use crate::catalog::collections::relations::interface::RelationDeclaration;
use crate::catalog::interface::RelationsItem;
use crate::catalog::{constants, types as catalog_types};
use crate::catalog::{
    schema::EntryColumn,
    types::{NameRef, Relation},
};

/// Identity paired with this spelling in the catalog.
pub(crate) const ID: Relation = Declaration::ID;

/// The relation spelling accepted in queries and printed in listings.
pub(crate) const NAME: NameRef<'static> = catalog_types::wrap_name_ref("entry");

/// The spelling of one typed column.
pub(crate) const fn column_name(
    column: <<Declaration as RelationDeclaration>::Item as RelationsItem>::Column,
) -> NameRef<'static> {
    match column {
        EntryColumn::Decoded => constants::DECODED,
        EntryColumn::Key => constants::KEY,
        EntryColumn::Kind => constants::KIND,
        EntryColumn::Occurrence => constants::OCCURRENCE,
        EntryColumn::Ordinal => constants::ORDINAL,
        EntryColumn::Owner => constants::OWNER,
        EntryColumn::File => constants::FILE,
        EntryColumn::Span => constants::SPAN,
        EntryColumn::Text => constants::TEXT,
        EntryColumn::Boolean => constants::BOOLEAN,
        EntryColumn::Integer => constants::INTEGER,
        EntryColumn::Float => constants::FLOAT,
        EntryColumn::Datetime => constants::DATETIME,
        EntryColumn::Radix => constants::RADIX,
    }
}
