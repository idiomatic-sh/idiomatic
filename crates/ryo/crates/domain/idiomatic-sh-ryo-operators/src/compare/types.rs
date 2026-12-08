//! Typed scalar expressions, literals, functions and comparisons.
use crate::operator_catalog::concepts::tokens::types::{RegexReason, SourceOrdinal};

mod conversions;
/// The alias a source is given after `as`.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct AliasName(AliasSpelling);
/// Owned source alias used by the external string conversions.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(super) struct AliasSpelling(pub Box<str>);

/// How a comparison compares: `=`, `!=`, `<`, `<=`, `>`, `>=`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Comparator {
    /// `=`.
    Equal,
    /// `!=`.
    NotEqual,
    /// `<`.
    Less,
    /// `<=`.
    LessOrEqual,
    /// `>`.
    Greater,
    /// `>=`.
    GreaterOrEqual,
}

/// One entry of a constant map.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct ConstantEntry {
    /// Its key.
    pub key: ConstantEntryKey,
    /// Its value.
    pub value: PlanConstant,
}

/// The key of a constant map's entry.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct ConstantEntryKey(String);
impl From<String> for ConstantEntryKey {
    fn from(value: String) -> Self {
        Self(value)
    }
}
impl From<ConstantEntryKey> for String {
    fn from(value: ConstantEntryKey) -> Self {
        value.0
    }
}
impl AsRef<str> for ConstantEntryKey {
    fn as_ref(&self) -> &str {
        &self.0
    }
}

/// A column of a select's source, read under the source's alias, or under none.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct ExpressionColumn {
    /// The column.
    pub column: ryo_table::ColumnName,
    /// The alias the query wrote before it.
    pub alias: SourceAlias,
}

/// The two values of a binary expression.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct ExpressionPair {
    /// The first value.
    pub left: Box<PlanExpression>,
    /// The second value.
    pub right: Box<PlanExpression>,
}

/// A number with a fraction, held as its bits so that two equal numbers are one step's.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct FractionNumber(u64);
impl From<u64> for FractionNumber {
    fn from(value: u64) -> Self {
        Self(value)
    }
}
impl From<FractionNumber> for u64 {
    fn from(value: FractionNumber) -> Self {
        value.0
    }
}

/// A function a comparison applies to text.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Function {
    /// `camel`: `todo_lists` as `todoLists`.
    Camel,
    /// `concat`: the texts one after the other.
    Concat,
    /// Checks a byte suffix.
    EndsWith,
    /// Parses finite decimal text and compares its value.
    FloatTextGreaterOrEqual,
    /// Matches any one of the bound wildcard patterns.
    GlobAny,
    /// Checks whether the second integer follows the first.
    IntegerSuccessor,
    /// `kebab`: `TodoLists` as `todo-lists`.
    Kebab,
    /// `lower`: Unicode lowercase text, retaining punctuation and whitespace.
    Lower,
    /// Matches the compiled regular expression.
    Matches,
    /// Orders text by its numeric runs.
    NaturalLess,
    /// Compares the two numeric operands inclusively.
    NumericGreaterOrEqual,
    /// `pascal`: `todo_lists` as `TodoLists`.
    Pascal,
    /// `snake`: `TodoLists` as `todo_lists`.
    Snake,
    /// Checks a byte prefix.
    StartsWith,
}

/// A function the query names, applied to values.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct FunctionCall {
    /// The function.
    pub function: Function,
    /// Its arguments, in order.
    pub arguments: Vec<PlanExpression>,
}

/// Text the query wrote: a string, a path or a glob.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct LiteralText(String);
impl From<String> for LiteralText {
    fn from(value: String) -> Self {
        Self(value)
    }
}
impl From<LiteralText> for String {
    fn from(value: LiteralText) -> Self {
        value.0
    }
}
impl AsRef<str> for LiteralText {
    fn as_ref(&self) -> &str {
        &self.0
    }
}

