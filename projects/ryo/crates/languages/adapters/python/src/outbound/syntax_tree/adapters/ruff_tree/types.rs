//! Zero-copy node handles and worker scratch for `ruff_tree`.

use crate::domain::labels::types::Field;
use ruff_python_ast::AnyNodeRef;
use ruff_text_size::Ranged as _;
use ryo_language::FieldCode;

/// Enclosing parent pointer for context-sensitive Python field assignment.
#[derive(Clone, Copy, Debug)]
pub(super) enum ParentNode<'ast> {
    /// Outermost module root has no parent.
    Root,
    /// Direct enclosing AST node.
    Node(AnyNodeRef<'ast>),
}

/// Active interpolation string context inherited by descendants.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum StringContext {
    /// Ordinary code or f-string (`FormattedValue`).
    Formatted,
    /// Template string (`Interpolation`).
    Template,
}

/// Zero-copy borrowed handle into a live `ruff_python_parser::Parsed<Mod>`.
#[derive(Clone, Copy, Debug)]
pub(crate) struct PyNode<'ast> {
    /// Borrowed native Ruff AST node reference.
    pub(super) ast: AnyNodeRef<'ast>,
    /// Enclosing parent node for context-dependent field roles (`Arguments`, `ParameterWithDefault`).
    pub(super) parent: ParentNode<'ast>,
    /// Incoming ASDL field under `parent`.
    pub(super) field: Field,
    /// Pre-encoded vocabulary field code.
    pub(super) field_code: FieldCode,
    /// Active string interpolation context.
    pub(super) strings: StringContext,
}

impl PartialEq for PyNode<'_> {
    fn eq(&self, other: &Self) -> bool {
        self.ast.kind() == other.ast.kind()
            && self.ast.range() == other.ast.range()
            && self.field == other.field
            && self.strings == other.strings
    }
}

impl Eq for PyNode<'_> {}

/// Worker-local reusable parse scratch retained across Python files.
#[derive(Debug, Default)]
pub(crate) struct RuffTreeStorage;

/// Failure while extracting a node-local Python language fact.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum FactMiss {
    /// Property is valid for Python generally but does not apply to this node.
    Inapplicable,
    /// Numeric value exceeds the query integer domain.
    Overflow,
}
