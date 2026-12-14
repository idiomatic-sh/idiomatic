//! Rule-language spellings of this relation and its columns.

use super::item::Schema;
use crate::catalog::constants;
use crate::catalog::interface::RelationsItem;
use crate::catalog::types::FormatSpecificationColumn;
use crate::catalog::types::{NameRef, wrap_name_ref};

/// The relation spelling accepted in queries and printed in listings.
pub(crate) const NAME: NameRef<'static> = wrap_name_ref("format-specification");

/// The spelling of one typed column.
pub(crate) const fn column_name(column: <Schema as RelationsItem>::Column) -> NameRef<'static> {
    match column {
        FormatSpecificationColumn::Id => constants::ID,
        FormatSpecificationColumn::Ordinal => constants::ORDINAL,
        FormatSpecificationColumn::ParentOrdinal => constants::PARENT_ORDINAL,
        FormatSpecificationColumn::Origin => constants::ORIGIN,
        FormatSpecificationColumn::SourceKind => wrap_name_ref("source-kind"),
        FormatSpecificationColumn::Value => constants::VALUE,
        FormatSpecificationColumn::Outcome => constants::OUTCOME,
        FormatSpecificationColumn::InvalidType => wrap_name_ref("invalid-type"),
        FormatSpecificationColumn::Selector => wrap_name_ref("selector"),
        FormatSpecificationColumn::Conversion => constants::CONVERSION,
        FormatSpecificationColumn::File => constants::FILE,
        FormatSpecificationColumn::Span => constants::SPAN,
    }
}
