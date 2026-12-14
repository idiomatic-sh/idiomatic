//! Rule-language spellings of this relation and its columns.

use super::item::Declaration;
use crate::catalog::collections::relations::interface::RelationDeclaration;
use crate::catalog::constants;
use crate::catalog::interface::RelationsItem;
use crate::catalog::types::NameRef;
use crate::catalog::types::ReferenceColumn;

/// Identity paired with this spelling in the catalog.
pub(crate) const ID: crate::catalog::types::Relation = Declaration::ID;

/// The relation spelling accepted in queries and printed in listings.
pub(crate) const NAME: NameRef<'static> = constants::REFERENCE;

/// The spelling of one typed column.
pub(crate) const fn column_name(
    column: <<Declaration as RelationDeclaration>::Item as RelationsItem>::Column,
) -> NameRef<'static> {
    match column {
        ReferenceColumn::Occurrence => constants::OCCURRENCE,
        ReferenceColumn::Owner => constants::OWNER,
        ReferenceColumn::Target => constants::TARGET,
        ReferenceColumn::File => constants::FILE,
        ReferenceColumn::Span => constants::SPAN,
    }
}
