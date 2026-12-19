//! Shared query document and decoded cell/slot vocabulary carried across SDK `validate`, `lint`,
//! and `run` entries.

use core::fmt::{Display, Formatter, Result as FmtResult};
use ryo_language::author::types::FilePath;
use ryo_query::inbound::use_cases::query::types::{
    QueryCell, QueryFlag, QueryNode, QueryNodeFile, QuerySlot,
};
use ryo_relations::cells::types::NodeId;
use ryo_ryoql::query_tokens::types::QueryView;
use ryo_ryoql::ryo_ql_syntax::schema::RyoQlQuery as CoreRyoQlQuery;
use ryo_table::table::types::ByteSpan;

/// A nonblank RyoQL root query paired with its validated, shared module catalog.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct RyoQlQuery(pub(crate) CoreRyoQlQuery);

impl RyoQlQuery {
    /// Returns the raw UTF-8 view of the root query document.
    #[must_use = "inspect the root query text"]
    pub fn root_text(&self) -> QueryView<'_> {
        QueryView::from(&self.0)
    }
}

impl From<CoreRyoQlQuery> for RyoQlQuery {
    fn from(inner: CoreRyoQlQuery) -> Self {
        Self(inner)
    }
}

impl From<RyoQlQuery> for CoreRyoQlQuery {
    fn from(query: RyoQlQuery) -> Self {
        query.0
    }
}

/// Boolean flag state carried in parameters and decoded cells.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum FlagState {
    /// Raised (true).
    Raised,
    /// Lowered (false).
    Lowered,
}

impl From<FlagState> for QueryFlag {
    fn from(state: FlagState) -> Self {
        match state {
            FlagState::Raised => Self::Raised,
            FlagState::Lowered => Self::Lowered,
        }
    }
}

impl From<QueryFlag> for FlagState {
    fn from(flag: QueryFlag) -> Self {
        match flag {
            QueryFlag::Raised => Self::Raised,
            QueryFlag::Lowered => Self::Lowered,
        }
    }
}

/// Decoded UTF-8 symbol or text payload carried inside [`Cell::Symbol`].
#[derive(Clone, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct CellText(pub String);

impl From<String> for CellText {
    fn from(value: String) -> Self {
        Self(value)
    }
}

impl From<&str> for CellText {
    fn from(value: &str) -> Self {
        Self(value.to_owned())
    }
}

impl AsRef<str> for CellText {
    fn as_ref(&self) -> &str {
        self.0.as_str()
    }
}

impl Display for CellText {
    fn fmt(&self, f: &mut Formatter<'_>) -> FmtResult {
        f.write_str(self.0.as_str())
    }
}

/// Signed 64-bit integer value carried inside [`Cell::Number`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct CellNumber(pub i64);

impl From<i64> for CellNumber {
    fn from(value: i64) -> Self {
        Self(value)
    }
}

impl From<CellNumber> for i64 {
    fn from(value: CellNumber) -> Self {
        value.0
    }
}

/// Whether a decoded syntax node's originating file path was resolved from the answer vocabulary.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum NodeFile {
    /// Resolved repository-relative file path.
    Known(FilePath),
    /// File path was absent from the answer word table.
    Unknown,
}

impl From<QueryNodeFile> for NodeFile {
    fn from(file: QueryNodeFile) -> Self {
        match file {
            QueryNodeFile::Known(path) => Self::Known(path),
            QueryNodeFile::Unknown => Self::Unknown,
        }
    }
}

/// Decoded syntax node identity with its resolved originating file path state.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct CellNode {
    /// Raw packed syntax node identity (`file_id << 32 | node_position`).
    pub id: NodeId,
    /// Resolved repository-relative file path when known.
    pub file: NodeFile,
}

impl From<QueryNode> for CellNode {
    fn from(node: QueryNode) -> Self {
        Self {
            id: node.id,
            file: NodeFile::from(node.file),
        }
    }
}

/// One decoded non-null cell value inside an emitted or tabular row.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Cell {
    /// Repository-relative file path.
    File(FilePath),
    /// Syntax node identity and originating file path.
    Node(CellNode),
    /// Byte span in a source file.
    Span(ByteSpan),
    /// Decoded UTF-8 symbol or text value.
    Symbol(CellText),
    /// Signed 64-bit integer.
    Number(CellNumber),
    /// Boolean flag state.
    Flag(FlagState),
}

impl From<QueryCell> for Cell {
    fn from(cell: QueryCell) -> Self {
        match cell {
            QueryCell::File(path) => Self::File(path),
            QueryCell::Node(node) => Self::Node(CellNode::from(node)),
            QueryCell::Span(span) => Self::Span(span),
            QueryCell::Symbol(text) => Self::Symbol(CellText(text.0)),
            QueryCell::Number(num) => Self::Number(CellNumber(num.0)),
            QueryCell::Flag(flag) => Self::Flag(FlagState::from(flag)),
        }
    }
}

/// Decoded value slot: either a present [`Cell`] or absent (`Nothing`).
#[derive(Clone, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Slot {
    /// Present typed cell value.
    Value(Cell),
    /// Absent (null or unprojected) slot.
    #[default]
    Nothing,
}

impl From<QuerySlot> for Slot {
    fn from(slot: QuerySlot) -> Self {
        match slot {
            QuerySlot::Value(cell) => Self::Value(Cell::from(cell)),
            QuerySlot::Nothing => Self::Nothing,
        }
    }
}
