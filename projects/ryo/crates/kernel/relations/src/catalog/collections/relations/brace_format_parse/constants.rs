//! Rule-language spellings of this relation and its columns.

use super::item::Declaration;
use crate::catalog::collections::relations::interface::RelationDeclaration;
use crate::catalog::constants;
use crate::catalog::interface::RelationsItem;
use crate::catalog::types::BraceFormatParseColumn;
use crate::catalog::types::{NameRef, wrap_name_ref};

/// Identity paired with this spelling in the catalog.
pub(crate) const ID: crate::catalog::types::Relation = Declaration::ID;

/// The relation spelling accepted in queries and printed in listings.
pub(crate) const NAME: NameRef<'static> = wrap_name_ref("brace-format-parse");

/// The spelling of one typed column.
pub(crate) const fn column_name(
    column: <<Declaration as RelationDeclaration>::Item as RelationsItem>::Column,
) -> NameRef<'static> {
    match column {
        BraceFormatParseColumn::Id => constants::ID,
        BraceFormatParseColumn::Representation => constants::REPRESENTATION,
        BraceFormatParseColumn::Outcome => constants::OUTCOME,
        BraceFormatParseColumn::ErrorCategory => constants::ERROR_CATEGORY,
        BraceFormatParseColumn::AutomaticCount => wrap_name_ref("automatic-count"),
        BraceFormatParseColumn::IndexedCount => wrap_name_ref("indexed-count"),
        BraceFormatParseColumn::KeywordCount => wrap_name_ref("keyword-count"),
        BraceFormatParseColumn::NestedFieldCount => wrap_name_ref("nested-field-count"),
        BraceFormatParseColumn::File => constants::FILE,
        BraceFormatParseColumn::Span => constants::SPAN,
    }
}
