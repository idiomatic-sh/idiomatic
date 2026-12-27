//! Structural patterns retain scope and cardinality instead of relation names.

mod lifecycle;

use crate::query_tokens::types::{ByteOffset, QueryText, WordText};
use ryo_relations::cells::types::Integer;
use ryo_table::table::types::Count;
use std::collections::BTreeMap;

/// The source of an element's bytes.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ElementClass {
    /// A grammar production.
    Node,
    /// A lexical leaf.
    Token,
    /// A union of grammar nodes and lexical leaves.
    Element,
    /// The file root as a language-agnostic structural anchor.
    File,
    /// One source line delimited by newline boundaries.
    Line,
}

/// Selection at the end of an edge's scope.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Quantifier {
    /// At least one witness.
    Exists,
    /// No witnesses.
    Absent,
    /// Exactly this many witnesses.
    Count(Integer),
    /// More than this many witnesses.
    MoreThan(Integer),
    /// First witness in source order.
    First,
    /// Last witness in source order.
    Last,
}

/// Constant string set supplied inline (`["a", "b"]`), by a `const` alias (`@NAME`), or by a `param` (`$name`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum WordSet {
    /// Inline literal list (`["a", "b"]`).
    Literal(Vec<WordText>),
    /// Reference to a declared `const` string set (`@IMMUTABLE`).
    Const(WordText),
    /// Reference to a declared `list<text>` parameter (`$name`).
    Param(WordText),
}

/// Constant integer set supplied inline (`[1, 2, 3]`) or by a `param` (`$name`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum NumberSet {
    /// Inline literal integer list (`[1, 2, 3]`).
    Literal(Vec<Integer>),
    /// Reference to a declared `list<number>` parameter (`$name`).
    Param(WordText),
}

/// Declared static parameter type for a `param <name>: <type>;` declaration.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ParamType {
    /// Scalar UTF-8 string (`text`).
    Text,
    /// Signed 64-bit integer (`number`).
    Number,
    /// List of UTF-8 strings (`list<text>`).
    TextList,
    /// List of signed 64-bit integers (`list<number>`).
    NumberList,
}

/// One top-level `param <name>: <type>;` declaration.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ParamDefinition {
    /// Parameter identifier referenced via `$name`.
    pub name: WordText,
    /// Declared static value type.
    pub param_type: ParamType,
}

/// Constant tuple table supplied inline (`[("a", "b")]`) or by a `const` alias (`@TABLE`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TupleWordSet {
    /// Inline literal tuple rows (`[("a", "b"), ("c", "d")]`).
    Literal(Vec<Vec<WordText>>),
    /// Reference to a declared `const` tuple table (`@DEPRECATED_ATTRS`).
    Const(WordText),
}

/// Value stored in a `const` declaration (1D word set, 2D+ fixed-arity tuple table, or parameter alias).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ConstValue {
    /// One-dimensional string set (`["a", "b"]`).
    Words(Vec<WordText>),
    /// Fixed-arity multi-column tuple table (`[("a", "b"), ("c", "d")]`), arity >= 2.
    Tuples(Vec<Vec<WordText>>),
    /// Reference to a declared `list<text>` parameter (`const NAMES = $allowed;`).
    Param(WordText),
}

/// Spatial AST-kind containment filter attached to a `line` root (`outside(...)` / `inside(...)`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum WrittenSpatialFilter {
    /// Unfiltered source lines.
    Any,
    /// Skip lines contained within or overlapping any AST node of these kinds.
    Outside(Vec<WordText>),
    /// Keep only lines contained within an AST node of these kinds.
    Inside(Vec<WordText>),
}

/// Literal value compared against a node-local syntax property inside an inline `where`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum InlineFactValue {
    /// Constant UTF-8 text spelling.
    Bytes(WordText),
    /// Exact set of UTF-8 text spellings (`["a", "b"]` or `@CONST`).
    ByteSet(WordSet),
    /// Constant signed integer.
    Number(Integer),
}

