//! The cells contract.
use crate::catalog::types::CatalogMembership;
use crate::catalog::types::{
    Class, Column, FactForm, Relation, RelationNotes, RowScope, TreeColumn,
};
use crate::cells::types::{FileId, Locatedness, NodeId, Value};
use ryo_table::table::schema::ColumnNumber;
use ryo_table::table::types::{ByteSpan, CellKind, CellWord, Position};
use ryo_tree::tree_read::types::ChildOrdinal;

/// A typed cell as a table word and back, and node ids. Per cell, inlined: a shift or a `match` per call.
pub trait CellsServicePort {
    /// Encode a typed cell. `Value::Name` stores only its hash, discarding the place.
    fn to_bits(&self, value: Value) -> CellWord;
    /// Decode by the supplied one of six stored kinds. The word cannot recover a name’s place.
    fn decode(&self, kind: CellKind, word: CellWord) -> Value;
    /// The node id of the node at `at` in file `f` (file and position, 32/32).
    fn node_id(&self, file: FileId, position: Position) -> NodeId;
    /// The file half of a node id.
    fn node_file(&self, node: NodeId) -> FileId;
    /// The position half of a node id.
    fn node_position(&self, node: NodeId) -> Position;
    /// The node id a diagnostic of file `f` gets, numbered from `DIAGNOSTIC_BASE` by its ordinal.
    fn diagnostic_id(&self, file: FileId, ordinal: ChildOrdinal) -> NodeId;
    /// Whether a span points at real text (`Located`) or is `ryo_table::table::types::ByteSpan::NO_SPAN` (`Absent`).
    fn location(&self, span: ByteSpan) -> Locatedness;

    /// Return the fixed-width row on the stack.
    fn encode_row<R>(&self, row: R::Row) -> R::Words
    where
        Self: Sized,
        R: RelationsItem,
        CatalogMembership: From<[R; 0]>;
}

/// One relation's declaration, sealed to this crate's items. Languages write rows through
/// a generic item so the compiler can specialize each writer.
pub trait RelationsItem: Sized + 'static
where
    CatalogMembership: From<[Self; 0]>,
{
    /// The relation's row struct, one pub field per column.
    type Row;
    /// The relation's column enum, one unit variant per column.
    type Column: Copy + Into<ColumnNumber> + Into<CellKind>;
    /// A row's cells as table words (`[CellWord; N]` on the stack).
    type Words: AsRef<[CellWord]> + From<CatalogMembership<Self::Row>>;
    /// The relation's class.
    const CLASS: Class;
    /// Per file or per project.
    const SCOPE: RowScope;
    /// Whether filling needs the reader's notes.
    const NOTES: RelationNotes;
    /// How rows come about; carries the extent or the size.
    const FORM: FactForm;
    /// Columns in the order encoded by this relation.
    const TYPED_COLUMNS: &'static [Self::Column];
    /// The same column order as the typed item, tagged with the relation.
    const COLUMNS: &'static [Column];
    /// The columns a fill by key is promised on (not uniqueness).
    const KEYS: &'static [Column];
    /// Which columns map to which tree node column, for node tables.
    const NODE_COLUMNS: &'static [TreeColumn<Self::Column>];
    /// Stable identity of this relation in the catalog.
    const RELATION: Relation;
    /// The cell kinds in column order.
    const KINDS: &'static [CellKind];
}