/// A constant: text, a number, a list or a map of constants, or the value of a parameter no caller
/// gave (`null`).
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum PlanConstant {
    /// Text, verbatim between the quotes, or a word the query wrote unquoted.
    Text(LiteralText),
    /// A number.
    Number(PlanNumber),
    /// A list.
    List(Vec<PlanConstant>),
    /// A map, its entries in the order the query wrote them.
    Map(Vec<ConstantEntry>),
    /// No value: a parameter its caller did not give.
    Absent,
}

/// A value a select computes or tests, over the columns of its sources.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum PlanExpression {
    /// Both: `["and", left, right]`.
    And(ExpressionPair),
    /// A function of values: `["call", name, [..]]`.
    Call(FunctionCall),
    /// A column of a source: `["col", name, alias]`.
    Column(ExpressionColumn),
    /// A comparison: `["cmp", op, left, right]`.
    Compare(RowComparison),
    /// Membership: `["in", value, list]`.
    In(ExpressionPair),
    /// A list of values, for `in`: `["list", [..]]`.
    List(Vec<PlanExpression>),
    /// A constant the query wrote, or a parameter's value: `["lit", value]`.
    Literal(PlanConstant),
    /// The negation: `["not", value]`.
    Not(Box<PlanExpression>),
    /// No membership: `["notin", value, list]`.
    NotIn(ExpressionPair),
    /// A number the query wrote, or a parameter's number: `["num", n]`.
    Number(PlanNumber),
    /// Either: `["or", left, right]`.
    Or(ExpressionPair),
}

/// A number the query wrote: whole, or with a fraction.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Copy)]
pub enum PlanNumber {
    /// A whole number.
    Whole(WholeNumber),
    /// A number with a fraction.
    Fraction(FractionNumber),
}

/// A comparison of two values.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct RowComparison {
    /// How they are compared.
    pub comparator: Comparator,
    /// The left value.
    pub left: Box<PlanExpression>,
    /// The right value.
    pub right: Box<PlanExpression>,
}

/// A value a select computes or tests, over the columns of its sources.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct SharedExpression(ExpressionTree);
impl From<ExpressionTree> for SharedExpression {
    fn from(value: ExpressionTree) -> Self {
        Self(value)
    }
}

/// Private backing for a shareable expression.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(crate) struct ExpressionTree(pub std::sync::Arc<PlanExpression>);
impl AsRef<ExpressionTree> for SharedExpression {
    fn as_ref(&self) -> &ExpressionTree {
        &self.0
    }
}
/// The alias a select gives a source, which its columns are read under: written after `as`, or none.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum SourceAlias {
    /// The query wrote none.
    Unwritten,
    /// The query wrote this one.
    Written(AliasName),
}

/// A whole number a cell or a parameter holds.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct WholeNumber(i64);
impl From<i64> for WholeNumber {
    fn from(value: i64) -> Self {
        Self(value)
    }
}
impl From<WholeNumber> for i64 {
    fn from(value: WholeNumber) -> Self {
        value.0
    }
}

/// Result of a bound text predicate.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum PredicateOutcome {
    /// The subject failed the predicate.
    Fails,
    /// The subject satisfied the predicate.
    Holds,
}
/// A predicate whose constant operand has already been parsed or compiled.
#[derive(Debug)]
pub struct BoundComparison(BoundPredicate);
impl From<BoundPredicate> for BoundComparison {
    fn from(value: BoundPredicate) -> Self {
        Self(value)
    }
}
impl AsRef<BoundPredicate> for BoundComparison {
    fn as_ref(&self) -> &BoundPredicate {
        &self.0
    }
}
/// Per-function bound state, kept outside the row loop.
#[derive(Clone, Debug)]
pub(super) enum BoundPredicate {
    /// Literal leading bytes.
    Prefix(BoundBytes),
    /// Literal trailing bytes.
    Suffix(BoundBytes),
    /// Prepared byte regular expression.
    Regex(regex::bytes::Regex),
    /// Prepared disjunction of glob patterns.
    Globs(crate::compare::concepts::glob_pattern::types::TextGlobProgram),
    /// Right-hand text in natural ordering.
    Natural(LiteralText),
    /// Parsed numeric operand, absent for an unparseable spelling.
    Numeric(Option<NumericValue>),
    /// Parsed finite float, absent for infinity, NaN or invalid text.
    Finite(Option<NumericValue>),
    /// Right-hand integer for comparison with the left operand plus one.
    Successor(Option<SuccessorInteger>),
}

