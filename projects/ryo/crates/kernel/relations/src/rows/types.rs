//! Shared demand, syntax-rendering, and text-carriage request and answer values.
use ryo_symbols::lookup::types::TextId;
use ryo_table::table::schema::ColumnNumber;
use ryo_table::table::types::{CellWord, Position};

/// Syntax rendering context label requested by a caller.
#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct RenderContext(String);

impl From<String> for RenderContext {
    fn from(value: String) -> Self {
        Self(value)
    }
}

impl From<RenderContext> for String {
    fn from(value: RenderContext) -> Self {
        value.0
    }
}

impl AsRef<str> for RenderContext {
    fn as_ref(&self) -> &str {
        &self.0
    }
}

/// Reason code returned by a native syntax renderer.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct RenderReason(u8);

impl From<u8> for RenderReason {
    fn from(value: u8) -> Self {
        Self(value)
    }
}

impl From<RenderReason> for u8 {
    fn from(value: RenderReason) -> Self {
        value.0
    }
}

/// Ordered column ordinals requested from a producer.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ColumnSet(pub Box<[ColumnNumber]>);

/// Demand placed on a per-file relation fill.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Demand {
    /// Read the listed columns.
    Columns(ColumnSet),
    /// Only whether a row exists is needed.
    Exists,
    /// Rows matching one equality operand.
    Key {
        /// Column to read on this input.
        column: ColumnNumber,
        /// Value matched in the chosen column.
        key: CellWord,
    },
}

/// Outcome for one syntax rendering request.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RenderOutcome {
    /// This node does not render in this context.
    NotApplicable,
    /// ID of the rendered spelling.
    Rendered(TextId),
    /// The renderer rejected this context.
    Unsupported(RenderReason),
}

/// One node and the syntax context for rendering it.
#[derive(Debug)]
pub struct RenderRequest<'a> {
    /// Element position in the current tree.
    pub node: Position,
    /// Syntax rendering context.
    pub context: &'a RenderContext,
}

/// Whether a grammar kind retains written text.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TextCarriage {
    /// The element retains its text.
    Carries,
    /// The element omits text.
    Omitted,
}
