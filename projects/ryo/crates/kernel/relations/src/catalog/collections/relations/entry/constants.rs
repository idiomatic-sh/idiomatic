//! Rule-language spellings of this relation and its columns.

use super::item::Schema;
use crate::catalog::constants;
use crate::catalog::interface::RelationsItem;
use crate::catalog::types::EntryColumn;
use crate::catalog::types::{NameRef, wrap_name_ref};

/// The relation spelling accepted in queries and printed in listings.
pub(crate) const NAME: NameRef<'static> = wrap_name_ref("entry");

/// The spelling of one typed column.
pub(crate) const fn column_name(column: <Schema as RelationsItem>::Column) -> NameRef<'static> {
    match column {
        EntryColumn::Decoded => constants::DECODED,
        EntryColumn::Key => constants::KEY,
        EntryColumn::Kind => constants::KIND,
        EntryColumn::Occurrence => constants::OCCURRENCE,
        EntryColumn::Ordinal => constants::ORDINAL,
        EntryColumn::Owner => constants::OWNER,
        EntryColumn::File => constants::FILE,
        EntryColumn::Span => constants::SPAN,
        EntryColumn::Text => constants::TEXT,
        EntryColumn::Boolean => constants::BOOLEAN,
        EntryColumn::Integer => constants::INTEGER,
        EntryColumn::Float => constants::FLOAT,
        EntryColumn::Datetime => constants::DATETIME,
        EntryColumn::Radix => constants::RADIX,
    }
}
