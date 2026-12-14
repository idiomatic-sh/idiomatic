//! Rule-language spellings of this relation and its columns.

use super::item::Schema;
use crate::catalog::constants;
use crate::catalog::interface::RelationsItem;
use crate::catalog::types::FormatFieldColumn;
use crate::catalog::types::{NameRef, wrap_name_ref};

/// The relation spelling accepted in queries and printed in listings.
pub(crate) const NAME: NameRef<'static> = wrap_name_ref("format-field");

/// The spelling of one typed column.
pub(crate) const fn column_name(column: <Schema as RelationsItem>::Column) -> NameRef<'static> {
    match column {
        FormatFieldColumn::Id => constants::ID,
        FormatFieldColumn::Ordinal => constants::ORDINAL,
        FormatFieldColumn::ArgumentKind => constants::ARGUMENT_KIND,
        FormatFieldColumn::MappingKey => constants::MAPPING_KEY,
        FormatFieldColumn::Conversion => constants::CONVERSION,
        FormatFieldColumn::WidthMode => constants::WIDTH_MODE,
        FormatFieldColumn::PrecisionMode => constants::PRECISION_MODE,
        FormatFieldColumn::File => constants::FILE,
        FormatFieldColumn::Span => constants::SPAN,
    }
}
