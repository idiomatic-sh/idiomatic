//! Static catalog columns declared for Python source-word screening.

use ryo_language::{DeclaredColumn, SegmentSeparator, Spelling, name_ref_literal};

/// Catalog columns whose identifier spellings are guaranteed to appear in Python's token words
/// (modulo PEP 3131 NFKC normalization on files carrying bare non-ASCII identifier tokens).
pub(super) const PYTHON_SOURCE_WORD_COLUMNS: &[DeclaredColumn] = &[
    DeclaredColumn {
        relation: name_ref_literal(b"identifier"),
        column: name_ref_literal(b"name"),
        spelling: Spelling::Whole,
    },
    DeclaredColumn {
        relation: name_ref_literal(b"function"),
        column: name_ref_literal(b"name"),
        spelling: Spelling::Whole,
    },
    DeclaredColumn {
        relation: name_ref_literal(b"parameter"),
        column: name_ref_literal(b"name"),
        spelling: Spelling::Whole,
    },
    DeclaredColumn {
        relation: name_ref_literal(b"defines"),
        column: name_ref_literal(b"name"),
        spelling: Spelling::Whole,
    },
    DeclaredColumn {
        relation: name_ref_literal(b"binding-event"),
        column: name_ref_literal(b"name"),
        spelling: Spelling::Whole,
    },
    DeclaredColumn {
        relation: name_ref_literal(b"binding-read"),
        column: name_ref_literal(b"name"),
        spelling: Spelling::Whole,
    },
    DeclaredColumn {
        relation: name_ref_literal(b"lookup-scope"),
        column: name_ref_literal(b"name"),
        spelling: Spelling::Whole,
    },
    DeclaredColumn {
        relation: name_ref_literal(b"resolves"),
        column: name_ref_literal(b"name"),
        spelling: Spelling::Whole,
    },
    DeclaredColumn {
        relation: name_ref_literal(b"static-import"),
        column: name_ref_literal(b"binding"),
        spelling: Spelling::Whole,
    },
    DeclaredColumn {
        relation: name_ref_literal(b"qualified-name"),
        column: name_ref_literal(b"path"),
        spelling: Spelling::LastSegment(SegmentSeparator::DOT),
    },
    DeclaredColumn {
        relation: name_ref_literal(b"static-call"),
        column: name_ref_literal(b"target"),
        spelling: Spelling::LastSegment(SegmentSeparator::DOT),
    },
    DeclaredColumn {
        relation: name_ref_literal(b"static-import"),
        column: name_ref_literal(b"target"),
        spelling: Spelling::LastSegment(SegmentSeparator::DOT),
    },
    DeclaredColumn {
        relation: name_ref_literal(b"standard-library-import"),
        column: name_ref_literal(b"target"),
        spelling: Spelling::LastSegment(SegmentSeparator::DOT),
    },
    DeclaredColumn {
        relation: name_ref_literal(b"decorates"),
        column: name_ref_literal(b"target"),
        spelling: Spelling::LastSegment(SegmentSeparator::DOT),
    },
    DeclaredColumn {
        relation: name_ref_literal(b"inherits"),
        column: name_ref_literal(b"target"),
        spelling: Spelling::LastSegment(SegmentSeparator::DOT),
    },
    DeclaredColumn {
        relation: name_ref_literal(b"reference"),
        column: name_ref_literal(b"target"),
        spelling: Spelling::LastSegment(SegmentSeparator::DOT),
    },
];
