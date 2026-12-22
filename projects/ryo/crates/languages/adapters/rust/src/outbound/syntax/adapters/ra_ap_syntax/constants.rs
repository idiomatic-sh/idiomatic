//! The text and the kinds the `ra_ap_syntax` adapter's code uses.

use ra_ap_syntax::SyntaxKind;
use ryo_language::NameRef;
use ryo_language::connection::concepts::vocabulary::types::DeclaredColumn;
use ryo_language::connection::concepts::vocabulary::types::SegmentSeparator;
use ryo_language::connection::concepts::vocabulary::types::Spelling;

/// Catalog columns whose identifier spellings are guaranteed to appear verbatim in Rust's token words
/// including raw identifier prefixes.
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

/// Preserve the UTF-8 marker as leading trivia on the outer root.
pub(super) const BOM: &str = "\u{feff}";

/// Suppressing level names.
pub(super) const SILENT_LEVELS: [&str; 2] = ["allow", "expect"];
/// The default diagnostic level.
pub(super) const WARN_LEVEL: &str = "warn";
/// Explicit error levels.
pub(super) const ERROR_LEVELS: [&str; 2] = ["deny", "forbid"];

/// Productions whose roles or tags need right context.
pub(super) const CONTEXTUAL: &[SyntaxKind] = &[
    SyntaxKind::BIN_EXPR,
    SyntaxKind::PREFIX_EXPR,
    SyntaxKind::RANGE_EXPR,
    SyntaxKind::RANGE_PAT,
    SyntaxKind::IMPL,
    SyntaxKind::IF_EXPR,
    SyntaxKind::FOR_EXPR,
    SyntaxKind::WHILE_EXPR,
    SyntaxKind::STMT_LIST,
];
