//! Pure data contracts for flattened Starlark call arguments, factored method enums, and `RyoData`.

use super::super::ir_expr::types::{CondVal, ExprVal, ModifierOp, ModifierPayload, SeriesVal};
use super::super::ir_handle::types::{
    BranchHandle, QueryHandle, StarCross, StarFlowSelector, StarFlowStepOp, StarGlob, StarLang,
    StarReachable, StarSelector, StarSuppression,
};
use super::super::ir_ids::types::{ArenaDepth, StarAttr, StarInt, TickCount};
use super::super::vocab::types::AttrProp;
use ryo::query::select::NodeVar;
use std::sync::Arc;

mod conversions;

/// Index into a flattened `CallInput::nodes` arena.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) struct ArgIdx(pub(crate) usize);

/// Child-index cursor inside a fixed-stack [`WalkFrame`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct WalkCursor(pub(crate) usize);

/// Fixed-stack frame stepping through nested `ArgNode` containers without heap allocation.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct WalkFrame {
    /// Arena index of the active container (`List`, `Tuple`, or `Dict`).
    pub(crate) idx: ArgIdx,
    /// Next child index inside the container.
    pub(crate) next_child: WalkCursor,
}

/// Closed step classification deciding whether a visited `ArgNode` pushes a `WalkFrame`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum WalkEnter {
    /// Leaf or empty container (no child traversal required).
    Leaf,
    /// Non-empty container (`List`, `Tuple`, or `Dict`) requiring child traversal.
    Container,
}

/// Measured byte charge and container-entry status of one visited `ArgNode`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct MeasuredArgNode {
    /// Own native byte charge of the visited node.
    pub(crate) bytes: TickCount,
    /// Whether the node opens a non-empty child traversal frame.
    pub(crate) enter: WalkEnter,
}

/// Closed lookup outcome for optional arguments.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ArgLookup {
    /// Argument was supplied at `ArgIdx`.
    Present(ArgIdx),
    /// Argument was omitted.
    Absent,
}

/// One named keyword argument unpacked from a Starlark call.
#[derive(Clone, Copy, Debug)]
pub(crate) struct NamedArg<'a> {
    /// Keyword name borrowed from the active call input.
    pub(crate) name: StarAttr<'a>,
    /// Index of unpacked argument value inside `CallInput::nodes`.
    pub(crate) value: ArgIdx,
}

/// One string-keyed entry unpacked from a Starlark dictionary argument.
#[derive(Clone, Copy, Debug)]
pub(crate) struct DictEntry<'a> {
    /// UTF-8 dictionary key borrowed from the active call input.
    pub(crate) key: StarAttr<'a>,
    /// Index of unpacked entry value inside `CallInput::nodes`.
    pub(crate) value: ArgIdx,
}

/// Non-recursive unpacked Starlark argument value stored inside `CallInput::nodes`.
#[derive(Clone, Debug)]
pub(crate) enum ArgNode<'a> {
    /// Starlark `None`.
    None,
    /// Starlark `True`.
    BoolTrue,
    /// Starlark `False`.
    BoolFalse,
    /// Starlark signed integer.
    Int(StarInt),
    /// Starlark UTF-8 string borrowed directly from the VM heap.
    Text(StarAttr<'a>),
    /// Starlark list of child `ArgIdx`s.
    List(Vec<ArgIdx>),
    /// Starlark tuple of child `ArgIdx`s.
    Tuple(Vec<ArgIdx>),
    /// Starlark string-keyed dict of entries.
    Dict(Vec<DictEntry<'a>>),
    /// Borrowed native `RyoData` payload from the VM heap.
    Ryo(&'a RyoData),
}

/// Complete unpacked positional and keyword arguments of one Starlark invocation.
#[derive(Clone, Debug)]
pub(crate) struct CallInput<'a> {
    /// Flat arena of unpacked argument nodes.
    pub(crate) nodes: Vec<ArgNode<'a>>,
    /// Positional argument root indices.
    pub(crate) pos: Vec<ArgIdx>,
    /// Keyword argument entries.
    pub(crate) named: Vec<NamedArg<'a>>,
}

/// Shared navigation verb enum across branch starters, `Selector`, and `Branch`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum NavMethodKind {
    /// `field`.
    Field,
    /// `parent`.
    Parent,
    /// `prev`.
    Prev,
    /// `next`.
    Next,
    /// `prior`.
    Prior,
    /// `leading`.
    Leading,
    /// `declaration`.
    Declaration,
    /// `shadowed`.
    Shadowed,
    /// `after_same`.
    AfterSame,
    /// `before_same`.
    BeforeSame,
    /// `after`.
    After,
    /// `before`.
    Before,
    /// `child`.
    Child,
    /// `contains`.
    Contains,
    /// `ancestor`.
    Ancestor,
    /// `nearest`.
    Nearest,
}

