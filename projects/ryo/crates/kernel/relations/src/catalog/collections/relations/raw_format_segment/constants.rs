//! Rule-language spellings of this relation and its columns.
use super::item::Declaration;
use crate::catalog::collections::relations::interface::RelationDeclaration;
use crate::catalog::interface::RelationsItem;
use crate::catalog::{constants, types as catalog_types};
use crate::catalog::{
    schema::RawFormatSegmentColumn,
    types::{NameRef, Relation},
};

/// Identity paired with this spelling in the catalog.
pub(crate) const ID: Relation = Declaration::ID;

/// The relation spelling accepted in queries and printed in listings.
pub(crate) const NAME: NameRef<'static> = catalog_types::wrap_name_ref("raw-format-segment");

/// The spelling of one typed column.
pub(crate) const fn column_name(
    column: <<Declaration as RelationDeclaration>::Item as RelationsItem>::Column,
) -> NameRef<'static> {
    match column {
        RawFormatSegmentColumn::Id => constants::ID,
        RawFormatSegmentColumn::Segment => constants::SEGMENT,
        RawFormatSegmentColumn::SegmentOrdinal => constants::SEGMENT_ORDINAL,
        RawFormatSegmentColumn::Dialect => constants::DIALECT,
        RawFormatSegmentColumn::Outcome => constants::OUTCOME,
        RawFormatSegmentColumn::ErrorCategory => constants::ERROR_CATEGORY,
        RawFormatSegmentColumn::ErrorCharacter => constants::ERROR_CHARACTER,
        RawFormatSegmentColumn::ErrorIndex => constants::ERROR_INDEX,
        RawFormatSegmentColumn::PositionalConsumption => constants::POSITIONAL_CONSUMPTION,
        RawFormatSegmentColumn::MappingPresent => constants::MAPPING_PRESENT,
        RawFormatSegmentColumn::DynamicWidth => constants::DYNAMIC_WIDTH,
        RawFormatSegmentColumn::DynamicPrecision => constants::DYNAMIC_PRECISION,
        RawFormatSegmentColumn::File => constants::FILE,
        RawFormatSegmentColumn::Span => constants::SPAN,
    }
}
