//! The types of the `toml_parser` adapter: plain data, public fields and derives, with no constructor and no inherent impl.

use crate::domain::syntax::types::Kind;
use ryo_language::Offset;
use ryo_language::{ChildOrdinal, Count, Position};
use toml_parser::decoder::{Encoding, ScalarKind};
use toml_parser::parser::EventKind;

/// What the adapter reads a part of a file as: the library's own kinds stand here, and the schemas map each to the language's.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Piece {
    /// An event of the parser.
    Event(EventKind),
    /// A string, by the encoding the decoder gives it.
    String(Encoding),
    /// An unquoted scalar, by the class the decoder gives it.
    Scalar(ScalarKind),
}

/// What the adapter is reading: a header, whose key opens no key-value, or the entries below one.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum TableReadPhase {
    /// A header, `[a.b]` or `[[a.b]]`.
    Header,
    /// Entries.
    Entries,
}

/// Whether the library's decoder reported anything of a token it decoded.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum DecodeOutcome {
    /// It read the token cleanly.
    Clean,
    /// It refused something in it.
    Refused,
}

/// What the decoder reads a token as.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum TokenPart {
    /// A part of a key.
    Key,
    /// A value.
    Value,
}

/// What the library said is wrong at one place of a document.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct ParseReport {
    /// What it said.
    pub message: ReportMessage,
    /// Where it starts, in bytes.
    pub start: Count,
    /// Where it ends.
    pub end: Count,
}

/// What the library said.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct ReportMessage(pub String);

/// The part of a file's bytes that is UTF-8 text, which the library reads.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct TomlText<'a>(pub &'a str);

/// What the decoder made of a token: what it classified an unquoted scalar as, and whether it refused anything in it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Decoding {
    /// The class of the scalar.
    pub classified: ScalarKind,
    /// Whether the decoder refused anything.
    pub said: DecodeOutcome,
}

/// What reading the events of a document into a tree leaves besides the tree.
#[derive(Debug)]
pub(super) struct ParsedEvents {
    /// How many bytes of the text are UTF-8, which the library reads.
    pub readable: Count,
    /// What the library said is wrong with the document.
    pub reports: Vec<ParseReport>,
}

/// White space or text the parser could not read, met after a part of a key, written once the key goes on or is closed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct HeldSpace {
    /// What it is.
    pub(crate) kind: Kind,
    /// Where it starts.
    pub(crate) start: Offset,
    /// Where it ends.
    pub(crate) end: Offset,
}

/// Reusable text buffer for decoding tokens and scalars.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct DecodeBuffer(pub(crate) String);

/// Reusable text buffer for formatting scalar digits without separators.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct DigitBuffer(pub(crate) String);

/// Reusable `toml_parser`-specific traversal stacks and scalar scratch retained by the adapter across files.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct TomlParserBuffers {
    /// Open constructs tracked while consuming parser events and emitting tree nodes.
    pub(crate) open: Vec<Container>,
    /// Contiguous lexical stream from the pull parser, only for a requested suffix.
    pub(crate) lexemes: Vec<Lexeme>,
    /// Trivia held after a key part until the key continues or closes.
    pub(crate) held: Vec<HeldSpace>,
    /// Reusable text buffer for decoding tokens and scalars.
    pub(crate) decode_buf: DecodeBuffer,
    /// Reusable text buffer for formatting float digits without separators.
    pub(crate) digit_buf: DigitBuffer,
}

/// Per-visit scalar cursors threaded through one event pass.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct WriteCursor {
    /// Where the last written token ends.
    pub end: Offset,
    /// Whether a header is being read, so a key opens no key-value.
    pub reading: TableReadPhase,
    /// An empty token that waits for the next one.
    pub empty: Option<HeldSpace>,
    /// How many arrays and inline tables are open.
    pub depth: Count,
    /// How many the parser was told not to open, whose closing it still gives.
    pub refused: Count,
}

/// Active grammar parent and the mixed child slot to assign next.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Container {
    /// Parent grammar role.
    pub(crate) kind: Kind,
    /// Preorder node position.
    pub(crate) id: Position,
    /// Number of preceding children.
    pub(crate) next: ChildOrdinal,
}

/// A parser leaf. Each leaf starts at the previous end, including empty recovery tokens.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Lexeme {
    /// Containing node.
    pub(crate) parent: Position,
    /// Slot among nodes and tokens.
    pub(crate) ordinal: ChildOrdinal,
    /// Parent grammar role for field selection.
    pub(crate) container: Kind,
    /// Leaf grammar role.
    pub(crate) kind: Kind,
    /// Exclusive byte boundary.
    pub(crate) end: Offset,
}