/// Simple 1-arg unary scalar transform globals.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum SimpleUnaryScalar {
    /// `char_len(x)`.
    CharLen,
    /// `lower(x)`.
    Lower,
    /// `natural_key(x)`.
    NaturalKey,
    /// `first_in_file(x)`.
    FirstInFile,
    /// `prev_in_file(x)`.
    PrevInFile,
    /// `prior_count_in_file(x)`.
    PriorCountInFile,
    /// `count_in_file(x)`.
    CountInFile,
}

/// Text+pattern 2-arg scalar transform globals.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum PatternScalar {
    /// `count_matches(x, pat)`.
    CountMatches,
    /// `distinct_matches(x, pat)`.
    DistinctMatches,
    /// `strip_prefix(x, pref)`.
    StripPrefix,
    /// `strip_suffix(x, suff)`.
    StripSuffix,
}

/// Span-measure, variadic, and count scalar globals.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum MultiScalar {
    /// `between(a, b)`.
    Between,
    /// `leading_gap(v)`.
    LeadingGap,
    /// `trailing_gap(v)`.
    TrailingGap,
    /// `concat(*xs)`.
    Concat,
    /// `tuple_(*xs)`.
    Tuple,
    /// `ancestor_count(v, kinds)`.
    AncestorCount,
    /// `child_count(v, kinds)`.
    ChildCount,
}

/// Window series and aggregate globals.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum SeriesGlobal {
    /// `series_start(v)`.
    Start,
    /// `series_col(v, prop)`.
    Col,
    /// `series_value(expr)`.
    Value,
    /// `series_diff(a, b)`.
    Diff,
    /// `series_prior_max(order, values)`.
    PriorMax,
    /// `maximum(series)`.
    Maximum,
    /// `distinct_count(series)`.
    DistinctCount,
}

/// CFG, witness dedup, and suppression policy globals.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum PolicyGlobal {
    /// `flow_void(v = None)`.
    FlowVoid,
    /// `path_before(targets, child, parent)`.
    PathBefore,
    /// `flow_step_op(step_index, operator)`.
    FlowStepOp,
    /// `flow_selector(kinds, operators = None, selection = None)`.
    FlowSelector,
    /// `path_count(test, selectors)`.
    PathCount,
    /// `keyed(selector, key)`.
    Keyed,
    /// `key_by(branch, owner, prop)`.
    KeyBy,
    /// `suppress_comments(rules, directive, entry)`.
    SuppressComments,
    /// `suppress_scoped(arg, scope = None)`.
    SuppressScoped,
    /// `audit_comments(rules, directive, entry)`.
    AuditComments,
}

/// Closed top-level native Starlark global function dispatch enum (factored by family).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum GlobalFn {
    /// `query(match, unless = None, suppress = None)`.
    Query,
    /// Comparator modifier (`not_`, `gt`, `ge`, `lt`, `le`).
    Mod(ModifierOp),
    /// Branch starter (`field`, `child`, `contains`, ..., `before_same`).
    Branch(NavMethodKind),
    /// Simple 1-arg scalar transform.
    UnaryScalar(SimpleUnaryScalar),
    /// Text+pattern 2-arg scalar transform.
    PatternScalar(PatternScalar),
    /// Span-measure, variadic, or ancestor/child count scalar.
    Scalar(MultiScalar),
    /// Window series or aggregate helper.
    Series(SeriesGlobal),
    /// CFG, witness dedup, or suppression policy helper.
    Policy(PolicyGlobal),
}

