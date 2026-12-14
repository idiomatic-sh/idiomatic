//! Rule-language spellings of this relation and its columns.

use super::item::Schema;
use crate::catalog::constants;
use crate::catalog::interface::RelationsItem;
use crate::catalog::types::SyntaxErrorColumn;
use crate::catalog::types::{NameRef, wrap_name_ref};

/// The relation spelling accepted in queries and printed in listings.
pub(crate) const NAME: NameRef<'static> = wrap_name_ref("syntax-error");

/// The spelling of one typed column.
pub(crate) const fn column_name(column: <Schema as RelationsItem>::Column) -> NameRef<'static> {
    match column {
        SyntaxErrorColumn::Id => constants::ID,
        SyntaxErrorColumn::Message => constants::MESSAGE,
        SyntaxErrorColumn::Phase => constants::PHASE,
        SyntaxErrorColumn::Impact => wrap_name_ref("impact"),
        SyntaxErrorColumn::Code => constants::CODE,
        SyntaxErrorColumn::File => constants::FILE,
        SyntaxErrorColumn::Span => constants::SPAN,
    }
}
