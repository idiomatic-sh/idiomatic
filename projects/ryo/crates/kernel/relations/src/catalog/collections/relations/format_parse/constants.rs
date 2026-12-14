//! Rule-language spellings of this relation and its columns.

use crate::catalog::constants;
use crate::catalog::types::FormatParseColumn;
use crate::catalog::types::{NameRef, wrap_name_ref};

/// The relation spelling accepted in queries and printed in listings.
pub(crate) const NAME: NameRef<'static> = wrap_name_ref("format-parse");

/// The spelling of one typed column.
pub(crate) const fn column_name(column: FormatParseColumn) -> NameRef<'static> {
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
