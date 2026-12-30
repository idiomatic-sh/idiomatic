//! Pure `#[repr(transparent)]` domain newtypes and data shapes for the standalone Haskell parser.

use ryo_parser::SourceOffset;

/// Compact 4-byte draft AST node index (`NO_NODE` represents absent link).
#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) struct HsDraftNodeId(pub(crate) u32);

/// Optional [`HsDraftNodeId`] avoiding bare `Option`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum HsOptionalIdx {
    /// No node index present.
    Absent,
    /// Valid draft arena node index.
    At(HsDraftNodeId),
}

/// UTF-8 byte offset within the Haskell source buffer.
#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) struct HsBytePos(pub(crate) usize);

/// Index into the pre-lexed Haskell token vector.
#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) struct HsTokPos(pub(crate) usize);

/// Optional [`HsTokPos`] avoiding bare `Option`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum HsOptionalTokPos {
    /// No token position matched.
    Absent,
    /// Matched token position.
    At(HsTokPos),
}

/// Precomputed matching delimiter token index (`NO_NODE` when unpaired).
#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) struct HsPairedDelim(pub(crate) u32);

/// 1-based visual column (tabs expanded to multiples of 8 per Haskell 2010 §10.3; `0` = none/EOF).
#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct VisualCol(pub u32);

/// Packed 1-byte `TOK_*` metadata flags on [`crate::HaskellLexToken`].
#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct HaskellLexFlags(pub u8);

/// Compact bit position (`0..82`) for [`crate::HaskellTokenMask`].
#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct HaskellTokenBitIndex(pub u32);

/// Raw 128-bit token mask wrapper for [`crate::HaskellTokenMask::from_bits`].
#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct HaskellTokenMaskBits(pub u128);

/// Single UTF-8 byte examined by the Haskell lexer.
#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) struct HsAsciiByte(pub(crate) u8);

/// Single Unicode scalar examined by Haskell symbol/identifier classifiers.
#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) struct HsUnicodeScalar(pub(crate) char);

/// Nesting depth counter for comments, unboxed tuples, or quotes.
#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) struct NestDepth(pub(crate) u32);

/// Column width count returned by identifier/symbol scanners.
#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) struct ColWidth(pub(crate) u32);

/// Number of `ConId .` qualification prefix segments at a token position.
#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) struct QualSegCount(pub(crate) usize);

/// Borrowed raw UTF-8 source bytes for Haskell lexer helpers.
#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct HsSourceBytes<'a>(pub(crate) &'a [u8]);

/// Borrowed UTF-8 source text slice for internal lexer/parser helpers.
#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct HsSourceSlice<'a>(pub(crate) &'a str);

/// Static contextual keyword text wrapper.
#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct KeywordName(pub(crate) &'static str);

/// Half-open byte span of a draft AST node in `SourceOffset` coordinates.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct HsDraftSpan {
    /// Inclusive start byte offset.
    pub(crate) start: SourceOffset,
    /// Exclusive end byte offset.
    pub(crate) end: SourceOffset,
}

/// Updated `(pos, col)` cursor position after advancing one step in a quote scanner.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct StepPosCol {
    /// Updated byte offset.
    pub(crate) pos: HsBytePos,
    /// Updated 1-based visual column.
    pub(crate) col: VisualCol,
}

/// Parsed export/import item head alongside its inclusive start offset.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct HeaderItemHead {
    /// Allocated `Export` or `ImportName` draft node index.
    pub(crate) item: HsDraftNodeId,
    /// Inclusive start byte offset of `item`.
    pub(crate) start: SourceOffset,
}
