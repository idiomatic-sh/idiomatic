//! The text and the kinds the `ra_ap_syntax` adapter's code uses.

use ra_ap_syntax::SyntaxKind;
use ryo_language::{DeclaredColumn, NameRef, SegmentSeparator, Spelling};

/// Catalog columns whose identifier spellings are guaranteed to appear verbatim in Rust's token words
/// (preserving raw identifier `r#` prefixes; `string-literal.value` is excluded because Rust stores
/// decoded string values in `PropertyId(0)` rather than decoded token words).
pub(super) const RUST_SOURCE_WORD_COLUMNS: &[DeclaredColumn] = &[
    DeclaredColumn {
        relation: NameRef("function"),
        column: NameRef("name"),
        spelling: Spelling::Whole,
    },
    DeclaredColumn {
        relation: NameRef("defines"),
        column: NameRef("name"),
        spelling: Spelling::Whole,
    },
    DeclaredColumn {
        relation: NameRef("parameter"),
        column: NameRef("name"),
        spelling: Spelling::Whole,
    },
    DeclaredColumn {
        relation: NameRef("resolves"),
        column: NameRef("name"),
        spelling: Spelling::Whole,
    },
    DeclaredColumn {
        relation: NameRef("static-import"),
        column: NameRef("binding"),
        spelling: Spelling::Whole,
    },
    DeclaredColumn {
        relation: NameRef("static-call"),
        column: NameRef("target"),
        spelling: Spelling::LastSegment(SegmentSeparator::COLON),
    },
    DeclaredColumn {
        relation: NameRef("static-import"),
        column: NameRef("target"),
        spelling: Spelling::LastSegment(SegmentSeparator::COLON),
    },
    DeclaredColumn {
        relation: NameRef("reference"),
        column: NameRef("target"),
        spelling: Spelling::LastSegment(SegmentSeparator::COLON),
    },
    DeclaredColumn {
        relation: NameRef("attribute-path"),
        column: NameRef("name"),
        spelling: Spelling::LastSegment(SegmentSeparator::COLON),
    },
    DeclaredColumn {
        relation: NameRef("decorates"),
        column: NameRef("target"),
        spelling: Spelling::LastSegment(SegmentSeparator::COLON),
    },
    DeclaredColumn {
        relation: NameRef("inherits"),
        column: NameRef("target"),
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
