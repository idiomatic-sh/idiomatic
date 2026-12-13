//! The cells contract.

use crate::cells::types::{FileId, Locatedness, NodeId, Value};

/// A typed cell as a table word and back, and node ids. Per cell, inlined: a shift or a `match` per call.
pub trait Cells: EncodeRow + ProjectRows {
    /// Encode a typed cell. `Value::Name` stores only its hash, discarding the place.
    fn to_bits(&self, value: Value) -> ryo_table::CellWord;
    /// Decode by the supplied one of six stored kinds. The word cannot recover a name’s place.
    fn decode(&self, kind: ryo_table::CellKind, word: ryo_table::CellWord) -> Value;
    /// The node id of the node at `at` in file `f` (file and position, 32/32).
    fn node_id(&self, file: FileId, position: ryo_table::Position) -> NodeId;
    /// The file half of a node id.
    fn node_file(&self, node: NodeId) -> FileId;
    /// The position half of a node id.
    fn node_position(&self, node: NodeId) -> ryo_table::Position;
    /// The node id a diagnostic of file `f` gets, numbered from `DIAGNOSTIC_BASE` by its ordinal.
    fn diagnostic_id(&self, file: FileId, ordinal: ryo_tree::ChildOrdinal) -> NodeId;
    /// Whether a span points at real text (`Located`) or is `NO_SPAN` (`Absent`).
    fn location(&self, span: ryo_table::ByteSpan) -> Locatedness;
}

/// Encode a complete typed row using the admitted relation's wire layout.
pub trait EncodeRow {
    /// Return the fixed-width row on the stack.
    fn encode_row<R>(&self, row: R::Row) -> R::Words
    where
        Self: Sized,
        R: crate::catalog::collections::relations::interface::RelationsItem,
        crate::catalog::collections::relations::interface::CatalogMembership: From<[R; 0]>;
}

use crate::catalog::types::Relation;
use crate::row_writer::interface::RowWriter;
use crate::row_writer::types::ReportScope;
use crate::row_writer::types::{Missing, ReportText};

/// A buffered sequence of admitted rows and partial reports.
pub trait TypedBatch {
    /// Drain the batch once in emission order.
    fn drain(&mut self, out: &mut impl RowWriter);
}

/// Destination for encoded relation rows and their partial reports.
pub trait EncodedRows {
    /// Consume one row's words before the row buffer is reused.
    fn words(&mut self, relation: Relation, words: &[ryo_table::CellWord]);
    /// Preserve the reported scope and any affected file.
    fn report(
        &mut self,
        relation: Relation,
        scope: ReportScope,
        report: ReportText<'_>,
        missing: Missing,
    );
}

/// Project a typed sequence into stored words and partial reports.
pub trait ProjectRows {
    /// Drain the batch without buffering an intermediate copy.
    fn project_rows(&self, batch: &mut impl TypedBatch, out: &mut impl EncodedRows)
    where
        Self: Sized;
}
