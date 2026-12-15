//! Typed refusal errors produced by `LowerServicePort::judge` and converted into `ryo_ryoql::CheckError`.

use crate::lower::types::WrittenText;
use ryo_ryoql::{QueryOrigin, QuerySpan};

/// A typed refusal raised during `judge`, matching historical refusal wording verbatim.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum TypingError {
    /// A semantic rendering or display-width call has an extra or repeated argument.
    #[error("semantic call has an extra or repeated argument `{name}`")]
    SemanticArgument {
        /// Unexpected argument name.
        name: WrittenText,
        /// Containing call span.
        span: QuerySpan,
    },
    /// Semantic rendering and physical line width require per-file input.
    #[error("semantic call requires per-file input")]
    CrossFileSemantic {
        /// Containing call span.
        span: QuerySpan,
    },
    /// The requested rendering role or physical line width is invalid.
    #[error("semantic call has an invalid context or width")]
    InvalidSemanticLiteral {
        /// Containing call span.
        span: QuerySpan,
    },
    /// A span endpoint projection has an extra or repeated named argument.
    #[error("span-bounds has an extra or repeated argument `{name}`")]
    SpanBoundsArgument {
        /// Unexpected argument name.
        name: WrittenText,
        /// Containing call span.
        span: QuerySpan,
    },
    /// A source occurrence projection has an extra or repeated named argument.
    #[error("source-matches has an extra or repeated argument `{name}`")]
    SourceMatchesArgument {
        /// Unexpected argument name.
        name: WrittenText,
        /// Containing call span.
        span: QuerySpan,
    },
    /// Physical source bytes are only available during per-file evaluation.
    #[error("source-matches requires per-file input")]
    CrossFileSourceMatches {
        /// Containing call span.
        span: QuerySpan,
    },
    /// `base-line` and `line-output` must appear together.
    #[error("source-matches requires both `base-line` and `line-output`, or neither")]
    SourceMatchesLinePair {
        /// Containing call span.
        span: QuerySpan,
    },
    /// Capture outputs require matching `capture` / `base-line` arguments.
    #[error(
        "source-matches requires `capture` with `capture-output`, and capture-line-output requires `base-line`"
    )]
    SourceMatchesCapturePair {
        /// Containing call span.
        span: QuerySpan,
    },
    /// The pattern has no named capture matching `capture`.
    #[error("source-matches regex has no named capture `{name}`")]
    SourceMatchesCaptureMissing {
        /// Missing capture group name.
        name: WrittenText,
        /// Containing call span.
        span: QuerySpan,
    },
    /// `span-between` has an extra or repeated named argument.
    #[error("span-between has an extra or repeated argument `{name}`")]
    SpanArgument {
        /// Unexpected argument name.
        name: WrittenText,
        /// Containing call span.
        span: QuerySpan,
    },
    /// `span-between` requires per-file input.
    #[error("span-between requires per-file input")]
    CrossFileSpan {
        /// Containing call span.
        span: QuerySpan,
    },
    /// Cross-file step keyed on spans alone.
    #[error("a step keyed on spans alone needs per-file input; key it by `file` or a node as well")]
    CrossFileSpanKey {
        /// Statement span.
        span: QuerySpan,
    },
    /// `closure`, `follow`, or `cycles` with mismatched source and destination kinds.
    #[error("a closure, follow or cycles step needs a source and a destination of one kind")]
    MixedVertices {
        /// Statement span.
        span: QuerySpan,
    },
    /// Fragment declared relation contract mismatch.
    #[error("fragment relation contract is not satisfied: {message}")]
    FragmentContract {
        /// Contract mismatch reason.
        message: WrittenText,
        /// Fragment origin.
        origin: Box<QueryOrigin>,
    },
    /// An appended output column already exists.
    #[error("output column `{name}` already exists")]
    DuplicateOutput {
        /// Duplicate column name.
        name: WrittenText,
        /// Containing call span.
        span: QuerySpan,
    },
    /// A literal regular expression failed syntax parsing.
    #[error("invalid regular expression: {reason}")]
    InvalidRegex {
        /// Parser explanation.
        reason: WrittenText,
        /// Filter or call span.
        span: QuerySpan,
    },
    /// An unknown relation name was read.
    #[error("no relation named `{name}`")]
    UnknownRelation {
        /// Relation name.
        name: WrittenText,
        /// Source span.
        span: QuerySpan,
    },
    /// An unknown step name was read.
    #[error("no step named `{name}` above this line")]
    UnknownStep {
        /// Step name.
        name: WrittenText,
        /// Statement span.
        span: QuerySpan,
    },
    /// A named column is missing from the step's schema.
    #[error("no column named `{name}` here")]
    UnknownColumn {
        /// Missing column name.
        name: WrittenText,
        /// Statement or emit span.
        span: QuerySpan,
    },
    /// A negated condition in a `where` clause (preserved on judge).
    #[error("a where here tests conditions as written, not a negated one")]
    NegatedCondition {
        /// Statement span.
        span: QuerySpan,
    },
    /// Join column reference names an unknown alias.
    #[error("no side of the join is named `{alias}`; the join reads {sides}")]
    UnknownSide {
        /// Written alias.
        alias: WrittenText,
        /// Available join aliases.
        sides: WrittenText,
        /// Statement span.
        span: QuerySpan,
    },
    /// Join side lacks the referenced column.
    #[error("the side `{alias}` of the join has no column named `{name}`")]
    UnknownSideColumn {
        /// Written alias.
        alias: WrittenText,
        /// Missing column name.
        name: WrittenText,
        /// Statement span.
        span: QuerySpan,
    },
    /// Incompatible operand kinds in a comparison or call.
    #[error("cannot compare these two sides")]
    KindMismatch {
        /// Filter or call span.
        span: QuerySpan,
    },
    /// Ordering column is not numeric.
    #[error("`{operator}` orders by a number, and its order column `{column}` is not one")]
    OrderNotNumber {
        /// Operator spelling.
        operator: WrittenText,
        /// Column name.
        column: WrittenText,
        /// Call span.
        span: QuerySpan,
    },
    /// Constant `rows` row width does not match `columns`.
    #[error(
        "row {} of `rows` has {} cells, and `columns` names {}",
        usize::from(*.row),
        usize::from(*.found),
        usize::from(*.expected)
    )]
    WrittenRowWidth {
        /// 1-based row index.
        row: ryo_table::table::types::Count,
        /// Expected column count.
        expected: ryo_table::table::types::Count,
        /// Actual cell count.
        found: ryo_table::table::types::Count,
        /// Call span.
        span: QuerySpan,
    },
    /// Text function or `matches` test received a non-text argument.
    #[error(
        "`{function}` takes text, and its argument {} is not text",
        usize::from(*.argument)
    )]
    NotText {
        /// Function or test name.
        function: WrittenText,
        /// 1-based argument index.
        argument: ryo_table::table::types::Count,
        /// Applied function or filter span.
        span: QuerySpan,
    },
    /// Natural order text test received a non-text argument.
    #[error(
        "`natural_lt` takes text, and its argument {} is not text",
        usize::from(*.argument)
    )]
    NaturalLtNotText {
        /// 1-based argument index.
        argument: ryo_table::table::types::Count,
        /// Filter span.
        span: QuerySpan,
    },
    /// Prefix text test received a non-text argument.
    #[error(
        "`starts_with` takes text, and its argument {} is not text",
        usize::from(*.argument)
    )]
    StartsWithNotText {
        /// 1-based argument index.
        argument: ryo_table::table::types::Count,
        /// Filter span.
        span: QuerySpan,
    },
    /// Suffix text test received a non-text argument.
    #[error(
        "`ends_with` takes text, and its argument {} is not text",
        usize::from(*.argument)
    )]
    EndsWithNotText {
        /// 1-based argument index.
        argument: ryo_table::table::types::Count,
        /// Filter span.
        span: QuerySpan,
    },
    /// Applied function received the wrong number of arguments.
    #[error("`{function}` takes {takes}")]
    FunctionArity {
        /// Function name.
        function: WrittenText,
        /// Expected arity phrasing.
        takes: WrittenText,
        /// Applied function span.
        span: QuerySpan,
    },
    /// Literal word compared against a closed vocabulary column is not a member.
    #[error("{message}")]
    UnknownWord {
        /// Rendered closed-vocabulary refusal message.
        message: WrittenText,
        /// Comparison span.
        span: QuerySpan,
    },
    /// Malformed or incompatible operator argument.
    #[error("`{operation}` cannot use its argument `{argument}`: {reason}")]
    BadArgument {
        /// Operation name.
        operation: WrittenText,
        /// Argument name.
        argument: WrittenText,
        /// Specific argument fault wording.
        reason: WrittenText,
        /// Call span.
        span: QuerySpan,
    },
}
