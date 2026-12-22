//! The names of the winnow adapter: the words and marks RyoQL is written with. Text enters the
//! engine here; the parsers match on these variants, never on text of their own.
use crate::query_tokens::schema::QueryCursor;
use crate::query_tokens::types::GrammarFault;
use crate::query_tokens::types::Keyword;
use crate::query_tokens::types::Mark;
use crate::query_tokens::types::QueryView;
use winnow::ModalResult;
use winnow::error::{ContextError, ErrMode};
use winnow::stream::{LocatingSlice, Location as _, Stream as _};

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

/// Written column selected by kind-location diagnostics.
pub(crate) const KIND_COLUMN: &str = "kind";
/// Written edge role selected by vocabulary diagnostics.
pub(crate) const FIELD_COLUMN: &str = "field";

/// Attribution assigned to source supplied without an external filename.
pub(super) const STANDALONE_SOURCE: &str = "<query>";

/// Built-in AST-step path sugar name.
pub(crate) const SYNTAX_PATH_OP: &str = "syntax_path";
/// Relation providing syntax tree parent-to-child edges.
pub(crate) const SYNTAX_CHILD_RELATION: &str = "syntax-child";
/// Relation providing syntax tree nodes.
pub(crate) const SYNTAX_TREE_RELATION: &str = "syntax-tree";
/// Prefix used when generating deterministic synthetic `syntax_path` steps.
pub(crate) const SYNTAX_PATH_STEP_PREFIX: &str = "__syntax_path_";
/// Separator between segments of a synthetic `syntax_path` step name.
pub(crate) const SYNTAX_PATH_STEP_SEP: &str = "_";

/// Recognized argument names of `syntax_path(...)`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum SyntaxPathArg {
    /// Starting step or relation (`from`).
    From,
    /// Optional starting node-id column name (`id`).
    Id,
    /// Ordered list of `syntax-tree` node kind literals (`kinds`).
    Kinds,
}

/// Maps a written argument spelling to its `syntax_path` slot.
pub(crate) fn syntax_path_arg(name: QueryView<'_>) -> Option<SyntaxPathArg> {
    match <&str>::from(name) {
        "from" => Some(SyntaxPathArg::From),
        "id" => Some(SyntaxPathArg::Id),
        "kinds" => Some(SyntaxPathArg::Kinds),
        _ => None,
    }
}

/// Role suffix of a synthetic `syntax_path` step.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum SyntaxPathRole {
    /// Edge join with `"syntax-child"`.
    Edge,
    /// Kind-filtered `"syntax-tree"` scan.
    Kind,
    /// Intermediate node join.
    Node,
}

/// Spelling of a synthetic `syntax_path` step role.
pub(crate) fn syntax_path_role_text(role: SyntaxPathRole) -> &'static str {
    match role {
        SyntaxPathRole::Edge => "edge",
        SyntaxPathRole::Kind => "kind",
        SyntaxPathRole::Node => "node",
    }
}

/// Table alias used inside desugared `syntax_path` joins.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum SyntaxPathAlias {
    /// Left source side of an edge join.
    Source,
    /// Right `"syntax-child"` side of an edge join.
    Edge,
    /// Left edge side of a node join.
    Path,
    /// Right `"syntax-tree"` side of a node join.
    Node,
}

/// Spelling of a desugared `syntax_path` join alias.
pub(crate) fn syntax_path_alias_text(alias: SyntaxPathAlias) -> &'static str {
    match alias {
        SyntaxPathAlias::Source => "s",
        SyntaxPathAlias::Edge => "e",
        SyntaxPathAlias::Path => "p",
        SyntaxPathAlias::Node => "n",
    }
}

/// Column names read and projected by desugared `syntax_path` steps.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum SyntaxPathColumn {
    /// Starting node id column in output (`from`).
    From,
    /// Node identifier (`id`).
    Id,
    /// Edge parent node (`parent`).
    Parent,
    /// Edge child node (`child`).
    Child,
    /// `Syntax` node kind (`kind`).
    Kind,
    /// Source file (`file`).
    File,
    /// Source span (`span`).
    Span,
    /// Token text (`text`).
    Text,
}

/// Spelling of a desugared `syntax_path` column.
pub(crate) fn syntax_path_column_text(column: SyntaxPathColumn) -> &'static str {
    match column {
        SyntaxPathColumn::From => "from",
        SyntaxPathColumn::Id => "id",
        SyntaxPathColumn::Parent => "parent",
        SyntaxPathColumn::Child => "child",
        SyntaxPathColumn::Kind => "kind",
        SyntaxPathColumn::File => "file",
        SyntaxPathColumn::Span => "span",
        SyntaxPathColumn::Text => "text",
    }
}

/// Restore the absolute input offset only at a valid UTF-8 boundary.
pub(crate) fn stream(cursor: QueryCursor<'_>) -> Result<LocatingSlice<&str>, GrammarFault> {
    let original = <&str>::from(cursor.original);
    let offset = usize::from(cursor.position);
    if !original.is_char_boundary(offset) {
        return Err(GrammarFault::Cut);
    }
    let mut input = LocatingSlice::new(original);
    let _prefix = input.next_slice(offset);
    Ok(input)
}

impl<'i> From<LocatingSlice<&'i str>> for QueryCursor<'i> {
    fn from(mut input: LocatingSlice<&'i str>) -> Self {
        let position = input.current_token_start().into();
        input.reset_to_start();
        Self {
            original: (*input).into(),
            position,
        }
    }
}
/// Preserve the absolute source offsets and committed failure of a native parser.
pub(crate) fn finish<'i, T>(
    cursor: &mut QueryCursor<'i>,
    input: LocatingSlice<&'i str>,
    answer: ModalResult<T>,
) -> Result<T, GrammarFault> {
    *cursor = input.into();
    answer.map_err(|error| match error {
        ErrMode::Backtrack(_) => GrammarFault::Backtrack,
        ErrMode::Cut(_) | ErrMode::Incomplete(_) => GrammarFault::Cut,
    })
}
/// Advance a native production by the exact prefix the selected reader consumed.
pub(crate) fn advance<'i, T>(
    input: &mut LocatingSlice<&'i str>,
    cursor: QueryCursor<'i>,
    answer: Result<T, GrammarFault>,
) -> ModalResult<T> {
    let before = QueryCursor::from(*input);
    if <&str>::from(before.original) != <&str>::from(cursor.original) {
        return Err(ErrMode::Cut(ContextError::new()));
    }
    let consumed = usize::from(cursor.position)
        .checked_sub(usize::from(before.position))
        .filter(|&length| input.is_char_boundary(length))
        .ok_or_else(|| ErrMode::Cut(ContextError::new()))?;
    let _prefix = input.next_slice(consumed);
    answer.map_err(|failure| match failure {
        GrammarFault::Backtrack => ErrMode::Backtrack(ContextError::new()),
        GrammarFault::Cut => ErrMode::Cut(ContextError::new()),
    })
}
