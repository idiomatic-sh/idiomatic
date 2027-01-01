//! Passive data types for fluent selector arenas, branches, and cross-file query composition.

use crate::query_builder::schema::ColumnName;
use crate::query_builder::types::{
    BranchCount, ContextAxis, ContextPath, EmitBound, FactComparison, FactCondition,
    FactDisjunction, FactExpr, FactProperty, FactSeries, FileFilter, FileTest, FlowSelector,
    IntLiteral, KindSelection, LexicalTest, LineScope, LiteralText, NodeTest, OrderComparison,
    PathQuery, SelectorLanguage, SuppressionPolicy, WrapperBranch,
};
use ryo_relations::description::types::LanguageName;
use ryo_relations::table::types::Count;

/// Recorded builder misuse surfaced loudly during lowering.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum BuilderFault {
    Clear,
    OrderedTextModifier,
    NestedBranchLanguage,
    NestedBranchFileFilter,
    NestedBranchLineScope,
    VarOverflow,
}

/// Passive string input accepted via `impl Into<TextInput>` across fluent selector methods.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct TextInput(pub(crate) String);

/// Passive signed integer input accepted via `impl Into<IntInput>` across fluent selector methods.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct IntInput(pub(crate) i64);

/// Passive non-negative count input accepted via `impl Into<CountInput>` across fluent selector methods.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct CountInput(pub(crate) usize);

/// Entry evaluation stage of a selector arena (`glob`, `contents`, `line`, `ast`).
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Stage {
    /// File path or directory glob only (zero file reads, zero AST parsing).
    GlobOnly,
    /// Whole-file raw byte contents (reads bytes, zero AST parsing).
    Contents,
    /// Line-by-line lexical scan with optional spatial AST containment scope.
    Line(LineScope),
    /// Structural/lexical AST query over parsed syntax trees.
    Ast,
}

/// Root edge-key specification attached to a [`Branch`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum BranchRootKey {
    /// No implicit or explicit owner-to-sibling key.
    Auto,
    /// Key the branch root against the owning cursor node on this shared property.
    SameProp(FactProperty),
    /// Explicitly bound owner and sibling variable handles sharing `property`.
    Explicit {
        /// Owner node variable bound outside the edge.
        owner: NodeVar,
        /// Sibling node variable bound on the branch root.
        sibling: NodeVar,
        /// Shared indexable property.
        property: FactProperty,
    },
}