/// The 5 locked starter methods available on the `select` singleton.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum SelectMethod {
    /// `select.lang(name)`.
    Lang,
    /// `select.glob(...)`.
    Glob,
    /// `select.contents(...)`.
    Contents,
    /// `select.line(...)`.
    Line,
    /// `select.ast(...)`.
    Ast,
}

/// The 4 narrowing methods available on `LanguageScope` (`select.lang(name)`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum LangMethod {
    /// `lang.glob(...)`.
    Glob,
    /// `lang.contents(...)`.
    Contents,
    /// `lang.line(...)`.
    Line,
    /// `lang.ast(...)`.
    Ast,
}

/// Methods available on `GlobSelector` (`GlobScope`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum GlobMethod {
    /// `.ast(...)`.
    Ast,
    /// `.contents(...)`.
    Contents,
    /// `.line(...)`.
    Line,
    /// `.has(*filenames)` on directory globs OR `.has(other, on = ...)` cross-file match.
    Has,
    /// `.no(*filenames)` on directory globs OR `.no(other, on = ...)` cross-file anti-match.
    No,
    /// `.count(pred, by = ..., distinct = ...)` repo-wide cardinality count.
    Count,
    /// `.with_fields(**cols)`.
    WithFields,
    /// `.suppress(spec)`.
    Suppress,
}

/// Boundary check methods shared by `Selector` and `Branch`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum BoundaryMethod {
    /// `.is_first()`.
    First,
    /// `.is_last()`.
    Last,
    /// `.is_only()`.
    Only,
}

/// Emission and span-override methods on `Selector`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum EmitMethod {
    /// `.emit(var)`.
    Emit,
    /// `.emit_line()`.
    EmitLine,
    /// `.emit_first()`.
    EmitFirst,
    /// `.keyed(var)`.
    Keyed,
    /// `.span(start, end)`.
    Span,
}

/// Methods available on `Selector` (factored by family; zero SQL verbs).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum SelectorMethod {
    /// Linear navigation step.
    Nav(NavMethodKind),
    /// Boundary assertion (`.is_first`, `.is_last`, `.is_only`).
    Boundary(BoundaryMethod),
    /// Emission or span projection.
    Emit(EmitMethod),
    /// `.has(*branches_or_conds)` (single-file) OR `.has(other, on = ...)` (cross-file match).
    Has,
    /// `.no(*branches)` (single-file) OR `.no(other, on = ...)` (cross-file anti-match).
    No,
    /// `.count(branch, threshold)` (single-file) OR `.count(pred, by = ..., distinct = ...)` (repo-wide).
    Count,
    /// `.flow_void()`.
    FlowVoid,
    /// `.with_fields(**cols)`.
    WithFields,
    /// `.suppress(spec)`.
    Suppress,
    /// `.cycles(from_ = ..., to = ...)`.
    Cycles,
    /// `.reachable(from_ = ..., to = ...)`.
    Reachable,
}

/// Methods available on `Branch` (factored by family).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum BranchMethod {
    /// Linear navigation step.
    Nav(NavMethodKind),
    /// Boundary assertion (`.is_first`, `.is_last`, `.is_only`).
    Boundary(BoundaryMethod),
    /// `.first()`.
    First,
    /// `.last()`.
    Last,
    /// `.has(*branches_or_conds)`.
    Has,
    /// `.no(*branches)`.
    No,
    /// `.count(branch, threshold)`.
    Count,
}

/// Predicate methods available on `PropRef` and `Expr`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum ScalarMethod {
    /// `.is_(rhs_or_mod)`.
    Is,
    /// `.matches(pat_or_not)`.
    Matches,
    /// `.starts_with(prefix_or_not)`.
    StartsWith,
    /// `.ends_with(suffix_or_not)`.
    EndsWith,
    /// `.glob(pat_or_not)`.
    Glob,
}

