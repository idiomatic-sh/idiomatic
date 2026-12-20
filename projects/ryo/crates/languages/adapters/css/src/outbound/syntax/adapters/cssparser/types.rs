//! The types of the `cssparser` adapter: plain data, public fields and derives, with no constructor and no inherent impl.

use crate::domain::file_view::types::{TextBuffer, TextIndex, TextRange, TextRanges};
use crate::domain::nodes::types::Node;
use crate::domain::syntax::types::{Field, Kind};
use ryo_language::{Count, NameText, Offset, ReportText};

/// Index into the buffered declaration operation list.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct OpIndex(pub(crate) usize);

/// Index into `CssparserScratch::parse_diagnostics`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct DiagnosticIndex(pub(crate) usize);

/// Where an open CSS node ends when closed by the parser pass.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum OpenClosing {
    /// At the end of its last content token.
    AtContent,
    /// At the parser's current byte position.
    AtPlace,
}

/// One open CSS node on the parser pass's active stack.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct OpenFrame {
    /// Which node is open.
    pub(crate) node: Node,
    /// Where it ends when closed.
    pub(crate) closing: OpenClosing,
}

/// One buffered tree event held until a declaration closes and its child roles are known.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum HeldOp {
    /// Open a nested node at `Offset`.
    Enter(Kind, Offset),
    /// Close the innermost nested node at `Offset`.
    Leave(Offset),
    /// Emit a token spanning `from..to` with optional decoded text range in `CssparserScratch::held_text`.
    Token(Kind, Offset, Offset, Option<TextRange>),
}

/// One top-level child part of a buffered declaration recorded during flush.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct DeclPart {
    /// Index of this part in `CssparserScratch::held_ops`.
    pub(crate) place: OpIndex,
    /// Grammar kind of the part.
    pub(crate) kind: Kind,
    /// Start byte offset in source.
    pub(crate) from: Offset,
    /// End byte offset in source.
    pub(crate) to: Offset,
    /// Optional decoded text range into `CssparserScratch::held_text`.
    pub(crate) decoded: Option<TextRange>,
}

/// What the block of an at-rule holds: rules and declarations, as a style rule's does (`@media`, `@font-face`), or component
/// values, for an at-rule the language does not know.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Body {
    /// Rules and declarations.
    Rules,
    /// Component values.
    Components,
}

/// What the adapter makes of a token the parser gives.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Met {
    /// White space or a comment.
    Trivia,
    /// A token that opens a function or a simple block: the node it opens.
    Opens(Node),
    /// A token the library says is a parse error, and what the language says of it.
    Broken(ReportText<'static>),
    /// Any other token of content.
    Content,
}

/// Whether a declaration's value holds a `{}` block beside other content: then it is no declaration, and is read again as a rule.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Contents {
    /// It does not.
    Plain,
    /// It does.
    HoldsBlock,
}

/// How many of the standard's tokens a token of the library is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Pieces {
    /// One.
    Whole,
    /// Two delim-tokens of one byte each: an attribute matcher, `~=`, which the library reads as one token.
    TwoDelims,
}

/// Whether the syntax reader is streaming events directly or buffering a declaration.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) enum HoldState {
    /// Events stream directly into the tree writer.
    #[default]
    Direct,
    /// Events inside an open declaration are buffered until its child roles are known.
    Buffering,
}

/// Which rule list parser produced a recovered slice.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum RecoveryList {
    /// Top-level `StyleSheetParser` (skips whitespace, comments, CDO, CDC, and leading `@charset`).
    Stylesheet,
    /// Nested `RuleBodyParser` (skips whitespace, comments, `;`, and `}`).
    RuleBody,
}

