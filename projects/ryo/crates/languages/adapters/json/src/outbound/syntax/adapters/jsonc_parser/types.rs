//! The types of the `jsonc_parser` adapter: plain data, public fields and derives, with no
//! constructor and no inherent impl.

use crate::domain::syntax::types::Kind;
use ryo_language::{ChildOrdinal, Count, Offset, Position};

/// What the adapter reads a part of a file as: the library's own kinds stand here, and the schemas
/// map each to the language's.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Piece {
    /// The whole file.
    File,
    /// An object.
    Object,
    /// A property of an object: its name, the colon and its value.
    Member,
    /// An array.
    Array,
    /// An opening brace.
    OpenBrace,
    /// A closing brace.
    CloseBrace,
    /// An opening bracket.
    OpenBracket,
    /// A closing bracket.
    CloseBracket,
    /// A comma.
    Comma,
    /// A colon.
    Colon,
    /// A string.
    String,
    /// A number.
    Number,
    /// The word `true`.
    True,
    /// The word `false`.
    False,
    /// The word `null`.
    Null,
    /// A word that is none of the above: the library scans it, and reads it as a name only in the dialects the adapter turns off.
    Word,
    /// A comment to the end of the line.
    LineComment,
    /// A comment between `/*` and `*/`.
    BlockComment,
    /// White space the library skips.
    Whitespace,
    /// Text the library could not read.
    Unread,
}

/// The text of a file the library reads: the bytes of the file up to the first that is not UTF-8.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct JsoncText<'t>(pub &'t str);

/// Current compound node during the recursive AST walk.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Container {
    /// Node identity.
    pub id: Position,
    /// Grammar kind.
    pub kind: Kind,
    /// Next mixed child slot.
    pub next: ChildOrdinal,
}

/// Count of diagnostics recorded for the current JSON file walk.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) struct DiagnosticCount(pub(super) usize);

/// Per-visit cursor state while streaming `jsonc_parser` tokens and diagnostics into the tree.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct WriteCursor {
    /// The next native token to inspect.
    pub scanned: Count,
    /// Open node receiving lexical children.
    pub parent: Container,
    /// Where the last token written ends.
    pub end: Offset,
    /// How many things have been said of the file.
    pub said: DiagnosticCount,
}
