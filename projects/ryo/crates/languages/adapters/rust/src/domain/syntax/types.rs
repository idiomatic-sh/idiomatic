//! The types of the `syntax` concept: plain data, public fields and derives, with no constructor
//! and no inherent impl. A kind of node or token is a node, a token or an extra: the Rust grammar's names as
//! rust-analyzer's parser spells them, in kebab case (`fn`, `path-segment`, `for-kw`,
//! `whitespace`); the element table holds its number.
use super::constants::UNREADABLE;
use crate::domain::extras::types::Extra;
use crate::domain::nodes::types::Node;
use crate::domain::tokens::types::Token;
use ryo_language::ElementForm;
use ryo_language::author::concepts::symbol_table::types::SymbolText;
use ryo_language::author::types::ValidatedSource;

use ryo_language::{ByteSpan, ChildOrdinal, Count, Position};
use std::borrow::Cow;
use std::collections::VecDeque;

/// What a node or a token of a Rust syntax tree is: a node or a token of rust-analyzer's parser, or an extra it lacks. The element table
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

ryo_language::kinds!(@codes pub(crate) Kind { Node(Node), Token(Token), Extra(Extra) } unknown Kind::Extra(Extra::Other));

/// Whether an element is a token, a leaf, or a node.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Leaf {
    /// A token.
    Token,
    /// A node.
    Node,
}

impl From<ElementForm> for Leaf {
    fn from(form: ElementForm) -> Self {
        match form {
            ElementForm::Node => Self::Node,
            ElementForm::Token => Self::Token,
        }
    }
}

/// Whether an element is the root of its tree.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Rootness {
    /// The root.
    Root,
    /// Anything below it.
    Inner,
}

/// Whether an element is inside an ancestor of a kind.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Containment {
    /// An ancestor is of the kind.
    Inside,
    /// None is.
    Outside,
}

/// Whether an element has a child of a kind.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Offspring {
    /// It has one.
    Has,
    /// It has none.
    Lacks,
}

/// Whether an element is a type.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Typeness {
    /// A type.
    Type,
    /// Not one.
    NotType,
}

/// The text of an element as the file wrote it, borrowed from the file.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct LexemeText<'a>(pub &'a str);

/// Whether white space or a comment came between the last token of a name made of a file's tokens and the next.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Gap {
    /// No token is read yet.
    Start,
    /// None: the next token joins the last.
    Joined,
    /// Some: one space goes between them.
    Space,
}

/// The names of the built-in macros whose arguments are never code (`stringify!`, `concat!`, `env!`, `cfg!`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct OpaqueMacros<'a>(pub &'a [&'a str]);

/// Worker storage for a live segment.
#[derive(Debug, Default)]
pub(crate) struct ParserScratch {
    /// Number of published elements in the current visit.
    pub(crate) written: Count,
    /// Open parents during projection.
    pub(crate) stack: Vec<Frame>,
    /// Macro calls awaiting argument parsing in discovery order.
    pub(crate) pending: VecDeque<MacroCall>,
    /// Parent and first node position after a grammar separator.
    pub(crate) boundaries: Vec<FieldBoundary>,
}

/// A parent awaiting its next child.
#[derive(Debug)]
pub(crate) struct Frame {
    /// Grammar role of the open node.
    pub(crate) kind: Kind,
    /// Position in the published file.
    pub(crate) at: Position,
    /// Next mixed child ordinal.
    pub(crate) next: ChildOrdinal,
}

/// Source ranges of one macro invocation.
#[derive(Debug)]
pub(crate) struct MacroCall {
    /// Position of the invoking node.
    pub(crate) host: Position,
    /// Last token of the macro path.
    pub(crate) name: ByteSpan,
    /// Delimited token tree.
    pub(crate) tree: ByteSpan,
}

/// A direct separator of an if, range or impl, even when tokens are deferred.
#[derive(Debug)]
pub(crate) struct FieldBoundary {
    /// Node owning the separator.
    pub(crate) parent: Position,
    /// First node number after the separator.
    pub(crate) next: Position,
}

/// A semantic string value, borrowed when no escapes need decoding.
pub(crate) struct LiteralValue<'a>(pub(crate) Cow<'a, str>);
/// Decoded string literal text, or absent when the token cannot be decoded.
pub(crate) enum DecodedLiteral<'a> {
    /// Successfully decoded literal value.
    Value(LiteralValue<'a>),
    /// Token did not yield a decoded value.
    Missing,
}
/// Reusable storage for a string requiring escape or CRLF normalization.
#[derive(Debug, Default)]
pub(crate) struct LiteralBuffer(pub(crate) String);

/// Token delimiters, written contents and storage for the normalized value.
pub(crate) struct LiteralInput<'a>(pub(crate) LexemeText<'a>, pub(crate) &'a mut LiteralBuffer);

/// The string conversion selected with the syntax worker.
pub(crate) type LiteralDecoder = fn(LiteralInput<'_>) -> DecodedLiteral<'_>;

/// Original source text, with one replacement byte per malformed byte.
pub(crate) struct Repaired<'a>(pub(crate) Cow<'a, str>);
/// Borrow intact ranges, and copy only the requested range across malformed runs.
impl<'a> From<(&ValidatedSource<'a>, ByteSpan)> for Repaired<'a> {
    fn from((source, span): (&ValidatedSource<'a>, ByteSpan)) -> Self {
        match SymbolText::from((source, span)) {
            SymbolText::Text(text) => return Self(Cow::Borrowed(text.into())),
            SymbolText::NoBytes => return Self(Cow::Borrowed(<&str>::default())),
            SymbolText::NotUtf8 => {}
        }
        let start = usize::try_from(u32::from(span.start)).unwrap_or(usize::MAX);
        let end = usize::try_from(u32::from(span.end)).unwrap_or(usize::MAX);
        let mut text = String::with_capacity(end - start);
        let prefix = <&str>::from(source);
        if let Some(first) = prefix.get(start..) {
            text.push_str(first);
        }
        let runs = source.as_ref();
        let first = runs.partition_point(|run| run.start + run.text.len() <= start);
        for run in runs.iter().skip(first).take_while(|run| run.start < end) {
            text.extend((start + text.len()..run.start).map(|_| UNREADABLE));
            if let Some(valid) = run
                .text
                .get(start.saturating_sub(run.start)..run.text.len().min(end - run.start))
            {
                text.push_str(valid);
            }
        }
        text.extend((start + text.len()..end).map(|_| UNREADABLE));
        Self(Cow::Owned(text))
    }
}

/// Qualified directive path.
pub(crate) struct DirectiveName(pub(crate) String);

/// A specific level can override a general warning directive.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Level {
    /// Disabled or expected.
    Silent,
    /// Subject to the warnings group.
    Warn,
    /// An error independent of warning policy.
    Error,
}

/// A parsed level directive on its owning syntax range.
pub(crate) struct Directive {
    /// Declaration or inner scope.
    pub(crate) span: ByteSpan,
    /// One qualified path.
    pub(crate) name: DirectiveName,
    /// Effect on an enclosed finding.
    pub(crate) effect: Level,
}
