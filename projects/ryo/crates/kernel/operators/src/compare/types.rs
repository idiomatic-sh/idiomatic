//! Typed scalar expressions, literals, functions and comparisons.
use crate::compare::concepts::glob_pattern::types::TextGlobProgram;
use crate::steps::types::SourceOrdinal;
use regex::bytes::Regex;
use rustc_hash::FxHashMap;
use ryo_symbols::lookup::types::{FrozenDictionary, TextId};
use ryo_table::table::schema::ColumnNumber;
use ryo_table::table::types::{CellKind, CellWord, ColumnName};
use std::num::NonZeroU32;
use std::sync::Arc;

mod conversions;
/// The alias a source is given after `as`.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct AliasName(pub(super) AliasSpelling);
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
    pub column: ColumnName,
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
pub struct SharedExpression(pub(crate) ExpressionTree);

/// Private backing for a shareable expression.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(crate) struct ExpressionTree(pub Arc<PlanExpression>);
impl AsRef<PlanExpression> for SharedExpression {
    fn as_ref(&self) -> &PlanExpression {
        &self.0.0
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
pub struct BoundComparison(pub(crate) BoundPredicate);
/// Per-function bound state, kept outside the row loop.
#[derive(Clone, Debug)]
pub(crate) enum BoundPredicate {
    /// Literal leading bytes.
    Prefix(BoundBytes),
    /// Literal trailing bytes.
    Suffix(BoundBytes),
    /// Prepared byte regular expression.
    Regex(Regex),
    /// Prepared disjunction of glob patterns.
    Globs(TextGlobProgram),
    /// Right-hand text in natural ordering.
    Natural(LiteralText),
    /// Parsed numeric operand, absent for an unparseable spelling.
    Numeric(BoundNumeric),
    /// Parsed finite float, absent for infinity, NaN or invalid text.
    Finite(BoundFinite),
    /// Right-hand integer for comparison with the left operand plus one.
    Successor(BoundSuccessor),
}

/// Crate-internal wrapper keeping private `From` impls off public [`Scalar`].
pub(crate) struct BuiltScalar(pub(crate) Scalar);

/// A column, scalar or predicate with all names and literal patterns bound before scanning.
#[derive(Debug)]
pub enum Scalar {
    /// Read one typed column from a bound source.
    Column(SourceOrdinal, ColumnNumber, CellKind),
    /// A constant word in its declared cell domain.
    Value(CellKind, CellWord),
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
    /// Test against a pre-bound homogeneous literal word bitset.
    MemberSet(Box<Scalar>, CellKind, SymbolSet, Membership),
    /// Match a subject against an already bound right operand.
    Test(BoundComparison, Box<Scalar>, AnswerScope),
    /// Report a fixed pattern's stored diagnostic after evaluating its operands.
    RejectedPattern(LiteralText, Arc<RegexReason>, Vec<Scalar>),
    /// Evaluate a scalar function with dynamic operands.
    Call(Function, Vec<Scalar>),
}

/// Whether the subject must occur in or outside the authored collection.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Membership {
    /// Keep subjects in the collection.
    Inside,
    /// Keep subjects outside the collection (`not in`, admitting absent cells).
    Outside,
    /// Keep present subjects unequal to every member (`col != a and col != b`, rejecting absent cells).
    OutsidePresent,
}

/// One deduplicated constant word encoded from a literal scalar item.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct LiteralWord(pub(crate) u64);

/// High 58-bit block identifier (`word / 64`) in a sparse [`SymbolSet`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct BlockIndex(pub u64);

/// 64-bit occupancy mask for one block of [`SymbolSet`] words.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct BitMask(pub u64);

/// One populated 64-word block inside a sparse [`SymbolSet`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct SymbolSetBlock {
    /// Block index (`word / 64`).
    pub block: BlockIndex,
    /// Bit `word % 64` is set for each member word in this block.
    pub bits: BitMask,
}

/// Sparse 64-bit word bitmask set for fast constant `IN` / `NOT IN` membership checks.
#[derive(Clone, Debug)]
pub struct SymbolSet {
    /// Sorted blocks covering all distinct valid member words.
    pub(crate) blocks: Arc<[SymbolSetBlock]>,
    /// Distinct valid member words retained for postings/bucket/stops inspection and mixed-kind fallback.
    pub(crate) words: Arc<[LiteralWord]>,
}

/// Only a bound test installed in a worker owns lookup results.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum AnswerScope {
    /// Shared recipe and standalone evaluation keep no row history.
    #[default]
    Shared,
    /// Slot index into the worker's lock-free `AnswerBank` inside `FileBuffers`.
    Worker(AnswerSlot),
}

/// Slot identifying one bound matcher's 2-bit answer pages inside a worker's `AnswerBank`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AnswerSlot(pub(crate) usize);

/// 1-based page slot index inside [`PageSlab`]; `0` denotes an untouched 512-symbol page.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct PageSlot(pub u32);

