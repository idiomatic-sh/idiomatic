//! The types of the `swc_html_parser` adapter: plain data, public fields and derives, with no constructor and no inherent impl.

use crate::domain::syntax::types::Property;
use crate::domain::tokens::types::Token;
use ryo_language::{NameText, Offset};

/// One compact lexical token recorded while the parser consumes the tokenizer stream.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct RecordedToken {
    /// Vocabulary token kind.
    pub kind: Token,
    /// Zero-based start byte offset.
    pub from: Offset,
    /// Zero-based end byte offset.
    pub to: Offset,
}

/// The parser's input with its compact tokenizer stream retained for source reconstruction.
pub(super) struct Recording<'a, I> {
    /// The tokenizer the parser reads through it.
    pub input: I,
    /// Merged lexical tokens recorded in tokenizer order without cloning AST payloads.
    pub tokens: &'a mut Vec<RecordedToken>,
}

/// A native DOM scalar, separate from a child edge.
pub(super) struct PropertyValue<'a> {
    /// Its property identity.
    pub key: Property,
    /// Its decoded native value.
    pub value: NameText<'a>,
}

/// The number of source bytes consumed.
#[derive(Clone, Copy, Debug)]
pub(super) struct SourceLength(pub usize);

/// The numbered file tree writer of the walk use case.
pub(super) struct Numbered<'b, 't, I, G> {
    /// Destination of each parser event.
    pub(super) tree: &'b mut ryo_language::FileTreeWriter<'t, I>,
    /// Role assignment from the selected grammar.
    pub(super) grammar: &'b G,
}
