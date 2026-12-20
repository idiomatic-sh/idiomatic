//! Independent retained raw-token parse results and source occurrences.
use crate::domain::format_syntax::types::{FormatCharacter, FormatFieldOrdinal, FormatParseResult};
use ryo_language::Position;

/// Whether every original segment was observed completely.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum RawCompleteness {
    /// Every original segment was observed completely.
    Complete,
}
/// A preserved logical source token, including its envelope.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct RawFormatToken<'a>(pub &'a str);
/// The exact borrowed body inside a validated original token envelope.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct RawFormatBody<'a>(pub &'a str);
impl From<RawCompleteness> for bool {
    fn from(value: RawCompleteness) -> Self {
        value == RawCompleteness::Complete
    }
}

/// Stable categories reported by the brace field parser.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum BraceFormatError {
    /// A bracket opened without a matching closing bracket.
    UnmatchedBracket,
    /// A closing brace appeared where a field was expected.
    MissingStartBracket,
    /// A format field nested more than one level.
    PlaceholderRecursionExceeded,
    /// A field conversion contains zero or multiple characters.
    UnknownConversion,
    /// A field has an empty attribute or index.
    EmptyAttribute,
    /// A field index has no closing bracket.
    MissingRightBracket,
    /// Text followed a bracket index without a dot or another bracket.
    InvalidCharacterAfterRightBracket,
}

/// The root selector written in one brace field.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum BraceSelector {
    /// Automatic positional numbering.
    Automatic {
        /// The next implicit positional argument.
        index: BraceArgumentIndex,
        /// Whether the index exceeds the relation's signed integer range.
        overflow: SelectorRange,
    },
    /// An explicit positional index. `overflow` means it fits `usize` but not `i64`.
    Index {
        /// The parsed positional argument index.
        index: BraceArgumentIndex,
        /// Whether the index exceeds the relation's signed integer range.
        overflow: SelectorRange,
        /// Its exact decimal spelling.
        text: BraceSelectorText,
    },
    /// A keyword selector, including digit strings larger than `usize` per upstream behavior.
    Keyword(BraceSelectorText),
}

/// Where a field appears relative to its owning placeholder.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum BraceFieldContext {
    /// A field in the decoded string itself.
    Literal,
    /// A field nested in its parent's format specification.
    FormatSpec {
        /// The outer field whose format specification contains this field.
        parent_ordinal: FormatFieldOrdinal,
    },
}

/// One field occurrence in source traversal order.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct BraceFormatField {
    /// Zero-based order: outer fields precede fields in their format specifications.
    pub ordinal: FormatFieldOrdinal,
    /// The owning top-level field, or no parent for a literal field.
    pub context: BraceFieldContext,
    /// Its root selector.
    pub selector: BraceSelector,
    /// Decoded text after an explicit colon; absence differs from an empty spec.
    pub format_spec: Option<BraceSpecText>,
    /// Complete selector path before conversion/specification.
    pub selector_text: BraceSelectorText,
    /// Explicit conversion; absence preserves the original value protocol.
    pub conversion: Option<FormatCharacter>,
}

/// Successfully parsed field sequence and upstream-compatible selector counts.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct ParsedBraceFormat {
    /// Fields, preserving duplicate occurrences and traversal order.
    pub fields: Vec<BraceFormatField>,
    /// Number of automatic positional selectors.
    pub automatic_count: BraceFieldCount,
    /// Number of explicit positional selectors.
    pub indexed_count: BraceFieldCount,
    /// Number of keyword selectors.
    pub keyword_count: BraceFieldCount,
    /// Number of fields nested in format specifications.
    pub nested_field_count: BraceFieldCount,
}

/// The parser outcome for one distinct decoded input.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum BraceFormatResult {
    /// Parsed, including a valid format with no fields.
    Parsed(ParsedBraceFormat),
    /// Invalid format syntax or field name.
    Malformed(BraceFormatError),
}

/// Whether an argument index fits the relation's signed integer range.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum SelectorRange {
    /// The index fits within `i64`.
    Representable,
    /// The index overflows `i64`.
    Overflow,
}
impl From<bool> for SelectorRange {
    fn from(overflow: bool) -> Self {
        if overflow {
            Self::Overflow
        } else {
            Self::Representable
        }
    }
}
impl From<SelectorRange> for bool {
    fn from(range: SelectorRange) -> Self {
        range == SelectorRange::Overflow
    }
}

/// Positional argument selected by one brace field.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct BraceArgumentIndex(pub usize);
/// The exact selector path or decimal selector spelling.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct BraceSelectorText(pub String);
/// Decoded format-spec text after an explicit colon.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct BraceSpecText(pub String);
/// Number of fields in one brace-selector category.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct BraceFieldCount(pub usize);

/// Position of a string token within its literal, starting at zero.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct SegmentOrdinal(pub(crate) usize);

/// One source token from a literal with complete grammar answers.
#[derive(Debug)]
pub(crate) struct RawSegment {
    /// Constant owning this token.
    pub(crate) id: Position,
    /// String token in the source file.
    pub(crate) token: Position,
    /// Token position within its literal, starting at zero.
    pub(crate) ordinal: SegmentOrdinal,
    /// Grammar answer for the original token spelling.
    pub(crate) result: FormatParseResult,
}

/// One token's percent-format grammar answer in a string literal's parse batch.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum FormatParseSlot {
    /// The token produced a grammar answer.
    Parsed(FormatParseResult),
    /// The token could not be parsed as an ordinary string segment.
    Unparsed,
}

impl From<Option<FormatParseResult>> for FormatParseSlot {
    fn from(value: Option<FormatParseResult>) -> Self {
        match value {
            Some(result) => Self::Parsed(result),
            None => Self::Unparsed,
        }
    }
}

impl From<FormatParseSlot> for Option<FormatParseResult> {
    fn from(value: FormatParseSlot) -> Self {
        match value {
            FormatParseSlot::Parsed(result) => Some(result),
            FormatParseSlot::Unparsed => None,
        }
    }
}

/// One item in a stream of raw format segments across string literals.
#[derive(Debug)]
pub(crate) enum RawSegmentItem {
    /// A complete raw format segment.
    Segment(RawSegment),
    /// A literal whose raw format grammar answers were incomplete.
    Missing,
}

impl From<Option<RawSegment>> for RawSegmentItem {
    fn from(value: Option<RawSegment>) -> Self {
        match value {
            Some(segment) => Self::Segment(segment),
            None => Self::Missing,
        }
    }
}
