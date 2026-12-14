//! Rule-language spellings of this relation and its columns.

use crate::catalog::constants;
use crate::catalog::types::FlowEdgeColumn;
use crate::catalog::types::{NameRef, wrap_name_ref};

/// The relation spelling accepted in queries and printed in listings.
pub(crate) const NAME: NameRef<'static> = wrap_name_ref("flow-edge");

/// The spelling of one typed column.
pub(crate) const fn column_name(column: FlowEdgeColumn) -> NameRef<'static> {
    match column {
        FlowEdgeColumn::Source => constants::SOURCE,
        FlowEdgeColumn::Target => constants::TARGET,
        FlowEdgeColumn::EdgeKind => wrap_name_ref("edge-kind"),
        FlowEdgeColumn::Ordinal => constants::ORDINAL,
        FlowEdgeColumn::File => constants::FILE,
    }
}
