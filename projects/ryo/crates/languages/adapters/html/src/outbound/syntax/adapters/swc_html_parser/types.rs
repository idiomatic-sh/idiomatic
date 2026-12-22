//! The types of the `swc_html_parser` adapter: plain data, public fields and derives, with no constructor and no inherent impl.

use crate::domain::syntax::types::Property;
use crate::domain::tokens::types::Token;
use ryo_language::NameText;
use ryo_language::Offset;
use ryo_language::Position;
use swc_html_ast::{Attribute, Document, DocumentType, Element};

/// One compact lexical token recorded while the parser consumes the tokenizer stream.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct RecordedToken {
    /// Vocabulary token kind.
    pub kind: Token,
    /// Zero-based start byte offset.
    pub from: Offset,
    /// Zero-based end byte offset.
    pub to: Offset,
}

/// The number of source bytes consumed.
#[derive(Clone, Copy, Debug)]
pub(super) struct SourceLength(pub usize);

/// A borrowed index into the native DOM in node order. No scalar leaf is
/// copied out of SWC while the node prefix is being written.
#[derive(Clone, Copy)]
pub(super) enum Properties<'dom> {
    /// Document mode.
    Document(&'dom Document),
    /// Name and namespace.
    Element(&'dom Element),
    /// Attribute name, namespace, prefix and value.
    Attribute(&'dom Attribute),
    /// Doctype identifiers.
    Doctype(&'dom DocumentType),
    /// Text or comment data.
    Data(NameText<'dom>),
}

/// A native DOM node and its assigned absolute position.
pub(super) struct PropertyOwner<'dom> {
    /// Parent of these scalar leaves.
    pub parent: Position,
    /// Borrowed SWC payload.
    pub owner: Properties<'dom>,
}

/// One HTML property in the grammar's scalar order.
pub(super) struct HtmlScalar<'dom> {
    /// Grammar slot.
    pub key: Property,
    /// Decoded DOM spelling.
    pub value: NameText<'dom>,
}
