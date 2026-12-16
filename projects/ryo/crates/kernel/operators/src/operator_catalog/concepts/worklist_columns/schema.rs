//! Physical root and transition fields, including their partition prefixes.
use crate::kernels::concepts::columns::schema::BoundCursors;
use ryo_table::table::types::CellKind;
use ryo_table::table_columns::interface::TableColumnsServicePort as TableColumns;

/// Bound once per scan, retaining each reader's own cursor representation.
pub(crate) struct WorklistColumns<'a, R: TableColumns + 'a, E: TableColumns + 'a> {
    /// Root partition prefix.
    pub(crate) root_keys: BoundCursors<R::Cursor<'a>>,
    /// Edge partition prefix.
    pub(crate) edge_keys: BoundCursors<E::Cursor<'a>>,
    /// Root entity and initial state.
    pub(crate) roots: [R::Cursor<'a>; 2],
    /// Source, target, required state, resulting state, and signed rank.
    pub(crate) edges: [E::Cursor<'a>; 5],
    /// Output vertex and state representations.
    pub(crate) kinds: [CellKind; 2],
}
