//! Rule-language spellings of this relation and its columns.

use super::item::Declaration;
use crate::catalog::collections::relations::interface::RelationDeclaration;
use crate::catalog::constants;
use crate::catalog::interface::RelationsItem;
use crate::catalog::types::SourceLocationColumn;
use crate::catalog::types::{NameRef, wrap_name_ref};

/// Identity paired with this spelling in the catalog.
pub(crate) const ID: crate::catalog::types::Relation = Declaration::ID;

/// The relation spelling accepted in queries and printed in listings.
pub(crate) const NAME: NameRef<'static> = wrap_name_ref("source-location");

/// The spelling of one typed column.
pub(crate) const fn column_name(
    column: <<Declaration as RelationDeclaration>::Item as RelationsItem>::Column,
) -> NameRef<'static> {
    match column {
        SourceLocationColumn::Id => constants::ID,
        SourceLocationColumn::File => constants::FILE,
        SourceLocationColumn::Span => constants::SPAN,
        SourceLocationColumn::StartLine => wrap_name_ref("start-line"),
        SourceLocationColumn::EndLine => wrap_name_ref("end-line"),
        SourceLocationColumn::StartByte => wrap_name_ref("start-byte"),
        SourceLocationColumn::EndByte => wrap_name_ref("end-byte"),
        SourceLocationColumn::StartColumn => wrap_name_ref("start-column"),
        SourceLocationColumn::EndColumn => wrap_name_ref("end-column"),
    }
}
