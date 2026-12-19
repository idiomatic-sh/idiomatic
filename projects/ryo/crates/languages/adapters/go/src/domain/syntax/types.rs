//! The types of the `syntax` concept: plain data, public fields and derives, with no constructor and no inherent impl. A kind of node or
//! token is a node, a token or an extra, named in kebab case (`func-decl`, `lparen`, `whitespace`); the element table holds its number.

use crate::domain::extras::types::Extra;
use crate::domain::nodes::types::Node;
use crate::domain::tokens::types::Token;
use ryo_language::author::types::ByteSlice;
use ryo_language::{Count, Element, FileSummary, NameText};
use ryo_language::{FileColumns, Position};
/// What a node or a token of a Go syntax tree is: a node of `go/ast`, a token of `go/token`, or an extra they lack. The element table
/// holds its number: the nodes first, then the tokens, then the extras, each in the order of its enum.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum Kind {
    /// A node.
    Node(Node),
    /// A token.
    Token(Token),
    /// A kind the standard lacks.
    Extra(Extra),
}

ryo_language::kinds!(@codes pub(crate) Kind { Node(Node), Token(Token), Extra(Extra) } unknown Kind::Token(Token::Illegal));

/// Whether an element is a token, a leaf, or a node.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Leaf {
    /// A token.
    Token,
    /// A node.
    Node,
}

/// Whether an element is the root of its tree.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Rootness {
    /// The root.
    Root,
    /// Anything below it.
    Inner,
}

/// Whether one sibling precedes another among their parent's children.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum SiblingOrder {
    /// The first element precedes the second.
    Before,
    /// The first element is at or after the second.
    NotBefore,
}

/// Text of the file, as it is written: what an element spans.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Text<'a>(pub &'a str);

/// A token of a node and its place among the elements of the table.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Spelled {
    /// Where it is.
    pub at: Position,
    /// Which token it is.
    pub token: Token,
}

/// Direct non-token children still to be visited, in syntax order.
pub(crate) struct ChildNodes<'f> {
    /// Unconsumed entries in the child list.
    pub(crate) remaining: &'f [Position],
    /// Positions at or beyond this bound belong to tokens.
    pub(crate) node_count: Count,
}

/// Direct token children of a syntax element.
pub(crate) struct ChildTokens<'f> {
    /// Grammar codes for child positions.
    pub(crate) table: &'f FileColumns,
    /// Unconsumed entries in the child list.
    pub(crate) remaining: &'f [Position],
}

/// An element's ancestors from the nearest parent to the root.
pub(crate) struct Ancestors<'f> {
    /// Parent positions in the current tree.
    pub(crate) table: &'f FileColumns,
    /// Last visited position, initially the element itself.
    pub(crate) current: Position,
}
impl From<(&FileColumns, Position)> for Kind {
    fn from((table, at): (&FileColumns, Position)) -> Self {
        kind_of(Element::from((table, at)).kind)
    }
}

impl From<(&FileColumns, Position)> for Rootness {
    fn from((table, at): (&FileColumns, Position)) -> Self {
        if Element::from((table, at)).parent == at {
            Self::Root
        } else {
            Self::Inner
        }
    }
}
impl From<(&FileColumns, Position)> for Leaf {
    fn from((table, at): (&FileColumns, Position)) -> Self {
        if usize::try_from(u32::from(at)).unwrap_or(usize::MAX)
            >= usize::from(FileSummary::from(table).nodes)
        {
            Self::Token
        } else {
            Self::Node
        }
    }
}
impl From<(&FileColumns, Position, Position)> for SiblingOrder {
    fn from((table, first, second): (&FileColumns, Position, Position)) -> Self {
        if u32::from(Element::from((table, first)).ordinal)
            < u32::from(Element::from((table, second)).ordinal)
        {
            Self::Before
        } else {
            Self::NotBefore
        }
    }
}
impl<'f> From<(&FileColumns, ByteSlice<'f>, Position)> for Text<'f> {
    fn from((table, source, at): (&FileColumns, ByteSlice<'f>, Position)) -> Self {
        let span = Element::from((table, at)).span;
        let bytes = <&[u8]>::from(source);
        let start = usize::try_from(u32::from(span.start)).unwrap_or(usize::MAX);
        let end = usize::try_from(u32::from(span.end)).unwrap_or(usize::MAX);
        match bytes.get(start..end).map(std::str::from_utf8) {
            Some(Ok(text)) => Self(text),
            Some(Err(_)) | None => Self(<&str>::from(NameText::default())),
        }
    }
}
impl<'f> From<(&'f FileColumns, Position)> for ChildNodes<'f> {
    fn from((table, at): (&'f FileColumns, Position)) -> Self {
        Self {
            remaining: Element::from((table, at)).children,
            node_count: FileSummary::from(table).nodes,
        }
    }
}
impl Iterator for ChildNodes<'_> {
    type Item = Position;
    fn next(&mut self) -> Option<Position> {
        while let Some((&at, rest)) = self.remaining.split_first() {
            self.remaining = rest;
            if usize::try_from(u32::from(at)).unwrap_or(usize::MAX) < usize::from(self.node_count) {
                return Some(at);
            }
        }
        None
    }
}
impl<'f> From<(&'f FileColumns, Position)> for ChildTokens<'f> {
    fn from((table, at): (&'f FileColumns, Position)) -> Self {
        Self {
            table,
            remaining: Element::from((table, at)).children,
        }
    }
}
impl Iterator for ChildTokens<'_> {
    type Item = Spelled;
    fn next(&mut self) -> Option<Spelled> {
        while let Some((&at, rest)) = self.remaining.split_first() {
            self.remaining = rest;
            if let Kind::Token(token) = Kind::from((self.table, at)) {
                return Some(Spelled { at, token });
            }
        }
        None
    }
}
impl<'f> From<(&'f FileColumns, Position)> for Ancestors<'f> {
    fn from((table, current): (&'f FileColumns, Position)) -> Self {
        Self { table, current }
    }
}
impl Iterator for Ancestors<'_> {
    type Item = Position;
    fn next(&mut self) -> Option<Position> {
        let parent = Element::from((self.table, self.current)).parent;
        if parent == self.current {
            return None;
        }
        self.current = parent;
        Some(parent)
    }
}
