//! Shared value types owned by the language interface (`ByteSlice`, `ValidatedSource`,
//! `SourcePath`, `FixedWord`, `FixedNames`).

use ryo_relations::table::types::{ByteSpan, NameText};
use std::borrow::Cow;
use std::slice::Iter;

/// Original bytes borrowed for the duration of a parser visit.
type SourceBytes<'a> = &'a [u8];
/// Contiguous UTF-8 within the original source.
type SourceText<'a> = &'a str;
/// Absolute byte index in a parser input.
type SourceIndex = usize;

/// A borrowed slice of source bytes.
#[derive(Clone, Copy, Debug, Eq)]
pub struct ByteSlice<'a>(pub(crate) SourceBytes<'a>, pub(crate) ValidationState<'a>);

/// Nonempty valid text following one or more malformed UTF-8 sequences.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SourceRun<'a> {
    /// Offset of the first valid byte.
    pub start: SourceIndex,
    /// Borrowed UTF-8 run.
    pub text: SourceText<'a>,
}

/// Single validation of a parser input, preserving malformed bytes and the original BOM.
#[derive(Debug, PartialEq, Eq)]
pub struct ValidatedSource<'a> {
    /// Original input including invalid suffixes.
    pub(crate) bytes: SourceBytes<'a>,
    /// Longest valid prefix, normally the entire file.
    pub(crate) prefix: SourceText<'a>,
    /// Valid runs after the prefix, indexed by original byte offset.
    pub(crate) recovery: SourceRuns<'a>,
    /// Widths in diagnostic order. All omitted trailing widths are one byte.
    pub(crate) widths: Cow<'a, [InvalidWidth]>,
}

/// Borrowed validated source paired with a byte span to project into `SymbolText`.
#[derive(Clone, Copy, Debug)]
pub struct ValidatedSpan<'r, 'a> {
    /// Validated source bytes.
    pub source: &'r ValidatedSource<'a>,
    /// Half-open byte span within `source`.
    pub span: ByteSpan,
}

/// Validation owns recovery ranges until the end of the visit.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum SourceRuns<'a> {
    /// First validation of a file.
    Owned(Vec<SourceRun<'a>>),
    /// A subsequent reader borrowing the same ranges.
    Borrowed(&'a [SourceRun<'a>]),
}

/// A malformed UTF-8 sequence occupies at most three bytes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct InvalidWidth(pub(crate) u8);

/// One original byte range per UTF-8 diagnostic, including adjacent errors.
#[derive(Debug)]
pub struct InvalidSequences<'a> {
    /// Next byte to inspect.
    pub(super) at: SourceIndex,
    /// End of input, including any invalid suffix.
    pub(super) end: SourceIndex,
    /// Remaining valid text to skip.
    pub(super) runs: &'a [SourceRun<'a>],
    /// Remaining explicit diagnostic widths.
    pub(super) widths: Iter<'a, InvalidWidth>,
}

impl<'a> From<ByteSlice<'a>> for &'a [u8] {
    #[inline]
    fn from(slice: ByteSlice<'a>) -> Self {
        slice.0
    }
}

/// A repository-relative file path borrowed from the caller.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct SourcePath<'a>(&'a str);

impl AsRef<str> for SourcePath<'_> {
    #[inline]
    fn as_ref(&self) -> &str {
        self.0
    }
}

impl<'a> From<&'a str> for SourcePath<'a> {
    #[inline]
    fn from(path: &'a str) -> Self {
        Self(path)
    }
}

impl<'a> From<SourcePath<'a>> for &'a str {
    #[inline]
    fn from(path: SourcePath<'a>) -> Self {
        path.0
    }
}

/// Zero-based place handle into a language's fixed names (`WalkVocabulary::fixed`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct FixedWord(pub(super) u32);

impl From<u32> for FixedWord {
    fn from(value: u32) -> Self {
        Self(value)
    }
}

impl From<FixedWord> for u32 {
    fn from(value: FixedWord) -> Self {
        value.0
    }
}

/// Fixed word spellings declared by a language's vocabulary.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FixedNames(pub Vec<NameText<'static>>);

/// Status of UTF-8 validation on a borrowed input.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ValidationState<'a> {
    /// Original bytes supplied directly by the caller.
    Raw,
    /// Borrow the previously computed recovery information.
    Validated(&'a ValidatedSource<'a>),
}
