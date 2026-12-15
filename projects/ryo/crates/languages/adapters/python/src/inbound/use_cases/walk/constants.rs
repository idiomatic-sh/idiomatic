//! Static catalog columns declared for Python source-word screening.

use ryo_language::{DeclaredColumn, NameRef, SegmentSeparator, Spelling};

/// Catalog columns whose identifier spellings are guaranteed to appear in Python's token words
/// (modulo PEP 3131 NFKC normalization on files carrying bare non-ASCII identifier tokens).
pub(super) const PYTHON_SOURCE_WORD_COLUMNS: &[DeclaredColumn] = &[
    DeclaredColumn {
        relation: NameRef("identifier"),
        column: NameRef("name"),
        spelling: Spelling::Whole,
    },
    DeclaredColumn {
        relation: NameRef("function"),
        column: NameRef("name"),
        spelling: Spelling::Whole,
    },
    DeclaredColumn {
        relation: NameRef("parameter"),
        column: NameRef("name"),
        spelling: Spelling::Whole,
    },
    DeclaredColumn {
        relation: NameRef("defines"),
        column: NameRef("name"),
        spelling: Spelling::Whole,
    },
    DeclaredColumn {
        relation: NameRef("binding-event"),
        column: NameRef("name"),
        spelling: Spelling::Whole,
    },
    DeclaredColumn {
        relation: NameRef("binding-read"),
        column: NameRef("name"),
        spelling: Spelling::Whole,
    },
    DeclaredColumn {
        relation: NameRef("lookup-scope"),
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
        relation: NameRef("qualified-name"),
        column: NameRef("path"),
        spelling: Spelling::LastSegment(SegmentSeparator::DOT),
    },
    DeclaredColumn {
        relation: NameRef("static-call"),
        column: NameRef("target"),
        spelling: Spelling::LastSegment(SegmentSeparator::DOT),
    },
    DeclaredColumn {
        relation: NameRef("static-import"),
        column: NameRef("target"),
        spelling: Spelling::LastSegment(SegmentSeparator::DOT),
    },
    DeclaredColumn {
        relation: NameRef("standard-library-import"),
        column: NameRef("target"),
        spelling: Spelling::LastSegment(SegmentSeparator::DOT),
    },
    DeclaredColumn {
        relation: NameRef("decorates"),
        column: NameRef("target"),
        spelling: Spelling::LastSegment(SegmentSeparator::DOT),
    },
    DeclaredColumn {
        relation: NameRef("inherits"),
        column: NameRef("target"),
        spelling: Spelling::LastSegment(SegmentSeparator::DOT),
    },
    DeclaredColumn {
        relation: NameRef("reference"),
        column: NameRef("target"),
        spelling: Spelling::LastSegment(SegmentSeparator::DOT),
    },
];
