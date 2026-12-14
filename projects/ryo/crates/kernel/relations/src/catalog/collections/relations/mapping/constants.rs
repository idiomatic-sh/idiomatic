//! Rule-language spellings of this relation and its columns.

use super::item::Schema;
use crate::catalog::constants;
use crate::catalog::interface::RelationsItem;
use crate::catalog::types::MappingColumn;
use crate::catalog::types::NameRef;

/// The relation spelling accepted in queries and printed in listings.
pub(crate) const NAME: NameRef<'static> = constants::MAPPING;

/// The spelling of one typed column.
pub(crate) const fn column_name(column: <Schema as RelationsItem>::Column) -> NameRef<'static> {
    match column {
        MappingColumn::Id => constants::ID,
        MappingColumn::Kind => constants::KIND,
        MappingColumn::Ordinal => constants::ORDINAL,
        MappingColumn::Owner => constants::OWNER,
        MappingColumn::File => constants::FILE,
    }
}