/// Explicit equality key recorded on `after_same` / `before_same` or explicitly keyed edges.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum StepKey {
    /// Inferred automatically or positional O(1) boundary.
    Auto,
    /// Hash-keyed equality on a shared indexable property between `owner` and `sibling`.
    SameProp {
        /// Owner node variable bound outside the edge.
        owner: NodeVar,
        /// Sibling node variable bound on the edge target.
        sibling: NodeVar,
        /// Shared indexable property.
        property: FactProperty,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) struct InlineJoin {
    pub(crate) other: NodeVar,
    pub(crate) other_prop: FactProperty,
    pub(crate) self_prop: FactProperty,
    pub(crate) comparison: OrderComparison,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(crate) struct StepNode {
    pub(crate) kinds: KindSelection,
    pub(crate) auto_tests: Vec<NodeTest>,
    pub(crate) file_tests: Vec<FileTest>,
    pub(crate) line_tests: Vec<LexicalTest>,
    pub(crate) joins: Vec<InlineJoin>,
    pub(crate) conds: Vec<FactCondition>,
    pub(crate) binding: VarBinding,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(crate) struct ArenaEdge {
    pub(crate) owner: Count,
    pub(crate) target: Count,
    pub(crate) axis: ContextAxis,
    pub(crate) path: ContextPath,
    pub(crate) seal: BranchCount,
    pub(crate) key: StepKey,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(crate) struct Arena {
    pub(crate) nodes: Vec<StepNode>,
    pub(crate) edges: Vec<ArenaEdge>,
    pub(crate) cursor: Count,
    pub(crate) next_var: Count,
    pub(crate) local_vars: Vec<NodeVar>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) struct ArenaCond {
    pub(crate) lhs: PropRef,
    pub(crate) comparison: FactComparison,
    pub(crate) rhs: PropRef,
}

/// Output span emission target for a [`Selector`].
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum EmitTarget {
    /// Emit the root node (default).
    Root,
    /// Emit the earliest surviving match per source identity anchored at root (`EmitExtent::First`).
    First,
    /// Emit the earliest surviving match per source identity anchored at `var` (`EmitExtent::First`).
    FirstVar(NodeVar),
    /// Emit the full source line containing the root node (`EmitExtent::Line`).
    FullLine,
    /// Emit the full source line containing `var` (`EmitExtent::Line`).
    LineVar(NodeVar),
    /// Emit a specific captured node variable.
    Var(NodeVar),
    /// Emit the inclusive hull span covering `start` through `end`.
    Span(NodeVar, NodeVar),
    /// Emit explicit start and end bounds anchored at `primary`.
    Bounds {
        /// Primary anchor capture variable.
        primary: NodeVar,
        /// Start endpoint coordinate.
        start: EmitBound,
        /// End endpoint coordinate.
        end: EmitBound,
    },
    /// Emit `primary` deduplicated by `key`'s witness identity.
    Keyed {
        /// Emitted node span.
        primary: NodeVar,
        /// Deduplication witness key.
        key: NodeVar,
    },
}

/// Side branch grafted onto a [`Selector`] or [`Branch`] via `has`, `no`, or `count`.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Branch {
    /// Root navigation axis from the owning cursor node to `target.arena.nodes[0]`.
    pub(crate) root_axis: ContextAxis,
    /// Root traversal path modifier.
    pub(crate) root_path: ContextPath,
    /// Root quantifier seal.
    pub(crate) root_seal: BranchCount,
    /// Automatic, shared-property, or explicit hash-keyed root edge key.
    pub(crate) root_key: BranchRootKey,
    /// Subtree selector owned by this branch.
    pub(crate) target: Selector,
}

/// Language-scoped query starter enforcing coarse-to-specific narrowing (`Selector::lang("alpha").glob(...).ast(...)`).
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct LanguageScope {
    /// Target registered language provider name.
    pub(crate) language: LanguageName,
}

/// File-glob scoped query starter that either executes as a file/directory glob or narrows forward into `contents`/`line`/`ast`.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct GlobScope {
    /// Underlying glob selector carrying file filters, companion predicates, and optional language binding.
    pub(crate) selector: Selector,
}

/// First-class single-file or cross-file query selector (`Selector::lang`/`glob`/`contents`/`line`/`ast`).
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Selector {
    /// Entry evaluation stage or hosted relation.
    pub(crate) stage: Stage,
    /// File path and metadata filter.
    pub(crate) files: FileFilter,
    /// Flat node/edge arena (`arena.nodes[0]` is the root).
    pub(crate) arena: Arena,
    /// Output span target for emitted findings.
    pub(crate) emit_target: EmitTarget,
    /// Typed cross-node clause-level conditions.
    pub(crate) conditions: Vec<ArenaCond>,
    /// Disjunctive clause-level `where` condition groups.
    pub(crate) or_groups: Vec<FactDisjunction>,
    /// Companion filenames required in a matched directory (`glob(".../")`).
    pub(crate) dir_has_files: Vec<LiteralText>,
    /// Companion filenames forbidden in a matched directory (`glob(".../")`).
    pub(crate) dir_no_files: Vec<LiteralText>,
    /// Extra diagnostic payload fields for cross-file or field-bearing projections.
    pub(crate) payload_fields: Vec<EmitField>,
    /// Optional per-arm suppression policy overriding any `Query`-level policy.
    pub(crate) suppression: SuppressionPolicy,
    /// Optional target language binding for multi-language execution.
    pub(crate) language: SelectorLanguage,
    /// Recorded builder misuse surfaced loudly during lowering.
    pub(crate) fault: BuilderFault,
}

/// Result of binding a node or allocating a capture variable on a [`Selector`].
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct BoundSelector {
    /// Updated selector.
    pub selector: Selector,
    /// Allocated or existing typed node variable.
    pub var: NodeVar,
}

/// Result of binding a node on a [`Branch`].
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct BoundBranch {
    /// Updated branch.
    pub branch: Branch,
    /// Allocated or existing typed node variable.
    pub var: NodeVar,
}

/// Repo-wide grouping selector specification.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct CountSelector {
    /// Underlying selector producing grouped rows.
    pub(crate) source: Selector,
    /// Non-empty grouping keys (`Prop` or `Expr`).
    pub(crate) keys: Vec<MatchKeySide>,
    /// Optional distinct-value column counted per group.
    pub(crate) distinct: DistinctBy,
    /// Ordering comparison applied to the group count.
    pub(crate) comparison: OrderComparison,
    /// Signed integer threshold compared against the group count.
    pub(crate) threshold: IntLiteral,
    /// Extra diagnostic payload fields.
    pub(crate) payload_fields: Vec<EmitField>,
    /// Optional per-arm suppression policy overriding any `Query`-level policy.
    pub(crate) suppression: SuppressionPolicy,
    /// Synthetic relation namespace scope.
    pub(crate) scope: RuleScope,
}