/// A property of the current capture.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum NodeProperty {
    /// Regular expression on the original byte range.
    Matches(WordText),
    /// Reject a matching byte range.
    Excludes(WordText),
    /// Project the first group of each non-overlapping match.
    Capture(WordText),
    /// Provider operator or exact operator spelling.
    Op(WordText),
    /// Operator matches one of these exact spellings.
    OpIn(WordSet),
    /// Operator excludes all of these exact spellings.
    OpNotIn(WordSet),
    /// Exact source bytes.
    Source(WordText),
    /// Exact source bytes match one of these literals.
    SourceIn(WordSet),
    /// Exact source bytes exclude all of these literals.
    SourceNotIn(WordSet),
    /// Source bytes start with this exact prefix.
    StartsWith(WordText),
    /// Source bytes do not start with this exact prefix.
    NotStartsWith(WordText),
    /// Source bytes end with this exact suffix.
    EndsWith(WordText),
    /// Source bytes do not end with this exact suffix.
    NotEndsWith(WordText),
    /// Exact token bytes.
    Text(WordText),
    /// One-based line number.
    StartLine(Integer),
    /// Only indentation may precede this element on its line.
    LineHead,
    /// Inline typed syntax-property predicate (`x.qualified_name = "..."`, `x.binding_reads = 0`).
    Fact {
        /// Property name resolved by the planner.
        property: WordText,
        /// Comparison spelling (`=`, `!=`, `<`, `<=`, `>`, `>=`, `in`, `not in`, `matches`, `excludes`).
        operator: WordText,
        /// Literal value compared against the property.
        value: InlineFactValue,
    },
    /// Correlated inline comparison against an already-bound enclosing capture (`r.static_name = t.static_name`).
    Join {
        /// Property read on the current nested binding.
        self_prop: WordText,
        /// Comparison spelling (`=`, `!=`, `<`, `<=`, `>`, `>=`).
        operator: WordText,
        /// Already-bound enclosing or earlier sibling capture name.
        other: WordText,
        /// Property read on `other`.
        other_prop: WordText,
    },
    /// Parameterized node-local property restriction (`n.text = $target`, `n.start_line = $line`, `n.text starts_with $pfx`).
    Param {
        /// Property name (`text`, `source`, `op`, `matches`, `excludes`, `start_line`, or provider fact).
        property: WordText,
        /// Comparison operator spelling (`=`, `!=`, `<`, `<=`, `>`, `>=`, `matches`, `excludes`, `starts_with`, `not starts_with`, `ends_with`, `not ends_with`).
        operator: WordText,
        /// Declared parameter name (`$name`).
        param: WordText,
    },
}

/// Target child role followed by one wrapper step branch.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum WrittenWrapperField {
    /// Follow a specific named child role (`Kind.field`).
    Named(WordText),
    /// Follow any direct child regardless of role (`Kind._`).
    Any,
}

/// One branch of a named wrapper step.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WrapperStep {
    /// Wrapper production.
    pub kind: WordText,
    /// Field followed on each iteration.
    pub field: WrittenWrapperField,
    /// Optional node-local predicates (`where`) gating this wrapper step.
    pub properties: Vec<NodeProperty>,
}

/// One navigation from the enclosing node.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PatternAxis {
    /// Named direct child.
    Field(WordText),
    /// Any direct child.
    Has,
    /// Proper descendant.
    Contains,
    /// Self or proper descendant (`contains_self`).
    ContainsSelf,
    /// Field child itself or any proper descendant of that field child (`field: contains_self`).
    FieldContainsSelf(WordText),
    /// Nearest matching ancestor.
    Nearest,
    /// Immediate enclosing node.
    Parent,
    /// Any enclosing production.
    Ancestor,
    /// The current element follows a witness.
    After,
    /// The current element precedes a witness.
    Before,
    /// Immediately preceding sibling.
    Prev,
    /// Immediately preceding non-trivia sibling.
    Prior,
    /// Earlier trivia belonging to this significant sibling.
    Leading,
    /// Immediately following sibling.
    Next,
    /// Primary lexical declaration production bound to the current node.
    Declaration,
    /// Nearest enclosing-scope binding shadowed by the current node's lexical binding.
    Shadowed,
}

