//! Rule-language spellings of this relation and its columns.

use crate::catalog::constants;
use crate::catalog::types::SyntaxTreeColumn;
use crate::catalog::types::{NameRef, wrap_name_ref};

/// The relation spelling accepted in queries and printed in listings.
pub(crate) const NAME: NameRef<'static> = wrap_name_ref("syntax-tree");

/// The spelling of one typed column.
pub(crate) const fn column_name(column: SyntaxTreeColumn) -> NameRef<'static> {
    match column {
        SyntaxTreeColumn::Id => constants::ID,
        SyntaxTreeColumn::Kind => constants::KIND,
        SyntaxTreeColumn::Text => constants::TEXT,
        SyntaxTreeColumn::File => constants::FILE,
        SyntaxTreeColumn::Span => constants::SPAN,
    }
}