/// Cross-file relational operation.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum CrossOperation {
    /// Cross-file hash-keyed match (`left` matched with `right` on `on`).
    Matching {
        /// Left selector.
        left: Selector,
        /// Right selector.
        right: Selector,
        /// Required key pairing(s).
        on: MatchKey,
    },
    /// Cross-file hash-keyed subtraction (`left` minus `right` on `on`).
    Without {
        /// Left selector.
        left: Selector,
        /// Right selector subtracted from left.
        right: Selector,
        /// Required key pairing(s).
        on: MatchKey,
    },
    /// Directed-graph cycle detection across files.
    Cycles {
        /// Edge-producing selector.
        edges: Selector,
        /// Source vertex key.
        from: MatchKeySide,
        /// Destination vertex key.
        to: MatchKeySide,
    },
    /// Directed-graph distinct reachable destination vertex count across files.
    ReachableCount {
        /// Edge-producing selector.
        edges: Selector,
        /// Source vertex key.
        from: MatchKeySide,
        /// Destination vertex key.
        to: MatchKeySide,
        /// Cardinality predicate applied to the distinct reachable destination count.
        threshold: CountPred,
    },
}

/// Cross-file query specification (`CrossSelector::matching`, `without`, `cycles`, or `reachable_count`).
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct CrossSelector {
    /// Concrete cross-file relational operation.
    pub(crate) operation: CrossOperation,
    /// Extra diagnostic payload fields emitted on findings.
    pub(crate) payload_fields: Vec<EmitField>,
    /// Optional per-arm suppression policy overriding any `Query`-level policy.
    pub(crate) suppression: SuppressionPolicy,
    /// Synthetic relation namespace scope.
    pub(crate) scope: RuleScope,
}

/// One positive matching arm inside a [`Query`].
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Arm {
    /// Single-file (or directory-companion) selector arm.
    Single(Box<Selector>),
    /// Repo-wide grouping cardinality arm.
    Group(Box<CountSelector>),
    /// Cross-file join, anti-join, or cycle arm.
    Cross(Box<CrossSelector>),
}

/// Top-level single-file or multi-file query composition (`Query::of`/`all`, `unless`, `suppress`, `with_scope`).
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Query {
    /// Emitting arms (single-file, directory-companion, group, or cross-file).
    pub(crate) matches: Vec<Arm>,
    /// Subtracting single-file selectors whose matched spans are excluded.
    pub(crate) exclusions: Vec<Selector>,
    /// Default suppression policy applied to emitted arms without a per-arm policy.
    pub(crate) suppression: SuppressionPolicy,
    /// Synthetic relation namespace scope applied to cross-file arms.
    pub(crate) scope: RuleScope,
}

/// 128-bit random identifier for auto-bound handles (canonicalized deterministically during lowering).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) struct AutoKey(pub(crate) u128);

/// Disjoint identity of a [`NodeVar`]: explicit scoped/unscoped handle vs automatic handle.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) enum NodeVarKind {
    /// Explicit handle (`scope == Count::ZERO && ordinal == Count::ZERO` denotes the root sentinel).
    Scoped { scope: Count, ordinal: Count },
    /// Automatically allocated 128-bit random handle canonicalized deterministically during lowering.
    Auto(AutoKey),
}

/// Globally unique scoped variable handle identifying a captured node across modules without string capture names.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct NodeVar {
    /// Disjoint explicit vs auto-bound handle representation.
    pub(crate) kind: NodeVarKind,
}