/// Names can be supplied or left anonymous at any pattern depth.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CaptureName {
    /// No name exported from this position.
    Anonymous,
    /// Written binding.
    Named(WordText),
}

/// Selection of a named wrapper path.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PatternPath {
    /// No intervening productions.
    Direct,
    /// Repeat the selected wrapper.
    Through(WordText),
    /// Bound descent at any of these productions.
    Outside(Vec<WordText>),
}

/// Source of the kind alternatives.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PatternHead {
    /// Direct list of grammar alternatives.
    Kinds(Vec<WordText>),
    /// All kinds of the selected class except these.
    Except(Vec<WordText>),
    /// Shared declaration.
    Reference(WordText),
}

/// Whether emission invokes a separate policy.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum WrittenSuppression {
    /// Emit immediately.
    Unconditional,
    /// Consult the named policy first.
    Call(SuppressionCall),
    /// Pack-defined comment grammar.
    Comments {
        /// Rule identifiers to match in the list (any match suppresses the finding).
        rules: Box<[WordText]>,
        /// Anchored action and list captures over the comment body.
        directive: WordText,
        /// Extract a name from each entry.
        entry: WordText,
    },
    /// Audit unused or duplicate directives in the pack-defined comment grammar.
    AuditComments {
        /// Rule identifiers that self-suppress this audit rule.
        rules: Box<[WordText]>,
        /// Anchored action and list captures over the comment body.
        directive: WordText,
        /// Extract a name from each entry.
        entry: WordText,
    },
}

/// Optional sibling-equality key attached directly to an `after`/`before` edge (`by <prop>`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum EdgeKeySpec {
    /// Unkeyed sibling scan.
    Unkeyed,
    /// Match only siblings sharing this property with the enclosing node.
    By(WordText),
}

/// A correlated subpattern.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PatternEdge {
    /// Navigation from the enclosing node.
    pub axis: PatternAxis,
    /// Optional named wrapper path.
    pub through: PatternPath,
    /// Reduction performed once per parent.
    pub seal: Quantifier,
    /// Optional explicit sibling-equality key (`by <prop>`).
    pub key: EdgeKeySpec,
    /// Required nested pattern.
    pub target: WrittenPattern,
}

/// Production alternatives share one set of child constraints.
#[derive(Debug, PartialEq, Eq)]
pub struct WrittenPattern {
    /// Optional name of this capture.
    pub bind: CaptureName,
    /// Reference to a shared definition, in place of a kind list.
    pub head: PatternHead,
    /// Grammar or lexical vocabulary.
    pub class: ElementClass,
    /// Optional spatial containment filter (`outside(...)` / `inside(...)`) for `line` roots.
    pub spatial: WrittenSpatialFilter,
    /// Restrictions on the current binding.
    pub properties: Vec<NodeProperty>,
    /// Nested correlated scopes.
    pub edges: Vec<PatternEdge>,
    /// Optional additional inline `{ ... } | { ... }` edge-block alternatives.
    pub edge_alternatives: Vec<Vec<PatternEdge>>,
}

/// Suppression is a demand on a successful binding.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SuppressionCall {
    /// Pack policy.
    pub name: WordText,
    /// Parameter supplied to the policy.
    pub argument: WordText,
    /// Optional binding whose scope owns the diagnostic.
    pub owner: CaptureName,
}

/// First-class structural rule.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MatchRule {
    /// Declared static query parameters (`param <name>: <type>;`).
    pub params: Vec<ParamDefinition>,
    /// Lexically scoped pattern definitions.
    pub patterns: Vec<PatternDefinition>,
    /// Lexically scoped wrapper steps.
    pub steps: Vec<StepDefinition>,
    /// Lexically scoped constant string-set aliases.
    pub consts: Vec<ConstDefinition>,
    /// First required match and projection.
    pub first: WrittenClause,
    /// Further disjuncts with independent binding scopes.
    pub alternatives: Vec<WrittenClause>,
}

