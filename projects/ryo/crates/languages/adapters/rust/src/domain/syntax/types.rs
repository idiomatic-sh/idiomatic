//! The types of the `syntax` concept: plain data, public fields and derives, with no constructor
//! and no inherent impl. A kind of node or token is a node, a token or an extra: the Rust grammar's names as
//! rust-analyzer's parser spells them, in kebab case (`fn`, `path-segment`, `for-kw`,
//! `whitespace`); the element table holds its number.
use crate::domain::extras::types::Extra;
use crate::domain::nodes::types::Node;
use crate::domain::tokens::types::Token;
use ryo_language::Count;
use ryo_language::ElementForm;
use std::borrow::Cow;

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
}

/// A semantic string value, borrowed when no escapes need decoding.
pub(crate) struct LiteralValue<'a>(pub(crate) Cow<'a, str>);
/// The string conversion selected with the syntax worker.
pub(crate) type LiteralDecoder = fn(LexemeText<'_>) -> Option<LiteralValue<'_>>;