/// Typed property read anchored to a specific [`NodeVar`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct PropRef {
    /// Captured node handle.
    pub(crate) var: NodeVar,
    /// Scalar property read on `var`.
    pub(crate) property: Property,
}

/// Optional binding of a [`NodeVar`] onto an arena node.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum VarBinding {
    /// Node is anonymous unless explicitly promoted.
    Unbound,
    /// Node is bound to this typed variable handle.
    Bound(NodeVar),
}

/// Syntax kind filter resolved against the registered language grammar vocabulary.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Kinds {
    /// Underlying closed kind selection (`Any`, `Only`, or `Except`).
    pub(crate) selection: KindSelection,
}

/// The 5 core value modifiers (`not_`, `gt`, `ge`, `lt`, `le`) plus exact equality.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum ValueMod<T> {
    /// Exact equality (`=`).
    Exact(T),
    /// Negation (`!=` / `not in` / `not starts_with` / `not ends_with` / `excludes`).
    Not(T),
    /// Strictly greater than (`>`).
    Gt(T),
    /// Greater than or equal (`>=`).
    Ge(T),
    /// Strictly less than (`<`).
    Lt(T),
    /// Less than or equal (`<=`).
    Le(T),
}

/// Exact single-file edge-count bound for `Selector::count` (unexpressible bounds are unrepresentable).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum CountBound {
    /// Zero matching targets (`BranchCount::Absent`).
    Zero,
    /// At least one matching target (`BranchCount::Exists`).
    AtLeastOne,
    /// Exact target count (`= n`; `0` lowers to `BranchCount::Absent`).
    Exact(CountInput),
    /// Strictly more than `n` targets (`> n` -> `BranchCount::MoreThan(n)`).
    MoreThan(CountInput),
}

/// Group cardinality predicate for `CountSelector::count`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum CountPred {
    /// Exact count (`= n`).
    Eq(CountInput),
    /// Negated exact count (`!= n`).
    Not(CountInput),
    /// Strictly greater than `n` (`> n`).
    Gt(CountInput),
    /// Greater than or equal to `n` (`>= n`).
    Ge(CountInput),
    /// Strictly less than `n` (`< n`).
    Lt(CountInput),
    /// Less than or equal to `n` (`<= n`).
    Le(CountInput),
}

/// One side of a cross-file equi-join, group key, or cycle endpoint.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum MatchKeySide {
    /// Property read from an AST, file, or line selector node.
    Prop(PropRef),
    /// Arbitrary scalar [`Expr`] evaluated over selector captures.
    Expr(Expr),
}

/// One paired `(left, right)` equi-join key for multi-key cross-file joins and anti-joins.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct KeyPair {
    /// Left join key.
    pub left: MatchKeySide,
    /// Right join key.
    pub right: MatchKeySide,
}

/// Required equi-join key for cross-file joins and anti-joins (Cartesian joins unexpressible).
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum MatchKey {
    /// Join both AST/file/line selectors' root nodes on the same [`Property`].
    SameRootProp(Property),
    /// Join a specific property on the left selector with a specific property on the right selector.
    Pair {
        /// Left selector property reference.
        left: PropRef,
        /// Right selector property reference.
        right: PropRef,
    },
    /// Join arbitrary sides across selector properties and scalar expressions.
    Sides {
        /// Left join key.
        left: MatchKeySide,
        /// Right join key.
        right: MatchKeySide,
    },
    /// Conjunction of one or more paired equi-join keys.
    Many(Vec<KeyPair>),
}

/// Distinct-value policy for `CountSelector` cardinality counting.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum DistinctBy {
    /// Count every matching row in the group.
    AllRows,
    /// Count distinct values of this key or column per group.
    By(MatchKeySide),
}

/// Explicit or content-hashed namespace scope for synthetic cross-file relation names.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum RuleScope {
    /// Derive a deterministic 64-bit digest suffix from the selector content.
    ContentHash,
    /// Prefix the content-hashed relation name with an explicit zero-based rule ordinal.
    Ordinal(Count),
}

/// Value source for one extra diagnostic payload field on cross-file findings.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum EmitValue {
    /// Read a scalar property from a captured selector node.
    Prop(PropRef),
    /// Evaluate an arbitrary scalar [`Expr`] over selector captures.
    Expr(Expr),
}

