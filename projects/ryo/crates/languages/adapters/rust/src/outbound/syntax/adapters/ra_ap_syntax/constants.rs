//! The text and the kinds the `ra_ap_syntax` adapter's code uses.

use ra_ap_syntax::SyntaxKind;
use ryo_language::NameRef;
use ryo_language::connection::concepts::vocabulary::types::DeclaredColumn;
use ryo_language::connection::concepts::vocabulary::types::SegmentSeparator;
use ryo_language::connection::concepts::vocabulary::types::Spelling;

/// Catalog columns whose identifier spellings are guaranteed to appear verbatim in Rust's token words
/// (preserving raw identifier `r#` prefixes; `string-literal.value` is excluded because Rust stores
/// decoded string values in `PropertyId(0)` rather than decoded token words).
pub(super) const RUST_SOURCE_WORD_COLUMNS: &[DeclaredColumn] = &[
    DeclaredColumn {
        relation: NameRef::literal("function"),
        column: NameRef::literal("name"),
        spelling: Spelling::Whole,
    },
    DeclaredColumn {
        relation: NameRef::literal("defines"),
        column: NameRef::literal("name"),
        spelling: Spelling::Whole,
    },
    DeclaredColumn {
        relation: NameRef::literal("parameter"),
        column: NameRef::literal("name"),
        spelling: Spelling::Whole,
    },
    DeclaredColumn {
        relation: NameRef::literal("resolves"),
        column: NameRef::literal("name"),
        spelling: Spelling::Whole,
    },
    DeclaredColumn {
        relation: NameRef::literal("static-import"),
        column: NameRef::literal("binding"),
        spelling: Spelling::Whole,
    },
    DeclaredColumn {
        relation: NameRef::literal("static-call"),
        column: NameRef::literal("target"),
        spelling: Spelling::LastSegment(SegmentSeparator::COLON),
    },
    DeclaredColumn {
        relation: NameRef::literal("static-import"),
        column: NameRef::literal("target"),
        spelling: Spelling::LastSegment(SegmentSeparator::COLON),
    },
    DeclaredColumn {
        relation: NameRef::literal("reference"),
        column: NameRef::literal("target"),
        spelling: Spelling::LastSegment(SegmentSeparator::COLON),
    },
    DeclaredColumn {
        relation: NameRef::literal("attribute-path"),
        column: NameRef::literal("name"),
        spelling: Spelling::LastSegment(SegmentSeparator::COLON),
    },
    DeclaredColumn {
        relation: NameRef::literal("decorates"),
        column: NameRef::literal("target"),
        spelling: Spelling::LastSegment(SegmentSeparator::COLON),
    },
    DeclaredColumn {
        relation: NameRef::literal("inherits"),
        column: NameRef::literal("target"),
        spelling: Spelling::LastSegment(SegmentSeparator::COLON),
    },
];

/// The macro whose arguments are the elements of an array, or an element and its count.
pub(super) const VEC: &str = "vec";

/// What an argument list read as one parenthesized expression parses to: a tuple, or the parentheses around one argument.
pub(super) const LIST_ROOTS: [SyntaxKind; 2] = [SyntaxKind::TUPLE_EXPR, SyntaxKind::PAREN_EXPR];

/// What `vec!`'s arguments read as one bracketed expression parse to.
pub(super) const ARRAY_ROOTS: [SyntaxKind; 1] = [SyntaxKind::ARRAY_EXPR];

/// The macro whose arguments after the first are a pattern.
pub(super) const MATCHES: &str = "matches";

/// A carriage return and a line feed, which a raw string reads as one line feed.
pub(super) const CRLF: &str = "\r\n";

/// A line feed.
pub(super) const LF: &str = "\n";

/// What a byte that is not part of a character is read as: one byte the lexer reports, so the offsets of the rest do not move.
pub(super) const UNREADABLE: char = '\u{1}';
