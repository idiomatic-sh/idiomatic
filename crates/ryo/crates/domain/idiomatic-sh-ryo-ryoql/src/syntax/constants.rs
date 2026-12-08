//! The names of the winnow adapter: the words and marks RyoQL is written with. Text enters the
//! engine here; the parsers match on these variants, never on text of their own.

/// A word of the grammar.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Keyword {
    /// `param`.
    Param,
    /// `import`.
    Import,
    /// `input`.
    Input,
    /// `output`.
    Output,
    /// `return`.
    Return,
    /// `relation`.
    Relation,
    /// `let`.
    Let,
    /// `emit`.
    Emit,
    /// `observe`.
    Observe,
    /// `subject`.
    Subject,
    /// `key`.
    Key,
    /// `select`.
    Select,
    /// `from`.
    From,
    /// `as`.
    As,
    /// `join`.
    Join,
    /// `on`.
    On,
    /// `where`.
    Where,
    /// `and`.
    And,
    /// `or`.
    Or,
    /// `not`.
    Not,
    /// `in`.
    In,
    /// `glob_any`.
    GlobAny,
    /// `float_text_gte`.
    FloatTextGte,
    /// `numeric_gte`.
    NumericGte,
    /// `integer_successor`.
    IntegerSuccessor,
    /// `starts_with`.
    StartsWith,
    /// `matches`.
    Matches,
    /// `ends_with`.
    EndsWith,
    /// `concat`.
    Concat,
    /// `pascal`.
    Pascal,
    /// `camel`.
    Camel,
    /// `snake`.
    Snake,
    /// `kebab`.
    Kebab,
    /// `lower`.
    Lower,
    /// `natural_lt`.
    NaturalLt,
}

/// A mark of the grammar made of more than one character.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Mark {
    /// `!=`.
    Different,
    /// `<=`.
    AtMost,
    /// `>=`.
    AtLeast,
}

/// The text of a keyword.
#[must_use = "inspect the borrowed spelling before dropping its owner"]
pub(crate) fn keyword_text(keyword: Keyword) -> &'static str {
    match keyword {
        Keyword::Param => "param",
        Keyword::Import => "import",
        Keyword::Input => "input",
        Keyword::Output => "output",
        Keyword::Return => "return",
        Keyword::Relation => "relation",
        Keyword::Let => "let",
        Keyword::Emit => "emit",
        Keyword::Observe => "observe",
        Keyword::Subject => "subject",
        Keyword::Key => "key",
        Keyword::Select => "select",
        Keyword::From => "from",
        Keyword::As => "as",
        Keyword::Join => "join",
        Keyword::On => "on",
        Keyword::Where => "where",
        Keyword::And => "and",
        Keyword::Or => "or",
        Keyword::Not => "not",
        Keyword::In => "in",
        Keyword::GlobAny => "glob_any",
        Keyword::NaturalLt => "natural_lt",
        Keyword::FloatTextGte => "float_text_gte",
        Keyword::NumericGte => "numeric_gte",
        Keyword::IntegerSuccessor => "integer_successor",
        Keyword::StartsWith => "starts_with",
        Keyword::Matches => "matches",
        Keyword::EndsWith => "ends_with",
        Keyword::Concat => "concat",
        Keyword::Pascal => "pascal",
        Keyword::Camel => "camel",
        Keyword::Snake => "snake",
        Keyword::Kebab => "kebab",
        Keyword::Lower => "lower",
    }
}

/// The text of a mark.
#[must_use = "inspect the borrowed spelling before dropping its owner"]
pub(crate) fn mark_text(mark: Mark) -> &'static str {
    match mark {
        Mark::Different => "!=",
        Mark::AtMost => "<=",
        Mark::AtLeast => ">=",
    }
}

/// What the grammar expects when a text stops making sense and winnow said nothing more.
#[must_use = "use the returned source information in the calling operation"]
pub(crate) fn expectation() -> &'static str {
    "expected an `import`, `param`, `let`, `observe` or `emit` line"
}

/// Instrumentation point for `ryoql.syntax.read`.
pub(super) const SYNTAX_READ_POINT: instrumentation::PointName =
    instrumentation::point_literal(b"ryoql.syntax.read");
/// Instrumentation point for `ryoql.syntax.bundle`.
pub(super) const SYNTAX_BUNDLE_POINT: instrumentation::PointName =
    instrumentation::point_literal(b"ryoql.syntax.bundle");
/// Instrumentation point for `ryoql.syntax.fragment`.
pub(super) const SYNTAX_FRAGMENT_POINT: instrumentation::PointName =
    instrumentation::point_literal(b"ryoql.syntax.fragment");
/// Instrumentation point for `ryoql.syntax.root`.
pub(super) const SYNTAX_ROOT_POINT: instrumentation::PointName =
    instrumentation::point_literal(b"ryoql.syntax.root");

/// Written column selected by kind-location diagnostics.
pub(crate) const KIND_COLUMN: &str = "kind";

/// Attribution assigned to source supplied without an external filename.
pub(super) const STANDALONE_SOURCE: &str = "<query>";