/// Named payload field projected onto cross-file findings.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct EmitField {
    /// Output field name.
    pub name: ColumnName,
    /// Value source supplying the field value.
    pub value: EmitValue,
}

/// Fluent specification of one wrapper production traversed by `with_through_any`.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct WrapperStep {
    /// Underlying wrapper branch specification.
    pub(crate) branch: WrapperBranch,
}

/// Scalar property read from a captured selector node.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Property {
    /// Lazy provider syntax, semantic, or control-flow property.
    Fact(SyntaxFact),
    /// Repository-relative logical file path.
    File,
    /// Total line count of the current file.
    FileLines,
    /// Executable permission metadata flag (`0` or `1`).
    FileExecutable,
    /// Logical module path of the current file.
    FileModule,
    /// Readability permission metadata flag (`0` or `1`).
    FileReadable,
    /// Original source text slice.
    Text,
    /// Direct operator token spelling.
    Op,
    /// Zero-based witness position within a matched field.
    FieldIndex,
    /// Byte start offset.
    Start,
    /// Exclusive byte end offset.
    End,
    /// One-based start line.
    Line,
    /// One-based end line.
    EndLine,
    /// One-based byte column.
    Column,
}

/// Opaque fluent builder for a computed scalar expression over captured selector nodes.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Expr {
    /// Lowered expression tree.
    pub(crate) inner: FactExpr,
}

/// Opaque fluent builder for a window series over correlated witnesses.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct WindowSeries {
    /// Lowered window series tree.
    pub(crate) inner: FactSeries,
}

/// Opaque fluent builder for a scalar predicate condition.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Cond {
    /// Lowered scalar condition.
    pub(crate) inner: FactCondition,
}

/// Opaque fluent builder for a disjunctive (`OR`) group of condition branches.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct CondGroup {
    /// Lowered disjunctive condition group.
    pub(crate) inner: FactDisjunction,
}

/// Opaque fluent builder for a control-flow instruction selector step.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct FlowStep {
    /// Lowered control-flow instruction selector.
    pub(crate) inner: FlowSelector,
}

/// Opaque fluent builder for a control-flow reachability query.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Flow {
    /// Lowered control-flow path query.
    pub(crate) inner: PathQuery,
}

/// Endpoint coordinate anchored to a captured [`NodeVar`] for `Selector::emit_range`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum SpanPoint {
    /// Start byte offset of the captured node.
    Start(NodeVar),
    /// Exclusive end byte offset of the captured node.
    End(NodeVar),
    /// Start byte offset of the source line containing the captured node.
    LineStart(NodeVar),
    /// Byte offset immediately following the line terminator after the captured node.
    NextLine(NodeVar),
}

/// Closed vocabulary of language operators recorded on a control-flow graph site.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum FlowOp {
    /// This flow site carries no operator discriminator.
    Absent,
    /// Logical OR (`||`).
    LogicalOr,
    /// Logical AND (`&&`).
    LogicalAnd,
    /// Nullish coalescing (`??`).
    NullishCoalescing,
    /// Abstract equality (`==`).
    Equal,
    /// Abstract inequality (`!=`).
    NotEqual,
    /// Strict equality (`===`).
    StrictEqual,
    /// Strict inequality (`!==`).
    StrictNotEqual,
    /// Less than (`<`).
    Less,
    /// Less than or equal (`<=`).
    LessEqual,
    /// Greater than (`>`).
    Greater,
    /// Greater than or equal (`>=`).
    GreaterEqual,
    /// Addition or unary plus (`+`).
    Add,
    /// Subtraction or unary negation (`-`).
    Sub,
    /// Multiplication (`*`).
    Mul,
    /// Division (`/`).
    Div,
    /// Remainder (`%`).
    Rem,
    /// Exponentiation (`**`).
    Exp,
    /// Bitwise AND (`&`).
    BitAnd,
    /// Bitwise OR (`|`).
    BitOr,
    /// Bitwise XOR (`^`).
    BitXor,
    /// Bitwise left shift (`<<`).
    ShiftLeft,
    /// Arithmetic right shift (`>>`).
    ShiftRight,
    /// Logical right shift (`>>>`).
    UnsignedShiftRight,
    /// Membership test (`in`).
    In,
    /// Instance check (`instanceof`).
    Instanceof,
    /// Plain assignment (`=`).
    Assign,
    /// Addition assignment (`+=`).
    AddAssign,
    /// Subtraction assignment (`-=`).
    SubAssign,
    /// Multiplication assignment (`*=`).
    MulAssign,
    /// Division assignment (`/=`).
    DivAssign,
    /// Remainder assignment (`%=`).
    RemAssign,
    /// Exponentiation assignment (`**=`).
    ExpAssign,
    /// Left-shift assignment (`<<=`).
    ShiftLeftAssign,
    /// Arithmetic right-shift assignment (`>>=`).
    ShiftRightAssign,
    /// Logical right-shift assignment (`>>>=`).
    UnsignedShiftRightAssign,
    /// Bitwise AND assignment (`&=`).
    BitAndAssign,
    /// Bitwise OR assignment (`|=`).
    BitOrAssign,
    /// Bitwise XOR assignment (`^=`).
    BitXorAssign,
    /// Logical OR assignment (`||=`).
    LogicalOrAssign,
    /// Logical AND assignment (`&&=`).
    LogicalAndAssign,
    /// Nullish coalescing assignment (`??=`).
    NullishCoalescingAssign,
    /// Logical negation (`!`).
    Not,
    /// Bitwise negation (`~`).
    BitNot,
    /// Type query (`typeof`).
    Typeof,
    /// Void evaluation (`void`).
    Void,
    /// Property deletion (`delete`).
    Delete,
    /// Increment (`++`).
    Increment,
    /// Decrement (`--`).
    Decrement,
}