/// Parenthesized disjunction in `where` (`(a or (b and c))`), where each branch is a conjunction.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WrittenOrBranches(pub Vec<Vec<WrittenComparison>>);

/// A single structural match and projection.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WrittenClause {
    /// Structural root.
    pub root: WrittenPattern,
    /// Output binding.
    pub emit: WordText,
    /// Endpoint of a composite range.
    pub extent: WrittenExtent,
    /// Conditions evaluated after the complete match.
    pub conditions: Vec<WrittenComparison>,
    /// Disjunctive `where` groups (`(branch1 or branch2)`).
    pub or_groups: Vec<WrittenOrBranches>,
    /// Optional per-emission demand.
    pub suppression: WrittenSuppression,
}

/// A reusable structural definition with one or more disjunctive branches.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PatternDefinition {
    /// Name in this module.
    pub name: WordText,
    /// First required definition branch.
    pub body: WrittenPattern,
    /// Additional disjunctive branches joined by `|`.
    pub alternatives: Vec<WrittenPattern>,
}

/// A reusable wrapper step with one or more branches.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StepDefinition {
    /// Name in this module.
    pub name: WordText,
    /// First required wrapper branch.
    pub first_branch: WrapperStep,
    /// Additional wrapper branches joined by `|`.
    pub alternatives: Vec<WrapperStep>,
}

/// A reusable named string-set or tuple-table constant (`const NAME = ["a", "b"];` / `[("a", "b")]`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ConstDefinition {
    /// Name in this module.
    pub name: WordText,
    /// Constant string or tuple members.
    pub value: ConstValue,
}

/// Closed catalog of standalone pattern and step declarations.
#[derive(Clone, Debug)]
pub struct PatternLibrary(pub BTreeMap<WordText, QueryText>);

impl PatternLibrary {
    /// Create an empty pattern library.
    #[must_use]
    pub const fn empty() -> Self {
        Self(BTreeMap::new())
    }
}

/// Location of a structural grammar error in its own document.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PatternError {
    /// Byte offset in the rule.
    Rule(ByteOffset),
    /// Module identifier and byte offset in its declaration.
    Module(WordText, ByteOffset),
}

/// Position of the other endpoint relative to the first projected capture.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum WrittenExtent {
    /// Remove projected ranges present in this arm from the rule output.
    Exclude(CaptureName),
    /// Remove inclusive-hull projected ranges spanning through the other binding.
    ExcludeSpan(WordText),
    /// Earliest surviving range per source identity.
    First,
    /// One original range.
    Single,
    /// Full source line containing the projected binding (excluding trailing line break).
    Line,
    /// Inclusive hull through the other binding.
    Span(WordText),
    /// Include the line terminator after the second binding.
    ThroughLine(WordText),
    /// Bytes separating this binding from the next.
    Gap(WordText),
    /// Emit one finding per distinct witness at this interval.
    Keyed(WordText),
    /// Half-open projection using the `LineUntil` boundary.
    LineUntil(WordText),
    /// Half-open projection using the Since boundary.
    Since(WordText),
    /// Half-open projection using the Until boundary.
    Until(WordText),
}

/// Scalar expression evaluated on one surviving set of bindings.
#[derive(Debug, PartialEq, Eq)]
pub enum WrittenValue {
    /// Path predicate on a region.
    Path(PathQuery),
    /// Source literal.
    Bytes(WordText),
    /// Exact set of source literals (`["a", "b"]`, `@CONST`, or `$param`).
    ByteSet(WordSet),
    /// Exact set of signed integer literals (`[1, 2, 3]` or `$param`).
    NumberSet(NumberSet),
    /// Reference to a declared static parameter (`$name`).
    Param(WordText),
    /// Parenthesized tuple of 2 or more scalar expressions (`(a, b, ...)`).
    Tuple(Vec<Self>),
    /// Exact table of fixed-arity string tuples (`[("a", "b")]` or `@TABLE`).
    TupleSet(TupleWordSet),
    /// Signed integral constant.
    Number(Integer),
    /// Named property of a binding.
    Property(WordText, WordText),
    /// Function with scalar arguments.
    Call(WordText, Vec<WrittenValue>),
    /// Integer addition.
    Add(Box<Self>, Box<Self>),
    /// Integer subtraction.
    Subtract(Box<Self>, Box<Self>),
}

