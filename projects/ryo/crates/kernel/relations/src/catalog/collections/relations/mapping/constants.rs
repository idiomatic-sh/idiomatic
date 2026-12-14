//! Rule-language spellings of this relation and its columns.

use super::item::Declaration;
use crate::catalog::collections::relations::interface::RelationDeclaration;
use crate::catalog::constants;
use crate::catalog::interface::RelationsItem;
use crate::catalog::types::MappingColumn;
use crate::catalog::types::NameRef;

/// Identity paired with this spelling in the catalog.
pub(crate) const ID: crate::catalog::types::Relation = Declaration::ID;

/// The relation spelling accepted in queries and printed in listings.
pub(crate) const NAME: NameRef<'static> = constants::MAPPING;

/// The spelling of one typed column.
pub(crate) const fn column_name(
    column: <<Declaration as RelationDeclaration>::Item as RelationsItem>::Column,
) -> NameRef<'static> {
    match column {
        MappingColumn::Id => constants::ID,
        MappingColumn::Kind => constants::KIND,
        MappingColumn::Ordinal => constants::ORDINAL,
        MappingColumn::Owner => constants::OWNER,
        MappingColumn::File => constants::FILE,
    }
}
