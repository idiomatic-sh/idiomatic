//! The types of the `cssparser` adapter: plain data, public fields and derives, with no constructor and no inherent impl.

use crate::domain::file_view::types::{TextBuffer, TextIndex, TextRange, TextRanges};
use crate::domain::nodes::types::Node;
use crate::domain::syntax::types::Kind;
use ryo_language::{ChildOrdinal, NameText, Offset, Position, ReportText};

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
    /// Absolute preorder node index.
    pub(crate) id: Position,
    /// Next mixed child slot.
    pub(crate) next: ChildOrdinal,
    /// Where it ends when closed.
    pub(crate) closing: OpenClosing,
}

/// One CSS lexeme in tokenizer order. Start is the previous end.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Lexeme {
    /// Grammar token.
    pub(crate) kind: Kind,
    /// Exclusive byte position.
    pub(crate) end: Offset,
    /// Containing node.
    pub(crate) parent: Position,
    /// Mixed sibling index.
    pub(crate) ordinal: ChildOrdinal,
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

/// Reusable live traversal and lexical storage.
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
    /// Contiguous lexical stream, absent on node-only visits.
    pub(crate) lexemes: Vec<Lexeme>,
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