/// A column, scalar or predicate with all names and literal patterns bound before scanning.
#[derive(Debug)]
pub(crate) enum Scalar {
    /// Read one typed column from a bound source.
    Column(SourceOrdinal, ryo_table::ColumnNumber, ryo_table::CellKind),
    /// A constant word in its declared cell domain.
    Value(ryo_table::CellKind, ryo_table::CellWord),
    /// Apply an order or equality predicate.
    Compare(Comparator, Box<Scalar>, Box<Scalar>),
    /// Require both predicates, evaluating left first.
    And(Box<Scalar>, Box<Scalar>),
    /// Accept the first true predicate.
    Or(Box<Scalar>, Box<Scalar>),
    /// Invert a predicate.
    Not(Box<Scalar>),
    /// Test a list of alternatives; the final flag selects negation.
    Member(Box<Scalar>, Vec<Scalar>, Membership),
    /// Match a subject against an already bound right operand.
    Test(BoundComparison, Box<Scalar>, AnswerScope),
    /// Report a fixed pattern's stored diagnostic after evaluating its operands.
    RejectedPattern(LiteralText, std::sync::Arc<RegexReason>, Vec<Scalar>),
    /// Evaluate a scalar function with dynamic operands.
    Call(Function, Vec<Scalar>),
}

/// Whether the subject must occur in or outside the authored collection.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Membership {
    /// Keep subjects in the collection.
    Inside,
    /// Keep subjects outside the collection.
    Outside,
}

/// Only a bound test installed in a worker owns lookup results.
#[derive(Debug, Default)]
pub(crate) enum AnswerScope {
    /// Shared recipe and standalone evaluation keep no row history.
    #[default]
    Shared,
    /// `FileBuffers` owns this worker recipe across file boundaries.
    Worker(Box<std::sync::Mutex<SymbolAnswers>>),
}

/// Results for one literal, owned by one worker. File dictionaries may number words differently.
#[derive(Debug, Default)]
pub(crate) struct SymbolAnswers {
    /// The last spelling observed at each ID and its verdict.
    pub ids: rustc_hash::FxHashMap<ryo_symbols::TextId, SymbolAnswer>,
    /// The verdict survives a changed ordinal in a different file dictionary.
    pub spellings: rustc_hash::FxHashMap<ComparedSpelling, PredicateOutcome>,
    /// Records evaluations of the real matcher in the original reuse fixtures.
    #[cfg(test)]
    pub evaluations: MatcherEvaluations,
}

/// One worker-owned copy of a tested byte spelling, shared by the ID and spelling indexes.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(crate) struct ComparedSpelling(pub std::sync::Arc<[u8]>);

/// The last confirmed spelling and result at the current file's ID.
#[derive(Debug)]
pub(crate) struct SymbolAnswer {
    /// Original bytes, checked again when a file may number the vocabulary differently.
    pub spelling: ComparedSpelling,
    /// Result of the first evaluation of these bytes.
    pub verdict: PredicateOutcome,
}

/// Number of actual matcher evaluations observed by the worker's regression tests.
#[cfg(test)]
#[derive(Debug, Default)]
pub(crate) struct MatcherEvaluations(pub usize);

/// Bytes of an owned literal prefix or suffix (which may be non-UTF-8).
#[derive(Clone, Debug)]
pub(crate) struct BoundBytes(pub Box<[u8]>);
/// Borrowed characters of one scalar expression operand.
#[derive(Clone, Copy, Debug)]
pub(crate) struct ScalarText<'a>(pub &'a str);
/// The text result written by a variadic scalar function.
#[derive(Debug, Default)]
pub(crate) struct MadeText(pub Vec<u8>);
/// The binary64 numeric domain of build 139.
#[derive(Clone, Copy, Debug, PartialEq, PartialOrd)]
pub(crate) struct NumericValue(pub f64);
/// The integer successor domain includes signed whole cells and wider decimal literals.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct SuccessorInteger(pub i128);
