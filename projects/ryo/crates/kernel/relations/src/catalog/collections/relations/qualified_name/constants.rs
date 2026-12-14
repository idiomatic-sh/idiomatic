//! Rule-language spellings of this relation and its columns.

use super::item::Schema;
use crate::catalog::constants;
use crate::catalog::interface::RelationsItem;
use crate::catalog::types::QualifiedNameColumn;
use crate::catalog::types::{NameRef, wrap_name_ref};

/// The relation spelling accepted in queries and printed in listings.
pub(crate) const NAME: NameRef<'static> = wrap_name_ref("qualified-name");

/// The spelling of one typed column.
pub(crate) const fn column_name(column: <Schema as RelationsItem>::Column) -> NameRef<'static> {
    match column {
        QualifiedNameColumn::Id => constants::ID,
        QualifiedNameColumn::Path => constants::PATH,
        QualifiedNameColumn::Provenance => wrap_name_ref("provenance"),
        QualifiedNameColumn::SinceMajor => constants::SINCE_MAJOR,
        QualifiedNameColumn::SinceMinor => constants::SINCE_MINOR,
        QualifiedNameColumn::File => constants::FILE,
        QualifiedNameColumn::Span => constants::SPAN,
    }
}
