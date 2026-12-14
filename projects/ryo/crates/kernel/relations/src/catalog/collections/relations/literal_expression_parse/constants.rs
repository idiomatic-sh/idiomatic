//! Rule-language spellings of this relation and its columns.

use crate::catalog::constants;
use crate::catalog::types::LiteralExpressionParseColumn;
use crate::catalog::types::{NameRef, wrap_name_ref};

/// The relation spelling accepted in queries and printed in listings.
pub(crate) const NAME: NameRef<'static> = wrap_name_ref("literal-expression-parse");

/// The spelling of one typed column.
pub(crate) const fn column_name(column: LiteralExpressionParseColumn) -> NameRef<'static> {
    match column {
        LiteralExpressionParseColumn::Id => constants::ID,
        LiteralExpressionParseColumn::Dialect => constants::DIALECT,
        LiteralExpressionParseColumn::Outcome => constants::OUTCOME,
        LiteralExpressionParseColumn::File => constants::FILE,
        LiteralExpressionParseColumn::Span => constants::SPAN,
    }
}