/// One diagnostic recorded during `cssparser`'s structural parse pass.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ParseDiagnostic {
    /// Emit a static diagnostic message over `start..end` within the readable stylesheet slice.
    Static {
        /// Diagnostic message owned by the language adapter.
        message: ReportText<'static>,
        /// Inclusive start byte offset in the readable stylesheet slice.
        start: TextIndex,
        /// Exclusive end byte offset in the readable stylesheet slice.
        end: TextIndex,
    },
    /// Emit a formatted diagnostic message stored in `CssparserScratch::error_text` over `start..end`.
    Error {
        /// Byte range of the formatted message inside `CssparserScratch::error_text`.
        message: TextRange,
        /// Inclusive start byte offset in the readable stylesheet slice.
        start: TextIndex,
        /// Exclusive end byte offset in the readable stylesheet slice.
        end: TextIndex,
    },
}

/// One structural parse event recorded while `cssparser` walks rules and declarations.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ParseEvent {
    /// Open `Node` at byte offset `TextIndex` within the readable stylesheet slice.
    Enter(Node, TextIndex),
    /// Open an at-rule whose keyword ends at `TextIndex` within the readable stylesheet slice.
    EnterAtRule(TextIndex),
    /// Close the innermost node at or after `TextIndex` within the readable stylesheet slice.
    Leave(TextIndex),
    /// Emit the diagnostic at `DiagnosticIndex` in `CssparserScratch::parse_diagnostics`.
    Diagnose(DiagnosticIndex),
}

/// Per-visit emission cursor tracking token progress, declaration buffering, and diagnostic counts.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) struct WriteCursor {
    /// How far into the readable stylesheet slice tokens have been emitted.
    pub(super) written: TextIndex,
    /// How many diagnostics have been recorded for the current file.
    pub(super) said: Count,
    /// Whether a declaration is currently open and buffering operations.
    pub(super) holding: HoldState,
    /// Number of nested nodes open inside the buffered declaration.
    pub(super) held_depth: Count,
}

/// Reusable `cssparser`-private traversal, declaration-buffering, and event buffers retained across files.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct CssparserScratch {
    /// Stack of open CSS nodes during a structural parse pass.
    pub(crate) open: Vec<OpenFrame>,
    /// Reusable diagnostic error message buffer.
    pub(crate) error_text: TextBuffer,
    /// Reusable URL / import specifier scratch buffer.
    pub(crate) url_text: TextBuffer,
    /// Reusable resolved target path buffer.
    pub(crate) resolved_text: TextBuffer,
    /// Reusable joined directory + path scratch buffer.
    pub(crate) joined_text: TextBuffer,
    /// Reusable path segment index ranges for target normalization.
    pub(crate) path_parts: TextRanges,
    /// Buffered operations inside the currently open declaration.
    pub(crate) held_ops: Vec<HeldOp>,
    /// Decoded token text buffer for buffered declarations.
    pub(crate) held_text: TextBuffer,
    /// Top-level parts of the declaration being flushed.
    pub(crate) decl_parts: Vec<DeclPart>,
    /// Per-op field role table indexed by `place` in `held_ops`.
    pub(crate) decl_roles: Vec<Field>,
    /// Structural parse events recorded by `cssparser` before token interleaving.
    pub(crate) parse_events: Vec<ParseEvent>,
    /// Rare diagnostics recorded during `cssparser`'s structural parse pass.
    pub(crate) parse_diagnostics: Vec<ParseDiagnostic>,
}

/// The text the parser reads: the file after its byte order mark, up to its first byte that is not UTF-8.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct CssText<'a>(pub &'a str);

/// The part of the text a rule or a declaration the library recovered from spans, as the library hands it back.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Recovered<'a>(pub &'a str);

/// Resolved byte range and message text for one emitted diagnostic.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct DiagnosticSpan<'a> {
    /// Inclusive start byte offset in the file.
    pub(super) from: Offset,
    /// Exclusive end byte offset in the file.
    pub(super) to: Offset,
    /// Diagnostic message text.
    pub(super) message: NameText<'a>,
}

/// Source of optional decoded text emitted alongside a token.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum StagedTokenText<'a> {
    /// Decoded text provided directly by the caller.
    Inline(Option<NameText<'a>>),
    /// Resolved target text currently staged in `CssparserScratch::resolved_text`.
    StagedResolved,
}
