//! Rule-language spellings of this relation and its columns.

use crate::catalog::constants;
use crate::catalog::types::ExpressionShapeColumn;
use crate::catalog::types::{NameRef, wrap_name_ref};

/// The relation spelling accepted in queries and printed in listings.
pub(crate) const NAME: NameRef<'static> = wrap_name_ref("expression-shape");

/// The spelling of one typed column.
pub(crate) const fn column_name(column: ExpressionShapeColumn) -> NameRef<'static> {
    match column {
        ExpressionShapeColumn::Id => constants::ID,
        ExpressionShapeColumn::Shape => wrap_name_ref("shape"),
        ExpressionShapeColumn::File => constants::FILE,
        ExpressionShapeColumn::Span => constants::SPAN,
    }
}
