//! Rule-language spellings of this relation and its columns.

use super::item::Declaration;
use crate::catalog::collections::relations::interface::RelationDeclaration;
use crate::catalog::constants;
use crate::catalog::interface::RelationsItem;
use crate::catalog::types::SequenceElementColumn;
use crate::catalog::types::{NameRef, wrap_name_ref};

/// Identity paired with this spelling in the catalog.
pub(crate) const ID: crate::catalog::types::Relation = Declaration::ID;

/// The relation spelling accepted in queries and printed in listings.
pub(crate) const NAME: NameRef<'static> = wrap_name_ref("sequence-element");

/// The spelling of one typed column.
pub(crate) const fn column_name(
    column: <<Declaration as RelationDeclaration>::Item as RelationsItem>::Column,
) -> NameRef<'static> {
    match column {
        SequenceElementColumn::Decoded => constants::DECODED,
        SequenceElementColumn::Kind => constants::KIND,
        SequenceElementColumn::Occurrence => constants::OCCURRENCE,
        SequenceElementColumn::Ordinal => constants::ORDINAL,
        SequenceElementColumn::Owner => constants::OWNER,
        SequenceElementColumn::File => constants::FILE,
        SequenceElementColumn::Span => constants::SPAN,
        SequenceElementColumn::Text => constants::TEXT,
        SequenceElementColumn::Boolean => constants::BOOLEAN,
        SequenceElementColumn::Integer => constants::INTEGER,
        SequenceElementColumn::Float => constants::FLOAT,
        SequenceElementColumn::Datetime => constants::DATETIME,
        SequenceElementColumn::Radix => constants::RADIX,
    }
}
