//! Schema declaration for Python's named `indent-region` file relation.

use ryo_language::CellKind;
use ryo_language::NameRef;
use ryo_language::connection::types::FileColumn;
use ryo_language::connection::types::FileRelation;

/// Query name of Python's lexical indentation-region relation.
pub(crate) const RELATION_NAME: NameRef<'static> = NameRef::literal("indent-region");

/// Columns of `indent-region` in emission order.
pub(crate) const COLUMNS: &[FileColumn] = &[
    FileColumn {
        name: NameRef::literal("id"),
        kind: CellKind::Node,
    },
    FileColumn {
        name: NameRef::literal("parent"),
        kind: CellKind::Node,
    },
    FileColumn {
        name: NameRef::literal("indentation"),
        kind: CellKind::Symbol,
    },
    FileColumn {
        name: NameRef::literal("start-byte"),
        kind: CellKind::Number,
    },
    FileColumn {
        name: NameRef::literal("end-byte"),
        kind: CellKind::Number,
    },
    FileColumn {
        name: NameRef::literal("file"),
        kind: CellKind::File,
    },
    FileColumn {
        name: NameRef::literal("span"),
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