/// One 64-bit bitmap lane inside a 512-symbol [`PageBits`] block.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct AnswerBitLane(pub u64);

/// 512-bit bitmap (`8 × 64` bits) for one page of cached symbol verdicts.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct PageBits(pub [AnswerBitLane; 8]);

/// Cached verdict for the active file path within one matcher's [`AnswerPages`].
#[derive(Clone, Copy, Debug)]
pub(crate) struct FileVerdict {
    /// Active file-path word.
    pub file: CellWord,
    /// Cached matcher verdict for `file`.
    pub outcome: PredicateOutcome,
}

/// Exclusive upper bound of immutable base-dictionary symbol IDs.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct BaseSymbolCount(pub u32);

/// Sparse 512-symbol bitmap pages storing 2-bit verdicts (unseen / holds / fails) with zero byte copies.
#[derive(Debug, Default)]
pub(crate) struct PageSlab {
    /// Page index -> 1-based index into `tested`; `0` means this 512-symbol page has never been queried.
    pub slots: Vec<PageSlot>,
    /// Populated 512-symbol pages.
    pub tested: Vec<TestedPage>,
    /// Exception bitmaps allocated only for pages observing both `Holds` and `Fails`.
    pub exceptions: Vec<PageBits>,
}

/// One populated 512-symbol page of cached matcher verdicts.
#[derive(Debug)]
pub(crate) struct TestedPage {
    /// Bit `i` is set iff symbol `page * 512 + i` has been evaluated.
    pub seen: PageBits,
    /// Outcome recorded on the first evaluation in this page.
    pub default: PredicateOutcome,
    /// Optional 1-based index into `PageSlab::exceptions` when a page observes the opposite outcome.
    pub exceptions: Option<NonZeroU32>,
}

/// Worker-owned 2-bit-per-`TextId` cache for one compiled regex or glob matcher.
#[derive(Debug, Default)]
pub(crate) struct AnswerPages {
    /// Verdicts for immutable base-dictionary IDs `< base_count`, retained across files.
    pub base: PageSlab,
    /// Verdicts for file-local IDs `>= base_count` (shifted by `id - base_count`), cleared at `ended()`.
    pub local: PageSlab,
    /// Last evaluated file-path word and verdict within the active file, cleared at `ended()`.
    pub last_file: Option<FileVerdict>,
    /// Records evaluations of the real matcher in unit tests.
    #[cfg(test)]
    pub evaluations: MatcherEvaluations,
}

/// Key identifying one dynamically compiled pattern (`glob_any` or `matches`) in a worker's [`AnswerBank`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) struct DynamicPatternKey {
    /// Predicate function (`Function::GlobAny` or `Function::Matches`).
    pub function: Function,
    /// Dictionary symbol ID of the pattern text.
    pub symbol: TextId,
}

/// Cached dynamically compiled pattern paired with an active-file path verdict.
#[derive(Debug)]
pub(crate) struct CachedDynamicPattern {
    /// Compiled glob set or byte regex for this `(function, symbol)`.
    pub compiled: BoundComparison,
    /// Cached verdict for the active file path (`CellKind::File`), cleared on `clear_local`.
    pub last_file: Option<FileVerdict>,
}

/// All worker-owned `AnswerPages` for a single worker thread (lock-free, zero `Mutex`).
#[derive(Debug, Default)]
pub struct AnswerBank {
    /// Shared frozen base dictionary whose IDs `< base_count` remain valid across files.
    pub(crate) base: Option<FrozenDictionary>,
    /// Exclusive upper bound of immutable base-dictionary IDs.
    pub(crate) base_count: BaseSymbolCount,
    /// Per-matcher answer pages indexed by `AnswerSlot`.
    pub(crate) matchers: Vec<AnswerPages>,
    /// Matcher slots touched with file-local IDs or file paths during the current file.
    pub(crate) dirty_local: Vec<AnswerSlot>,
    /// Compiled dynamic `glob_any` / `matches` patterns for immutable base IDs (`< base_count`).
    pub(crate) dynamic_base: FxHashMap<DynamicPatternKey, CachedDynamicPattern>,
    /// Compiled dynamic `glob_any` / `matches` patterns for file-local / cross-file IDs (`>= base_count`).
    pub(crate) dynamic_local: FxHashMap<DynamicPatternKey, CachedDynamicPattern>,
    /// Keys in `dynamic_base` whose `last_file` verdict was populated during the active file.
    pub(crate) dirty_dynamic_base: Vec<DynamicPatternKey>,
    /// Records actual dynamic pattern compilations in unit tests.
    #[cfg(test)]
    pub(crate) dynamic_compilations: MatcherEvaluations,
}

/// Number of actual matcher evaluations observed by the worker's regression tests.
#[cfg(test)]
#[derive(Debug, Default)]
pub(crate) struct MatcherEvaluations(pub usize);

