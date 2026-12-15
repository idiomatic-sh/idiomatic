//! Static catalog columns declared for Python source-word screening.

use ryo_language::{DeclaredColumn, NameRef, SegmentSeparator, Spelling};

/// Catalog columns whose identifier spellings are guaranteed to appear in Python's token words
/// (modulo PEP 3131 NFKC normalization on files carrying bare non-ASCII identifier tokens).
pub(super) const PYTHON_SOURCE_WORD_COLUMNS: &[DeclaredColumn] = &[
    DeclaredColumn {
        relation: NameRef::literal("identifier"),
        column: NameRef::literal("name"),
        spelling: Spelling::Whole,
    },
    DeclaredColumn {
        relation: NameRef::literal("function"),
        column: NameRef::literal("name"),
        spelling: Spelling::Whole,
    },
    DeclaredColumn {
        relation: NameRef::literal("parameter"),
        column: NameRef::literal("name"),
        spelling: Spelling::Whole,
    },
    DeclaredColumn {
        relation: NameRef::literal("defines"),
        column: NameRef::literal("name"),
        spelling: Spelling::Whole,
    },
    DeclaredColumn {
        relation: NameRef::literal("binding-event"),
        column: NameRef::literal("name"),
        spelling: Spelling::Whole,
    },
    DeclaredColumn {
        relation: NameRef::literal("binding-read"),
        column: NameRef::literal("name"),
        spelling: Spelling::Whole,
    },
    DeclaredColumn {
        relation: NameRef::literal("lookup-scope"),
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
        relation: NameRef::literal("qualified-name"),
        column: NameRef::literal("path"),
        spelling: Spelling::LastSegment(SegmentSeparator::DOT),
    },
    DeclaredColumn {
        relation: NameRef::literal("static-call"),
        column: NameRef::literal("target"),
        spelling: Spelling::LastSegment(SegmentSeparator::DOT),
    },
    DeclaredColumn {
        relation: NameRef::literal("static-import"),
        column: NameRef::literal("target"),
        spelling: Spelling::LastSegment(SegmentSeparator::DOT),
    },
    DeclaredColumn {
        relation: NameRef::literal("standard-library-import"),
        column: NameRef::literal("target"),
        spelling: Spelling::LastSegment(SegmentSeparator::DOT),
    },
    DeclaredColumn {
        relation: NameRef::literal("decorates"),
        column: NameRef::literal("target"),
        spelling: Spelling::LastSegment(SegmentSeparator::DOT),
    },
    DeclaredColumn {
        relation: NameRef::literal("inherits"),
        column: NameRef::literal("target"),
        spelling: Spelling::LastSegment(SegmentSeparator::DOT),
    },
    DeclaredColumn {
        relation: NameRef::literal("reference"),
        column: NameRef::literal("target"),
        spelling: Spelling::LastSegment(SegmentSeparator::DOT),
    },
];