/// Bound callable target carried inside `RyoData::Callable` (`Arc`-shared for O(1) method lookup).
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum CallableTarget {
    /// Top-level native global function.
    Global(GlobalFn),
    /// Bound method on `select`.
    Select(SelectMethod),
    /// Bound narrowing method on `StarLang` (`select.lang(...)`).
    Lang(Arc<StarLang>, LangMethod),
    /// Bound method on `GlobScope` (`select.glob(...)`).
    Glob(Arc<StarGlob>, GlobMethod),
    /// Bound method on single-file `Selector`.
    Selector(Arc<StarSelector>, SelectorMethod),
    /// Bound method on cross-file `CountSelector` or `CrossSelector`.
    Cross(Arc<StarCross>, SelectorMethod),
    /// Bound method on `Branch`.
    Branch(BranchHandle, BranchMethod),
    /// Bound `.count(pred)` method on `.reachable(from_ = ..., to = ...)`.
    ReachableCount(Arc<StarReachable>),
    /// Bound scalar predicate method on `PropRef` or `Expr`.
    Scalar(Arc<ExprVal>, ScalarMethod),
}

/// Boxed typed attribute reference (`var.<prop>` or `var.<bound>`) keeping `RyoData` 8-byte aligned for Starlark's bump heap.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct StarPropRef {
    /// Owning cursor handle variable.
    pub(crate) var: NodeVar,
    /// Built-in fact property or span-boundary property.
    pub(crate) prop: AttrProp,
}

/// Closed native payload held inside `RyoValue` (`Arc`-shared for O(1) clones).
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum RyoData {
    /// Global `select` singleton.
    Select,
    /// Language scope handle (`select.lang("rust")`).
    Lang(Arc<StarLang>),
    /// File or directory glob scope wrapping canonical `GlobScope`.
    Glob(Arc<StarGlob>),
    /// Single-file selector handle wrapping canonical `Selector`.
    Selector(Arc<StarSelector>),
    /// Cross-file handle wrapping canonical `CountSelector` or `CrossSelector`.
    Cross(Arc<StarCross>),
    /// Reusable relative branch handle wrapping canonical `Branch`.
    Branch(BranchHandle),
    /// Intermediate `.reachable(from_ = ..., to = ...)` handle awaiting `.count(pred)`.
    Reachable(Arc<StarReachable>),
    /// Typed attribute reference (`var.<prop>` or `var.<bound>`), boxed so `RyoData` stays 8-byte aligned.
    PropRef(Box<StarPropRef>),
    /// Budgeted canonical SDK scalar expression.
    Expr(Arc<ExprVal>),
    /// Comparator modifier (`not_`, `gt`, `ge`, `lt`, `le`), boxed to keep `RyoData` compact.
    Modifier(ModifierOp, Box<ModifierPayload>),
    /// Budgeted canonical SDK window series.
    Series(Arc<SeriesVal>),
    /// Canonical SDK scalar or CFG condition paired with its byte footprint.
    Cond(Arc<CondVal>),
    /// Canonical top-level `Query` exported as `QUERY`.
    Query(QueryHandle),
    /// Author-facing suppression policy applied fluently to `Query` or selector arms.
    Suppress(Arc<StarSuppression>),
    /// Control-flow step operator.
    FlowStepOp(StarFlowStepOp),
    /// Budgeted control-flow instruction selector.
    FlowSelector(Arc<StarFlowSelector>),
    /// Bound method or global callable.
    Callable(Arc<CallableTarget>),
}

/// Closed result of extracting a `NodeVar` from a `RyoData`.
#[derive(Clone, Copy)]
pub(crate) enum VarLookup {
    /// Value is a selector or branch handle.
    Found(NodeVar),
    /// Value is not a handle.
    NotHandle,
}

/// Static mapping from a Starlark method name to its closed method enum variant.
#[derive(Clone, Copy)]
pub(crate) struct MethodEntry<T> {
    /// Starlark attribute name.
    pub(crate) name: StarAttr<'static>,
    /// Closed method variant.
    pub(crate) method: T,
}

/// Zero-allocation expression preflight cost matching `ArgsView::unpack_expr_val` and `TupleExprView::build_tuple`.
#[derive(Clone, Copy)]
pub(crate) struct KeyExprCost {
    /// Proportional native byte footprint.
    pub(crate) bytes: TickCount,
    /// Expression AST node count.
    pub(crate) nodes: TickCount,
    /// Expression nesting depth.
    pub(crate) depth: ArenaDepth,
}
