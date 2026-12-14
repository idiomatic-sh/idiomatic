//! Rule-language spellings of this relation and its columns.

use super::item::Schema;
use crate::catalog::constants;
use crate::catalog::interface::RelationsItem;
use crate::catalog::types::SemanticSyntaxColumn;
use crate::catalog::types::{NameRef, wrap_name_ref};

/// The relation spelling accepted in queries and printed in listings.
pub(crate) const NAME: NameRef<'static> = wrap_name_ref("semantic-syntax");

/// The spelling of one typed column.
pub(crate) const fn column_name(column: <Schema as RelationsItem>::Column) -> NameRef<'static> {
    match column {
        SemanticSyntaxColumn::Id => constants::ID,
        SemanticSyntaxColumn::Kind => constants::KIND,
        SemanticSyntaxColumn::Text => constants::TEXT,
        SemanticSyntaxColumn::File => constants::FILE,
        SemanticSyntaxColumn::Span => constants::SPAN,
    }
}
