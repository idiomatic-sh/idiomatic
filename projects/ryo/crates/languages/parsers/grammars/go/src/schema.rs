//! Pure `#[repr(transparent)]` domain newtypes and data shapes for the Go 1.24 parser.

use ryo_parser::SourceOffset;

/// Compact 4-byte draft AST node index (`NO_NODE` represents absent link).
#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) struct GoDraftNodeId(pub(crate) u32);

/// UTF-8 byte offset within the Go source buffer.
#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) struct GoBytePos(pub(crate) usize);

/// Byte width or digit count returned by lexical scanners.
#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) struct GoByteCount(pub(crate) usize);

/// Index into the pre-lexed Go token vector.
#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) struct GoTokPos(pub(crate) usize);

/// Precomputed matching delimiter token index (`NO_NODE` when unpaired).
#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) struct GoMatchDelim(pub(crate) u32);

/// Expression nesting depth (`< 0` suppresses `T{...}` composite literals in control headers).
#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) struct ExprNest(pub(crate) i32);

/// Binary operator precedence level (`1..=5`).
#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) struct GoPrec(pub(crate) u8);

/// Single UTF-8 byte examined by the Go lexer.
#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) struct GoAsciiByte(pub(crate) u8);

/// 64-bit SWAR word used by byte-lane scanning loops.
#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) struct GoSwarWord(pub(crate) u64);

/// Packed 1-byte metadata flags on [`crate::GoLexToken`].
#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct GoLexFlags(pub u8);

/// Raw 128-bit token mask wrapper for [`crate::GoTokenMask::from_bits`].
#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct GoTokenMaskBits(pub u128);

/// Compact bit index (`0..76`) into [`crate::GoTokenMask`] for a [`crate::GoTokenKind`].
#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct GoTokenBitIndex(pub u32);

/// Borrowed raw UTF-8 source bytes for lexer scanning helpers.
#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct GoSourceBytes<'a>(pub(crate) &'a [u8]);

/// Borrowed UTF-8 source text slice for internal lexer/parser helpers.
#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct GoSourceSlice<'a>(pub(crate) &'a str);

/// Static syntax diagnostic message literal wrapper.
#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct GoSyntaxMsg(pub(crate) &'static str);

/// Single Unicode scalar character examined by Go identifier tables.
#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) struct GoUnicodeChar(pub(crate) char);

/// Numeric Unicode scalar value widened to `u64` for packed table lookup.
#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) struct UnicodeScalar64(pub(crate) u64);

/// Borrowed sorted slice of packed `(lo << 24) | hi` Unicode scalar ranges.
#[repr(transparent)]
#[derive(Clone, Copy, Debug)]
pub(crate) struct UnicodeRangeSlice<'a>(pub(crate) &'a [u64]);

/// Counter of lookahead token inspections under unit tests.
#[cfg(test)]
#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) struct LookaheadSteps(pub(crate) usize);

/// Half-open byte span of a draft AST node in `SourceOffset` coordinates.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct GoDraftSpan {
    /// Inclusive start byte offset.
    pub(crate) start: SourceOffset,
    /// Exclusive end byte offset.
    pub(crate) end: SourceOffset,
}

/// Half-open token-index range `[start, end)` used by Go delimiter lookahead.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct TokRange {
    /// Inclusive start token index.
    pub(crate) start: GoTokPos,
    /// Exclusive end token index.
    pub(crate) end: GoTokPos,
}
