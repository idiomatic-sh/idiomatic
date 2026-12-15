//! Declaration of Rust's language-owned `mention` named relation.

use ryo_language::{CellKind, FileColumn, FileRelation, NameRef};

/// Name of the `mention` file-scope relation.
pub(crate) const RELATION_NAME: NameRef<'static> = NameRef("mention");
/// Column name for the identifier node in the token tree.
pub(crate) const COLUMN_OCCURRENCE: NameRef<'static> = NameRef("occurrence");
/// Column name for the enclosing owner node.
pub(crate) const COLUMN_OWNER: NameRef<'static> = NameRef("owner");
/// Column name for the mentioned identifier text.
pub(crate) const COLUMN_TARGET: NameRef<'static> = NameRef("target");
/// Column name for the containing file id.
pub(crate) const COLUMN_FILE: NameRef<'static> = NameRef("file");
/// Column name for the source byte span.
pub(crate) const COLUMN_SPAN: NameRef<'static> = NameRef("span");

/// Columns of the `mention` relation in emission order.
const COLUMNS: [FileColumn; 5] = [
    FileColumn {
        name: COLUMN_OCCURRENCE,
        kind: CellKind::Node,
    },
    FileColumn {
        name: COLUMN_OWNER,
        kind: CellKind::Node,
    },
    FileColumn {
        name: COLUMN_TARGET,
        kind: CellKind::Symbol,
    },
    FileColumn {
        name: COLUMN_FILE,
        kind: CellKind::File,
    },
    FileColumn {
        name: COLUMN_SPAN,
        kind: CellKind::Span,
    },
];

/// The `mention` relation: an identifier written inside a macro call's token tree.
pub(crate) const MENTION: FileRelation = FileRelation {
    name: RELATION_NAME,
    columns: &COLUMNS,
};
