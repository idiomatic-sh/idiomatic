//! The types of the `syntax` port: plain data, public fields and derives, with no constructor and no inherent impl.

/// The bytes of a Python file, borrowed: what the port reads into a table. Python source is UTF-8; bytes that are not are read as
/// text the lexer could not read, at the offsets they have in the file.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct SyntaxSource<'a>(pub &'a [u8]);

/// The Python source form inferred from a path by the Python parse contract.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum PythonSourceKind {
    /// An executable Python module (`.py`).
    Python,
    /// A type stub (`.pyi`).
    Stub,
}

/// How much of what is said of a file a walk reports.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ReportedSyntax {
    /// Everything: the library's errors, the language's own validation and what `CPython` refuses.
    Every,
    /// Only what leaves the tree or the tokens incomplete: nothing reads the reports themselves.
    Refusals,
}

/// Whether the caller needs the typed Ruff AST kept alive through `Walked::Whole`, or only needs
/// the finalized `FileTree`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum SyntaxRetention {
    /// Keep parsed ASTs and typed node vectors alive through `Walked::Whole`.
    KeepAst,
    /// Release parsed ASTs and typed node vectors before embedding simple string annotations and
    /// finalizing `FileTree`.
    DropAstBeforeFinish,
}

/// Per-walk options passed to `SyntaxPort::read`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct WalkOptions {
    /// Python vs stub source form.
    pub(crate) source_kind: PythonSourceKind,
    /// Diagnostic reporting level.
    pub(crate) reported: ReportedSyntax,
    /// Whether the caller requested grammar field codes on emitted tree elements.
    pub(crate) emit_fields: ryo_language::FieldRequest,
    /// Whether the caller needs the typed Ruff AST kept alive through `Walked::Whole`.
    pub(crate) retention: SyntaxRetention,
}
