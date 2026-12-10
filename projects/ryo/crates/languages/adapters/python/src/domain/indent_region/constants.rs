//! Schema declaration for Python's named `indent-region` file relation.

use ryo_language::{CellKind, FileColumn, FileRelation, NameRef, name_ref_literal};

/// Query name of Python's lexical indentation-region relation.
pub(crate) const RELATION_NAME: NameRef<'static> = name_ref_literal(b"indent-region");

/// Columns of `indent-region` in emission order.
pub(crate) const COLUMNS: &[FileColumn] = &[
    FileColumn {
        name: name_ref_literal(b"id"),
        kind: CellKind::Node,
    },
    FileColumn {
        name: name_ref_literal(b"parent"),
        kind: CellKind::Node,
    },
    FileColumn {
        name: name_ref_literal(b"indentation"),
        kind: CellKind::Symbol,
    },
    FileColumn {
        name: name_ref_literal(b"start-byte"),
        kind: CellKind::Number,
    },
    FileColumn {
        name: name_ref_literal(b"end-byte"),
        kind: CellKind::Number,
    },
    FileColumn {
        name: name_ref_literal(b"file"),
        kind: CellKind::File,
    },
    FileColumn {
        name: name_ref_literal(b"span"),
        kind: CellKind::Span,
    },
];

/// Lexical INDENT-to-DEDENT intervals with raw indentation and parent identities; root covers the
/// file, leading trivia before INDENT remains outside, and trailing trivia before DEDENT remains
/// inside.
pub(crate) const INDENT_REGION: FileRelation = FileRelation {
    name: RELATION_NAME,
    columns: COLUMNS,
};

/// Why a partial token stream supplies no complete indentation-region facts.
pub(crate) const INCOMPLETE: &str =
    "indentation regions require a complete balanced lexical stream";
