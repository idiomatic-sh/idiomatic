//! Rule-language spellings of this relation and its columns.

use crate::catalog::constants;
use crate::catalog::types::TokenLinkColumn;
use crate::catalog::types::{NameRef, wrap_name_ref};

/// The relation spelling accepted in queries and printed in listings.
pub(crate) const NAME: NameRef<'static> = wrap_name_ref("token-link");

/// The spelling of one typed column.
pub(crate) const fn column_name(column: TokenLinkColumn) -> NameRef<'static> {
    match column {
        TokenLinkColumn::Source => constants::SOURCE,
        TokenLinkColumn::Target => constants::TARGET,
        TokenLinkColumn::LinkKind => wrap_name_ref("link-kind"),
        TokenLinkColumn::File => constants::FILE,
        TokenLinkColumn::Span => constants::SPAN,
    }
}
