//! Language typing forms relevant to the context of quoted expressions.
use ryo_language::Position;
/// Resolved standard-library typing forms, distinct from names with the same spelling.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum TypingForm {
    /// Arguments are literal values rather than type expressions.
    Literal,
    /// Only the first argument is a type; remaining arguments are metadata.
    Annotated,
    /// Its first positional or `typ` argument is a type expression.
    Cast,
    /// Its second positional or `tp` argument is a type expression.
    NewType,
    /// Constraints, bounds, and defaults are type expressions; the name is a value.
    TypeVar,
    /// An explicit annotation marking a type alias value.
    TypeAlias,
    /// A local, unknown, or unrelated imported object.
    Other,
    /// A resolved generic type constructor whose subscription operands are types.
    Generic,
}

/// Whether a syntactic operand carries a type expression.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum TypeContext {
    /// Quoted text is parsed as a type expression.
    Type,
    /// Quoted text remains an ordinary runtime value.
    Value,
}

/// Operations selected for one worker.
pub(super) struct SemanticSyntaxInputs<N, Voc> {
    /// Selected spelling.
    pub(super) spelling: Voc,
    /// Selected nodes.
    pub(super) nodes: N,
}

/// Call arguments in source order, preserving keyword positions.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Operand {
    /// A positional expression.
    Expression(Position),
    /// A named argument.
    Keyword(Position),
}
