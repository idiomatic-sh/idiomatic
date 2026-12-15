//! The types of the `cssparser` adapter: plain data, public fields and derives, with no constructor and no inherent impl.

use crate::domain::file_view::types::{OpenFrame, ParserScratch, TextBuffer, TextRange};
use crate::domain::nodes::types::Node;
use ryo_language::{FileTreeWriter, ReportText};

/// The destination and reusable buffers borrowed for one stylesheet.
pub(super) struct FileOutput<'a, 'tree, I> {
    /// Destination for this file's syntax.
    pub(super) builder: &'a mut FileTreeWriter<'tree, I>,
    /// Parser workspace reused across files.
    pub(super) scratch: &'a mut ParserScratch,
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

/// Whether the numbered tree writer is streaming directly or buffering a declaration.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum HoldState {
    /// Events stream directly into `FileTreeWriter`.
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

/// Reusable scratch buffers for resolving targets during token walking.
pub(super) struct TargetScratch<'s> {
    /// Raw URL / import specifier text.
    pub(super) url_text: &'s mut TextBuffer,
    /// Resolved target path output.
    pub(super) resolved_text: &'s mut TextBuffer,
    /// Joined directory + relative path scratch.
    pub(super) joined_text: &'s mut TextBuffer,
    /// Segment range stack for normalization.
    pub(super) path_parts: &'s mut Vec<TextRange>,
}

/// Reusable writer scratch buffers passed into `sheet_into`.
pub(super) struct WriterBuffers<'s> {
    /// Stack of open nodes.
    pub(super) open: &'s mut Vec<OpenFrame>,
    /// Diagnostic error message scratch.
    pub(super) error_text: &'s mut TextBuffer,
    /// Target path resolution scratch.
    pub(super) targets: TargetScratch<'s>,
}

/// A place in the text the parser reads, in bytes from its start.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct ByteIndex(pub usize);

/// The text the parser reads: the file after its byte order mark, up to its first byte that is not UTF-8.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct CssText<'a>(pub &'a str);

/// The part of the text a rule or a declaration the library recovered from spans, as the library hands it back.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Recovered<'a>(pub &'a str);

/// One stylesheet writer bound to the worker and its open output.
#[derive(Debug)]
pub(super) struct SheetWriter<'a, I, T, W, O> {
    /// Measuring kit supplied by the language composition root.
    pub(super) instruments: &'a I,
    /// Source prefix reader chosen at provider composition.
    pub(super) trees: &'a T,
    /// Resolves URLs against the path of each stylesheet.
    pub(super) targets: &'a W,
    /// Open numbered tree for this file.
    pub(super) out: O,
}