/// Comparison between two expressions.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WrittenComparison {
    /// First operand.
    pub left: WrittenValue,
    /// Written comparison.
    pub operator: WordText,
    /// Second operand.
    pub right: WrittenValue,
}
/// Reachability predicates evaluated on a captured graph region.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum PathQuery {
    /// A terminal block has no value-producing or exceptional exit.
    Void,
    /// Reach a selected node without an intervening witness.
    Before(Vec<WordText>, WordText, WordText),
    /// Test the distribution of instruction witnesses over paths.
    Count(OccurrenceTest, Vec<InstructionSelector>),
}

/// Select paths by the number of occurrences of an instruction shape.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum OccurrenceTest {
    /// No path establishes the witness, or a normal path misses it.
    Missing,
    /// One path can observe the witness twice.
    Repeated,
    /// Project the witnesses in reachable instructions.
    Present,
    /// No matching instruction is reachable.
    Absent,
}

/// Which matching leaves an instruction contributes.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum WitnessSelection {
    /// Every matching leaf in evaluation order.
    All,
    /// A single explicitly requested zero-based position.
    At(Count),
}

/// A child chain, optionally constrained by an operator and a witness ordinal.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct InstructionSelector {
    /// Node kinds in root-to-leaf order.
    pub kinds: Vec<WordText>,
    /// Operator constraints on individual steps.
    pub operators: BTreeMap<Count, WordText>,
    /// Projection of matching leaves.
    pub selection: WitnessSelection,
}

/// One named column projection inside a Stage-1 `extract` clause.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WrittenExtractColumn {
    /// Output column name in the extracted relation.
    pub name: WordText,
    /// Scalar or span expression computing the column value.
    pub value: WrittenValue,
}

/// One Stage-1 `match ...; extract <relation> (col1 = expr1, ...);` clause.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WrittenExtractClause {
    /// Structural root pattern.
    pub root: WrittenPattern,
    /// Clause-level `where` conjunctions.
    pub conditions: Vec<WrittenComparison>,
    /// Clause-level parenthesized `where (... or ...)` groups.
    pub or_groups: Vec<WrittenOrBranches>,
    /// Optional per-row suppression policy.
    pub suppression: WrittenSuppression,
    /// Target relation name receiving the extracted rows.
    pub relation: WordText,
    /// Ordered projected columns.
    pub columns: Vec<WrittenExtractColumn>,
}

/// One `<alias> in <relation>` binding in a Stage-2 `compare`, `not exists`, or `count` clause.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WrittenCompareBinding {
    /// Local row alias.
    pub alias: WordText,
    /// Target relation name (bare identifier or quoted string).
    pub relation: WordText,
}

/// Optional explicit column projection on `emit <alias>[.<col>]`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum WrittenEmitColumn {
    /// No explicit column (`emit a;`); infer `span` or `file` from the relation schema.
    Implicit,
    /// Explicit column (`emit a.span;` or `emit a.file;`).
    Explicit(WordText),
}

/// One structured payload field `col = expr` in `emit <alias> (col1 = expr1, ...)`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WrittenCompareEmitField {
    /// Output cell name attached to the emitted finding.
    pub name: WordText,
    /// Expression computing the output cell value.
    pub value: WrittenValue,
}

/// Optional distinct-column qualifier inside `count(d in rel [distinct col] [where pred])`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum WrittenDistinctSpec {
    /// Count every matching inner row.
    AllRows,
    /// Count distinct values of this column on the inner alias.
    DistinctColumn(WordText),
}

/// Presence of an optional `where` predicate in `compare`, `not exists`, `exists`, or `count`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum WrittenOptionalPredicate {
    /// No `where` filter; every row satisfies the clause.
    Unconditional,
    /// Explicit boolean predicate tree.
    Predicate(Box<WrittenComparePredicate>),
}