/// One catalog property requested on an already bound source range.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd, Hash)]
pub enum SyntaxFact {
    /// Shape independent of source positions.
    ExpressionKey,
    /// Whether evaluation is free of side effects.
    ExpressionPure,
    /// Integer base.
    NumericRadix,
    /// Exact integer magnitude.
    NumericValue,
    /// Original digits, including separators.
    NumericDigits,
    /// Type suffix.
    NumericSuffix,
    /// Floating-point form.
    NumericFloat,
    /// Inclusive lower bound of an integer or range.
    RangeStart,
    /// Sortable key for a signed numeric constant.
    NumericOrder,
    /// Inclusive upper bound of an integer or range.
    RangeEnd,
    /// Static spelling of a name or constant key.
    StaticName,
    /// Import-resolved dotted or path-qualified symbol name.
    QualifiedName,
    /// Whether the value preserves the significant digits of the source literal.
    NumericExact,
    /// Decoded string content.
    StringDecoded,
    /// Raw literal form.
    StringRaw,
    /// Escapes in the literal.
    StringEscaped,
    /// Name of an annotation.
    DecorationTarget,
    /// Source arguments of an annotation.
    DecorationArguments,
    /// Individual decoration keys, with their original source ranges.
    DecorationItem,
    /// Declaration start of the resolved symbol.
    BindingId,
    /// Declaration category.
    BindingKind,
    /// Resolution state of a reference.
    BindingState,
    /// Read or write access at this occurrence.
    BindingAccess,
    /// Number of reads of this symbol.
    BindingReads,
    /// Number of writes to this symbol.
    BindingWrites,
    /// Lexical scope identity.
    ScopeId,
    /// Whether control can reach the block.
    FlowReachable,
    /// Whether the block exits implicitly.
    FlowImplicitReturn,
    /// Parse outcome of a pattern literal.
    PatternStatus,
    /// Flags of a pattern literal.
    PatternFlags,
    /// Character leaves of a pattern with source ranges.
    PatternCharacter,
    /// Character classes of a pattern with source ranges.
    PatternClass,
    /// Number of stable initializer steps to a target.
    BindingDepth,
    /// Number of reads in value position.
    BindingValueReads,
    /// File locations of the declarations of a symbol.
    BindingDeclaration,
    /// Path query scoped to a control flow region.
    FlowPath,
    /// Adjacent character sequences in a bracket expression.
    PatternSequence,
    /// Parser diagnostic ranges for a pattern or its flags.
    PatternIssue,
    /// Backreferences and their relation to the capture.
    PatternReference,
    /// Stable target of an unreassigned declaration.
    BindingTarget,
    /// Canonical runtime-value equality key for a pure compile-time constant expression.
    ConstantKey,
}
