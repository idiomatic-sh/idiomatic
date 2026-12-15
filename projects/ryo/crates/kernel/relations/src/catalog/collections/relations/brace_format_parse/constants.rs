//! Rule-language spellings of this relation and its columns.
use super::item::Declaration;
use crate::catalog::collections::relations::interface::RelationDeclaration;
use crate::catalog::interface::RelationsItem;
use crate::catalog::{constants, types as catalog_types};
use crate::catalog::{
    schema::BraceFormatParseColumn,
    types::{NameRef, Relation},
};

/// Identity paired with this spelling in the catalog.
pub(crate) const ID: Relation = Declaration::ID;

/// The relation spelling accepted in queries and printed in listings.
pub(crate) const NAME: NameRef<'static> = catalog_types::wrap_name_ref("brace-format-parse");

/// The spelling of one typed column.
pub(crate) const fn column_name(
    column: <<Declaration as RelationDeclaration>::Item as RelationsItem>::Column,
) -> NameRef<'static> {
    match column {
        BraceFormatParseColumn::Id => constants::ID,
        BraceFormatParseColumn::Representation => constants::REPRESENTATION,
        BraceFormatParseColumn::Outcome => constants::OUTCOME,
        BraceFormatParseColumn::ErrorCategory => constants::ERROR_CATEGORY,
        BraceFormatParseColumn::AutomaticCount => catalog_types::wrap_name_ref("automatic-count"),
        BraceFormatParseColumn::IndexedCount => catalog_types::wrap_name_ref("indexed-count"),
        BraceFormatParseColumn::KeywordCount => catalog_types::wrap_name_ref("keyword-count"),
        BraceFormatParseColumn::NestedFieldCount => {
            catalog_types::wrap_name_ref("nested-field-count")
        }
        BraceFormatParseColumn::File => constants::FILE,
        BraceFormatParseColumn::Span => constants::SPAN,
    }
}
