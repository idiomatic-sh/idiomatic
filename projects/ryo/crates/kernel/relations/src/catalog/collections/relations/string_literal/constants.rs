//! Rule-language spellings of this relation and its columns.

use super::item::Declaration;
use crate::catalog::collections::relations::interface::RelationDeclaration;
use crate::catalog::constants;
use crate::catalog::interface::RelationsItem;
use crate::catalog::types::StringLiteralColumn;
use crate::catalog::types::{NameRef, wrap_name_ref};

/// Identity paired with this spelling in the catalog.
pub(crate) const ID: crate::catalog::types::Relation = Declaration::ID;

/// The relation spelling accepted in queries and printed in listings.
pub(crate) const NAME: NameRef<'static> = wrap_name_ref("string-literal");

/// The spelling of one typed column.
pub(crate) const fn column_name(
    column: <<Declaration as RelationDeclaration>::Item as RelationsItem>::Column,
) -> NameRef<'static> {
    match column {
        StringLiteralColumn::Occurrence => constants::OCCURRENCE,
        StringLiteralColumn::Owner => constants::OWNER,
        StringLiteralColumn::Value => constants::VALUE,
        StringLiteralColumn::File => constants::FILE,
        StringLiteralColumn::Span => constants::SPAN,
        StringLiteralColumn::Import => wrap_name_ref("import"),
    }
}
