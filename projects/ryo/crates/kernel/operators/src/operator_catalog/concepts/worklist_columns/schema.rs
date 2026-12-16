//! Physical root and transition fields, including their partition prefixes.
use ryo_table::table::types::CellKind;

/// Bound once per scan, retaining each reader's own cursor representation.
#[derive(Debug)]
pub struct WorklistColumns<R, E, RootKeys, EdgeKeys> {
    /// Root partition prefix.
    pub root_keys: RootKeys,
    /// Edge partition prefix.
    pub edge_keys: EdgeKeys,
    /// Root entity and initial state.
    pub roots: [R; 2],
    /// Source, target, required state, resulting state, and signed rank.
    pub edges: [E; 5],
    /// Output vertex and state representations.
    pub kinds: [CellKind; 2],
}
