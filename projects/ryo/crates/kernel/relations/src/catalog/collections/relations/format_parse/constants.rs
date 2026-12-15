//! Rule-language spellings of this relation and its columns.
use super::item::Declaration;
use crate::catalog::collections::relations::interface::RelationDeclaration;
use crate::catalog::interface::RelationsItem;
use crate::catalog::{constants, types as catalog_types};
use crate::catalog::{
    schema::FormatParseColumn,
    types::{NameRef, Relation},
};

/// Identity paired with this spelling in the catalog.
pub(crate) const ID: Relation = Declaration::ID;

/// The relation spelling accepted in queries and printed in listings.
pub(crate) const NAME: NameRef<'static> = catalog_types::wrap_name_ref("format-parse");

/// The spelling of one typed column.
pub(crate) const fn column_name(
    column: <<Declaration as RelationDeclaration>::Item as RelationsItem>::Column,
) -> NameRef<'static> {
    match column {
        FormatParseColumn::Id => constants::ID,
        FormatParseColumn::Dialect => constants::DIALECT,
        FormatParseColumn::Representation => constants::REPRESENTATION,
        FormatParseColumn::Outcome => constants::OUTCOME,
        FormatParseColumn::ErrorCategory => constants::ERROR_CATEGORY,
        FormatParseColumn::ErrorCharacter => constants::ERROR_CHARACTER,
        FormatParseColumn::ErrorIndex => constants::ERROR_INDEX,
        FormatParseColumn::PositionalConsumption => constants::POSITIONAL_CONSUMPTION,
        FormatParseColumn::MappingPresent => constants::MAPPING_PRESENT,
        FormatParseColumn::DynamicWidth => constants::DYNAMIC_WIDTH,
        FormatParseColumn::DynamicPrecision => constants::DYNAMIC_PRECISION,
        FormatParseColumn::File => constants::FILE,
        FormatParseColumn::Span => constants::SPAN,
    }
}
