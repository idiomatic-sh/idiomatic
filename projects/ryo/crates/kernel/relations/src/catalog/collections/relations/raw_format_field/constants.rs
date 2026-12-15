//! Rule-language spellings of this relation and its columns.
use super::item::Declaration;
use crate::catalog::collections::relations::interface::RelationDeclaration;
use crate::catalog::interface::RelationsItem;
use crate::catalog::{constants, types as catalog_types};
use crate::catalog::{
    schema::RawFormatFieldColumn,
    types::{NameRef, Relation},
};

/// Identity paired with this spelling in the catalog.
pub(crate) const ID: Relation = Declaration::ID;

/// The relation spelling accepted in queries and printed in listings.
pub(crate) const NAME: NameRef<'static> = catalog_types::wrap_name_ref("raw-format-field");

/// The spelling of one typed column.
pub(crate) const fn column_name(
    column: <<Declaration as RelationDeclaration>::Item as RelationsItem>::Column,
) -> NameRef<'static> {
    match column {
        RawFormatFieldColumn::Id => constants::ID,
        RawFormatFieldColumn::Segment => constants::SEGMENT,
        RawFormatFieldColumn::SegmentOrdinal => constants::SEGMENT_ORDINAL,
        RawFormatFieldColumn::Ordinal => constants::ORDINAL,
        RawFormatFieldColumn::SegmentFieldOrdinal => {
            catalog_types::wrap_name_ref("segment-field-ordinal")
        }
        RawFormatFieldColumn::ArgumentKind => constants::ARGUMENT_KIND,
        RawFormatFieldColumn::MappingKey => constants::MAPPING_KEY,
        RawFormatFieldColumn::Conversion => constants::CONVERSION,
        RawFormatFieldColumn::WidthMode => constants::WIDTH_MODE,
        RawFormatFieldColumn::PrecisionMode => constants::PRECISION_MODE,
        RawFormatFieldColumn::File => constants::FILE,
        RawFormatFieldColumn::Span => constants::SPAN,
        RawFormatFieldColumn::Flags => constants::FLAGS,
    }
}
