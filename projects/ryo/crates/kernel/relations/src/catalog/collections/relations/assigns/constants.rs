//! Rule-language spellings of this relation and its columns.

use super::item::Schema;
use crate::catalog::constants;
use crate::catalog::interface::RelationsItem;
use crate::catalog::types::AssignsColumn;
use crate::catalog::types::{NameRef, wrap_name_ref};

/// The relation spelling accepted in queries and printed in listings.
pub(crate) const NAME: NameRef<'static> = wrap_name_ref("assigns");

/// The spelling of one typed column.
pub(crate) const fn column_name(column: <Schema as RelationsItem>::Column) -> NameRef<'static> {
    match column {
        AssignsColumn::Occurrence => constants::OCCURRENCE,
        AssignsColumn::Binding => constants::BINDING,
        AssignsColumn::Value => constants::VALUE,
        AssignsColumn::Owner => constants::OWNER,
        AssignsColumn::File => constants::FILE,
        AssignsColumn::Span => constants::SPAN,
    }
}
