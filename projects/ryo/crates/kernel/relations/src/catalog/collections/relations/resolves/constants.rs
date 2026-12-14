//! Rule-language spellings of this relation and its columns.

use crate::catalog::constants;
use crate::catalog::types::ResolvesColumn;
use crate::catalog::types::{NameRef, wrap_name_ref};

/// The relation spelling accepted in queries and printed in listings.
pub(crate) const NAME: NameRef<'static> = wrap_name_ref("resolves");

/// The spelling of one typed column.
pub(crate) const fn column_name(column: ResolvesColumn) -> NameRef<'static> {
    match column {
        ResolvesColumn::Occurrence => constants::OCCURRENCE,
        ResolvesColumn::Owner => constants::OWNER,
        ResolvesColumn::Name => constants::NAME,
        ResolvesColumn::Definition => wrap_name_ref("definition"),
        ResolvesColumn::File => constants::FILE,
        ResolvesColumn::Span => constants::SPAN,
    }
}
