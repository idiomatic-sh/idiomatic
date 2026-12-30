//! Pure `#[repr(transparent)]` domain newtypes and data shapes for the Elixir parser.

use crate::syntax::ElixirNodeKind;
use ryo_parser::SourceOffset;

/// Compact 4-byte draft AST node index (`NO_NODE` represents absent link).
#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) struct ExDraftNodeId(pub(crate) u32);

/// Compact 1-byte Pratt operator binding power (`0..=255`).
#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) struct BindingPower(pub(crate) u8);

/// Number of lexical tokens consumed by a single infix operator (`1` or `2` for `not in`).
#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) struct OpTokCount(pub(crate) u8);

/// UTF-8 byte offset within the Elixir source buffer.
#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) struct ExBytePos(pub(crate) usize);

/// Index into the pre-lexed Elixir token vector.
#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) struct ExTokPos(pub(crate) usize);

/// Precomputed matching delimiter token index (`NO_NODE` when unpaired).
#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) struct ExMatchDelim(pub(crate) u32);

/// Nesting depth of `{` braces inside a `#{...}` interpolation segment.
#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) struct BraceDepth(pub(crate) u32);

/// Single UTF-8 byte examined by the Elixir lexer.
#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) struct ExAsciiByte(pub(crate) u8);

/// Packed 1-byte lexical adjacency and quoted-delimiter metadata flags on [`crate::ElixirLexToken`].
#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct ElixirLexFlags(pub u8);

/// Compact bit index (`0..97`) of an [`crate::ElixirTokenKind`] inside [`crate::ElixirTokenMask`].
#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ElixirTokenBitIndex(pub u32);

/// Packed 1-byte call-attachment flags on Elixir draft AST nodes.
#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) struct DraftCallFlags(pub(crate) u8);

/// Borrowed raw UTF-8 source bytes for lexer scanning helpers.
#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct ExSourceBytes<'a>(pub(crate) &'a [u8]);

/// Borrowed UTF-8 source text slice for internal lexer/operator helpers.
#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct ExSourceSlice<'a>(pub(crate) &'a str);

/// Static syntax diagnostic message literal wrapper.
#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct ExSyntaxMsg(pub(crate) &'static str);

/// Single Unicode scalar character examined by identifier classification helpers.
#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) struct ExUnicodeChar(pub(crate) char);

/// Numeric Unicode scalar value (`u32`) for range table lookup.
#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) struct ExUnicodeScalar(pub(crate) u32);

/// Borrowed sorted slice of inclusive `(lo, hi)` Unicode scalar ranges.
#[repr(transparent)]
#[derive(Clone, Copy, Debug)]
pub(crate) struct UnicodeRanges<'a>(pub(crate) &'a [(u32, u32)]);

/// Decoded hexadecimal digit value (`0..=15`).
#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct HexDigit(pub(crate) u32);

/// Error span endpoint and diagnostic message returned by escape-sequence scanning.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct EscapeScanErr {
    /// Exclusive UTF-8 end byte offset of the malformed escape sequence.
    pub(crate) end: ExBytePos,
    /// Diagnostic message explaining why the escape failed.
    pub(crate) message: ExSyntaxMsg,
}

/// Resolved start/end span and kind of a draft AST node.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct DraftSpanKind {
    /// Inclusive UTF-8 start byte offset.
    pub(crate) start: SourceOffset,
    /// Exclusive UTF-8 end byte offset.
    pub(crate) end: SourceOffset,
    /// Elixir AST node kind.
    pub(crate) kind: ElixirNodeKind,
}