/// Exact bytes for either affix, including non-UTF-8 spellings.
#[derive(Clone, Debug)]
pub(crate) struct BoundBytes(pub Box<[u8]>);
/// Natural ordering compares non-whitespace characters and decimal runs.
#[derive(Clone, Copy, Debug)]
pub(crate) struct NaturalKey<'a>(pub &'a str);
/// Signed decimal operand for the checked successor comparison.
#[derive(Clone, Debug)]
pub(crate) struct BoundSuccessor(pub Option<SuccessorInteger>);
/// The numeric comparison accepts infinity and underscore separators.
#[derive(Clone, Debug)]
pub(crate) struct BoundNumeric(pub Option<NumericValue>);
/// The finite comparison trims surrounding whitespace.
#[derive(Clone, Debug)]
pub(crate) struct BoundFinite(pub Option<NumericValue>);
/// Borrowed characters of one scalar expression operand.
#[derive(Clone, Copy, Debug)]
pub(crate) struct ScalarText<'a>(pub &'a str);
/// The text result written by a variadic scalar function.
#[derive(Debug, Default)]
#[cfg_attr(test, derive(PartialEq, Eq))]
pub struct MadeText(pub Vec<u8>);

/// Pre-opened column readers for one input source in plan order.
#[repr(transparent)]
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SourceColumns<C>(pub Vec<C>);

impl<C> core::ops::Deref for SourceColumns<C> {
    type Target = Vec<C>;

    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

impl<C> core::ops::DerefMut for SourceColumns<C> {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.0
    }
}

impl<C> From<Vec<C>> for SourceColumns<C> {
    fn from(value: Vec<C>) -> Self {
        Self(value)
    }
}

impl<C> From<Box<[C]>> for SourceColumns<C> {
    fn from(value: Box<[C]>) -> Self {
        Self(Vec::from(value))
    }
}

impl<C> From<SourceColumns<C>> for Vec<C> {
    fn from(value: SourceColumns<C>) -> Self {
        value.0
    }
}

impl<C> AsRef<[C]> for SourceColumns<C> {
    fn as_ref(&self) -> &[C] {
        &self.0
    }
}

impl<C> AsMut<[C]> for SourceColumns<C> {
    fn as_mut(&mut self) -> &mut [C] {
        &mut self.0
    }
}

impl<C> IntoIterator for SourceColumns<C> {
    type Item = C;
    type IntoIter = std::vec::IntoIter<C>;

    fn into_iter(self) -> Self::IntoIter {
        self.0.into_iter()
    }
}

impl<'a, C> IntoIterator for &'a SourceColumns<C> {
    type Item = &'a C;
    type IntoIter = std::slice::Iter<'a, C>;

    fn into_iter(self) -> Self::IntoIter {
        self.0.iter()
    }
}

impl<'a, C> IntoIterator for &'a mut SourceColumns<C> {
    type Item = &'a mut C;
    type IntoIter = std::slice::IterMut<'a, C>;

    fn into_iter(self) -> Self::IntoIter {
        self.0.iter_mut()
    }
}

impl<C> FromIterator<C> for SourceColumns<C> {
    fn from_iter<T>(iter: T) -> Self
    where
        T: IntoIterator<Item = C>,
    {
        Self(iter.into_iter().collect())
    }
}

impl<C, const N: usize> From<[C; N]> for SourceColumns<C> {
    fn from(value: [C; N]) -> Self {
        Self(Vec::from(value))
    }
}
/// The binary64 numeric domain of build 139.
#[derive(Clone, Copy, Debug, PartialEq, PartialOrd)]
pub(crate) struct NumericValue(pub f64);
/// The integer successor domain includes signed whole cells and wider decimal literals.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct SuccessorInteger(pub i128);

/// Pattern compiler diagnostic.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RegexReason(String);
impl From<String> for RegexReason {
    fn from(value: String) -> Self {
        Self(value)
    }
}
impl From<RegexReason> for String {
    fn from(value: RegexReason) -> Self {
        value.0
    }
}
impl AsRef<str> for RegexReason {
    fn as_ref(&self) -> &str {
        &self.0
    }
}

/// A bound list may contain row expressions as well as literal values.
pub(super) struct MembershipList {
    /// Value tested against this list.
    pub subject: Scalar,
    /// Ordered list of alternatives.
    pub items: Vec<Scalar>,
    /// Inclusion or exclusion requested by the author.
    pub membership: Membership,
}

/// An ordered sequence of predicates combined by one connective.
pub(super) struct PredicateChain {
    /// Boolean connective shared across these leaves.
    pub chain: FoldChain,
    /// Left-to-right evaluation order.
    pub leaves: Vec<Scalar>,
}

/// Only the two chains whose comparison and null semantics permit folding.
#[derive(Clone, Copy)]
pub(super) enum FoldChain {
    /// Any equality suffices.
    Disjunction,
    /// Every inequality must hold and the subject must be present.
    Conjunction,
}
