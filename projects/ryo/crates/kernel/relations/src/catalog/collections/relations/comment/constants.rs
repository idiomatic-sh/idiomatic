//! Rule-language spellings of this relation and its columns.

use super::item::Schema;
use crate::catalog::constants;
use crate::catalog::interface::RelationsItem;
use crate::catalog::types::CommentColumn;
use crate::catalog::types::{NameRef, wrap_name_ref};

/// The relation spelling accepted in queries and printed in listings.
pub(crate) const NAME: NameRef<'static> = wrap_name_ref("comment");

/// The spelling of one typed column.
pub(crate) const fn column_name(column: <Schema as RelationsItem>::Column) -> NameRef<'static> {
    match column {
        CommentColumn::Id => constants::ID,
        CommentColumn::Text => constants::TEXT,
        CommentColumn::File => constants::FILE,
        CommentColumn::Span => constants::SPAN,
        CommentColumn::Doc => wrap_name_ref("doc"),
    }
}
