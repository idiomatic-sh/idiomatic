//! Rule-language spellings of this relation and its columns.

use super::item::PatternChildColumn;
use crate::catalog::constants;
use crate::catalog::types::{NameRef, wrap_name_ref};

/// The relation spelling accepted in queries and printed in listings.
pub(crate) const NAME: NameRef<'static> = wrap_name_ref("pattern-child");

/// The spelling of one typed column.
pub(crate) const fn column_name(column: PatternChildColumn) -> NameRef<'static> {
    match column {
        PatternChildColumn::Parent => constants::PARENT,
        PatternChildColumn::Child => constants::CHILD,
        PatternChildColumn::Ordinal => constants::ORDINAL,
        PatternChildColumn::Field => constants::FIELD,
        PatternChildColumn::File => constants::FILE,
    }
}
