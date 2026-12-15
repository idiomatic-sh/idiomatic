//! Operator failures and the exact diagnostics carried back to their caller.
use crate::compare::types::{LiteralText, RegexReason};
use core::fmt::{Display, Formatter, Result as FmtResult};
use ryo_table::table::errors::TableError;
use ryo_table::table::schema::{ColumnNumber, Shape};
use ryo_table::table::types::ColumnName;

/// One portable semantic fault vocabulary for every borrowed operator call.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum OperatorFault {
    /// The requested source cannot be read as text.
    #[error("a source that is no text")]
    SourceNotText,
    /// A literal row has a different width from its declared schema.
    #[error("literal row width")]
    LiteralRowWidth,
    /// An outgoing edge has a missing order cell.
    #[error("ordered-dfs: an edge with no order")]
    MissingDfsOrder,
    /// Two outgoing edges have the same required traversal order.
    #[error("duplicate ordered-dfs order")]
    DuplicateDfsOrder,
    /// Two edges of one partition and source share an order value: an ordered depth-first visit needs them
    /// distinct.
    #[error("duplicate order")]
    DuplicateOrder,
    /// The engine stopped candidate acquisition or downstream delivery.
    #[error("interrupted")]
    Interrupted,
    /// The named column is missing from the input schema.
    #[error("{0}")]
    NoColumnNamed(Box<NoColumnNamedFault>),
    /// A regular expression could not be compiled.
    #[error("regex {}: {}", .0.pattern.as_ref(), .0.reason.as_ref())]
    InvalidPattern(Box<InvalidPatternFault>),
    /// An occurrence cannot be represented inside the validated physical source.
    #[error("invalid source-match span")]
    InvalidSourceMatchSpan,
    /// A composed span exceeds the source or reverses its interval.
    #[error("invalid span")]
    InvalidSpan,
    /// A span-bound extraction received an invalid interval.
    #[error("invalid span bounds")]
    InvalidSpanBounds,
    /// A required named regular-expression capture is absent.
    #[error("missing capture {}", AsRef::<str>::as_ref(.0.as_ref()))]
    MissingCapture(Box<LiteralText>),
    /// A required producer or input is unavailable.
    #[error("missing input")]
    MissingInput,
    /// The declared input column is absent.
    #[error("no column {}", u32::from(*.index))]
    NoSuchColumn {
        /// Column ordinal that could not be read.
        index: ColumnNumber,
    },
    /// The lattice rows of a dataflow make no lattice: their order has a cycle, no least state, or two
    /// states with no one least upper bound; or a root or edge names a state they do not hold.
    #[error("not a lattice")]
    NotALattice,
    /// A row the operation reads was not produced.
    #[error("not run")]
    NotRun,
    /// The engine refused a batch of renderings: the refusal it recorded, which every reader of the node
    /// raises in turn.
    #[error("{}", .refusal.as_ref())]
    RenderRefused {
        /// Renderer’s reason for refusing the request.
        refusal: RenderRefusal,
    },
    /// A present cell is not a span.
    #[error("shape mismatch")]
    ShapeMismatch,
    /// A parameter the operation reads has no binding.
    #[error("unbound")]
    Unbound,
    /// The engine could not fill the relation.
    #[error("{}", .0.as_ref())]
    Fill(FillMessage),
    /// The capture has no bound file.
    #[error("unbound capture file")]
    UnboundCaptureFile,
    /// The capture has no bound text.
    #[error("unbound capture text")]
    UnboundCaptureText,
    /// A requested table key is absent from a table.
    #[error("unbound key")]
    UnboundKey,
    /// A language provider cannot render the requested syntax.
    #[error("unresolved render in {}: {}", .0.context.as_ref(), u8::from(.0.reason))]
    UnsupportedRender(Box<UnsupportedRenderFault>),
    /// An input the engine withheld: it answers the fault with its own reason, found by the token.
    #[error("withheld input {}", u32::from(*.0))]
    Withheld(WithheldInput),
    /// A resource the operation needs is not bound to the invocation, or a bound value does not fit it.
    #[error("wrong binding")]
    WrongBinding,
    /// The supplied semantic options are not a valid operation.
    #[error("wrong operation")]
    WrongOperation,
    /// A comparison's test is not one of its family's.
    #[error("wrong test")]
    WrongTest,
}

/// Diagnostic payload when a requested column is absent from an input schema.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NoColumnNamedFault {
    /// Requested column name.
    pub name: ColumnName,
    /// Schema searched for that name.
    pub shape: Shape,
}

impl Display for NoColumnNamedFault {
    fn fmt(&self, f: &mut Formatter<'_>) -> FmtResult {
        Display::fmt(
            &TableError::NoSuchColumn {
                name: self.name.clone(),
                shape: self.shape.clone(),
            },
            f,
        )
    }
}

/// Diagnostic payload when a regular expression fails to compile.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct InvalidPatternFault {
    /// Original expression supplied by the query.
    pub pattern: LiteralText,
    /// Diagnostic returned by the failed operation.
    pub reason: RegexReason,
}

/// Diagnostic payload when a language provider cannot render the requested syntax.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UnsupportedRenderFault {
    /// Syntax rendering context.
    pub context: RenderContext,
    /// Diagnostic returned by the failed operation.
    pub reason: RenderReason,
}

/// Heap-boxed string backing [`RenderRefusal`] so [`OperatorFault`] stays <= 16 bytes.
#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
struct RenderRefusalText(String);

/// A refused batch of renderings as the engine recorded it, by its place among the open file's
/// refusals: carried by the fault of the node that rendered and of every node that reads it, so each
/// reader answers the refusal of the node it reads.
#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct RenderRefusal(Box<RenderRefusalText>);
impl From<String> for RenderRefusal {
    fn from(value: String) -> Self {
        Self(Box::new(RenderRefusalText(value)))
    }
}
impl From<RenderRefusal> for String {
    fn from(value: RenderRefusal) -> Self {
        value.0.0
    }
}
impl AsRef<str> for RenderRefusal {
    fn as_ref(&self) -> &str {
        self.0.0.as_str()
    }
}

/// Heap-boxed string backing [`FillMessage`] so [`OperatorFault`] stays <= 16 bytes.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
struct FillMessageText(String);

/// Diagnostic provided when a relation fill fails.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct FillMessage(Box<FillMessageText>);
impl From<String> for FillMessage {
    fn from(value: String) -> Self {
        Self(Box::new(FillMessageText(value)))
    }
}
impl From<FillMessage> for String {
    fn from(value: FillMessage) -> Self {
        value.0.0
    }
}
impl AsRef<str> for FillMessage {
    fn as_ref(&self) -> &str {
        self.0.0.as_str()
    }
}

/// Requested native rendering context.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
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

/// Reason code returned by the native renderer.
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

/// The engine's token for an input it withheld after the files: opaque to operators, which raise it as
/// `Withheld` where the input is first read and never read it as empty rows.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct WithheldInput(u32);
impl From<u32> for WithheldInput {
    fn from(value: u32) -> Self {
        Self(value)
    }
}
impl From<WithheldInput> for u32 {
    fn from(value: WithheldInput) -> Self {
        value.0
    }
}
