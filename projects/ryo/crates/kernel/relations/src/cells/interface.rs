//! The cells contract.

use crate::cells::types::{FileId, Locatedness, NodeId, Value};

/// A typed cell as a table word and back, and node ids. Per cell, inlined: a shift or a `match` per call.
pub trait Cells: EncodeRow {
    /// Encode a typed cell. `Value::Name` stores only its hash, discarding the place.
    fn to_bits(&self, value: Value) -> ryo_table::table::types::CellWord;
    /// Decode by the supplied one of six stored kinds. The word cannot recover a name’s place.
    fn decode(
        &self,
        kind: ryo_table::table::types::CellKind,
        word: ryo_table::table::types::CellWord,
    ) -> Value;
    /// The node id of the node at `at` in file `f` (file and position, 32/32).
    fn node_id(&self, file: FileId, position: ryo_table::table::types::Position) -> NodeId;
    /// The file half of a node id.
    fn node_file(&self, node: NodeId) -> FileId;
    /// The position half of a node id.
    fn node_position(&self, node: NodeId) -> ryo_table::table::types::Position;
    /// The node id a diagnostic of file `f` gets, numbered from `DIAGNOSTIC_BASE` by its ordinal.
    fn diagnostic_id(
        &self,
        file: FileId,
        ordinal: ryo_tree::tree_read::types::ChildOrdinal,
    ) -> NodeId;
    /// Whether a span points at real text (`Located`) or is `ryo_table::table::types::ByteSpan::NO_SPAN` (`Absent`).
    fn location(&self, span: ryo_table::table::types::ByteSpan) -> Locatedness;
}

/// Encode a complete typed row using the admitted relation's wire layout.
pub trait EncodeRow {
    /// Return the fixed-width row on the stack.
    fn encode_row<R>(&self, row: R::Row) -> R::Words
    where
        Self: Sized,
        R: crate::catalog::interface::RelationsItem,
        crate::catalog::types::CatalogMembership: From<[R; 0]>;
}
