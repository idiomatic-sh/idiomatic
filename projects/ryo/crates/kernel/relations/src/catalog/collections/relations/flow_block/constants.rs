//! Rule-language spellings of this relation and its columns.

use crate::catalog::constants;
use crate::catalog::types::FlowBlockColumn;
use crate::catalog::types::{NameRef, wrap_name_ref};

/// The relation spelling accepted in queries and printed in listings.
pub(crate) const NAME: NameRef<'static> = wrap_name_ref("flow-block");

/// The spelling of one typed column.
pub(crate) const fn column_name(column: FlowBlockColumn) -> NameRef<'static> {
    match column {
        FlowBlockColumn::Block => constants::BLOCK,
        FlowBlockColumn::Reachable => wrap_name_ref("reachable"),
        FlowBlockColumn::Live => wrap_name_ref("live"),
        FlowBlockColumn::ImplicitReturn => wrap_name_ref("implicit-return"),
        FlowBlockColumn::File => constants::FILE,
    }
}