/// Recursive boolean predicate tree inside a Stage-2 `compare` `where` clause.
#[derive(Debug, PartialEq, Eq)]
pub enum WrittenComparePredicate {
    /// Logical conjunction (`left and right`).
    And(Box<Self>, Box<Self>),
    /// Logical disjunction (`left or right`).
    Or(Box<Self>, Box<Self>),
    /// Scalar comparison (`a.col = b.col`, `a.name matches "..."`, `a.x in [...]`, etc.).
    Compare(WrittenComparison),
    /// Correlated antijoin (`not exists (c in rel [where pred])`).
    NotExists {
        /// Inner relation binding.
        binding: WrittenCompareBinding,
        /// Optional correlated predicate.
        predicate: WrittenOptionalPredicate,
    },
    /// Correlated semijoin (`exists (c in rel [where pred])`).
    Exists {
        /// Inner relation binding.
        binding: WrittenCompareBinding,
        /// Optional correlated predicate.
        predicate: WrittenOptionalPredicate,
    },
    /// Correlated group-count predicate (`count(d in rel [distinct col] [where pred]) <cmp> <rhs>`).
    Count {
        /// Inner relation binding.
        binding: WrittenCompareBinding,
        /// All rows vs distinct values of one column.
        distinct: WrittenDistinctSpec,
        /// Optional correlated predicate.
        predicate: WrittenOptionalPredicate,
        /// Numeric comparison operator (`=`, `!=`, `<`, `<=`, `>`, `>=`).
        operator: WordText,
        /// Right-hand numeric expression.
        rhs: WrittenValue,
    },
    /// Directed-graph cycle predicate (`cyclic(edge_rel, src_col, dst_col, from_expr, to_expr)`).
    Cyclic {
        /// Relation providing directed edges.
        edge_relation: WordText,
        /// Source vertex column name in `edge_relation`.
        src_column: WordText,
        /// Destination vertex column name in `edge_relation`.
        dst_column: WordText,
        /// Starting vertex expression.
        from_expr: WrittenValue,
        /// Target vertex expression.
        to_expr: WrittenValue,
    },
}

/// One Stage-2 `compare ... [where ...]; emit ...;` clause.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WrittenCompareClause {
    /// One or more `<alias> in <relation>` bindings.
    pub bindings: Vec<WrittenCompareBinding>,
    /// Optional `where` predicate tree.
    pub predicate: WrittenOptionalPredicate,
    /// Emitted primary binding alias.
    pub emit_alias: WordText,
    /// Optional explicit span or file column on `emit_alias`.
    pub emit_column: WrittenEmitColumn,
    /// Optional structured output fields `(col1 = expr1, ...)`.
    pub emit_fields: Vec<WrittenCompareEmitField>,
}

/// Complete parsed RyoQL program supporting parameters, Stage-1 `match`/`extract`, and Stage-2 `compare`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct QueryProgram {
    /// Declared static query parameters (`param <name>: <type>;`).
    pub params: Vec<ParamDefinition>,
    /// Lexically scoped pattern definitions.
    pub patterns: Vec<PatternDefinition>,
    /// Lexically scoped wrapper steps.
    pub steps: Vec<StepDefinition>,
    /// Lexically scoped constant string-set or tuple-table aliases.
    pub consts: Vec<ConstDefinition>,
    /// Stage-1 structural `match` clauses emitting or excluding spans.
    pub match_clauses: Vec<WrittenClause>,
    /// Stage-1 structural `match` clauses extracting typed summary rows into named relations.
    pub extract_clauses: Vec<WrittenExtractClause>,
    /// Stage-2 multi-file / hosted-relation `compare` clauses.
    pub compare_clauses: Vec<WrittenCompareClause>,
}

impl Drop for WrittenValue {
    fn drop(&mut self) {
        lifecycle::drop_written_value(self);
    }
}

impl Drop for WrittenComparePredicate {
    fn drop(&mut self) {
        lifecycle::drop_compare_predicate(self);
    }
}
