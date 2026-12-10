//! Rule-language spellings of this relation and its columns.

use super::item::MappingColumn;
use crate::catalog::constants;
use crate::catalog::types::NameRef;

/// The relation spelling accepted in queries and printed in listings.
pub(crate) const NAME: NameRef<'static> = constants::MAPPING;

/// The spelling of one typed column.
pub(crate) const fn column_name(column: MappingColumn) -> NameRef<'static> {
    match column {
        MappingColumn::Id => constants::ID,
        MappingColumn::Kind => constants::KIND,
        MappingColumn::Ordinal => constants::ORDINAL,
        MappingColumn::Owner => constants::OWNER,
        MappingColumn::File => constants::FILE,
    }
}
