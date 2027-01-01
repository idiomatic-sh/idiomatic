//! Closed static Starlark global function, method, and inline-predicate dispatch tables.

use super::super::ir_call::types::{
    BoundaryMethod, BranchMethod, EmitMethod, GlobMethod, GlobalFn, LangMethod, MethodEntry,
    MultiScalar, NavMethodKind, PatternScalar, PolicyGlobal, ScalarMethod, SelectMethod,
    SelectorMethod, SeriesGlobal, SimpleUnaryScalar,
};
use super::super::ir_expr::types::{ModifierOp, PredKey};
use super::super::ir_ids::types::StarAttr;

/// Construct a compact `MethodEntry` pairing a static attribute name with its closed method variant.
const fn entry<T>(name: &'static str, method: T) -> MethodEntry<T> {
    MethodEntry {
        name: StarAttr(name),
        method,
    }
}

/// Complete closed table of native Starlark global functions (registered alongside `select`).
pub(crate) const GLOBAL_FUNCTIONS: &[(&str, GlobalFn)] = &[
    ("query", GlobalFn::Query),
    ("not_", GlobalFn::Mod(ModifierOp::Not)),
    ("gt", GlobalFn::Mod(ModifierOp::Gt)),
    ("ge", GlobalFn::Mod(ModifierOp::Ge)),
    ("lt", GlobalFn::Mod(ModifierOp::Lt)),
    ("le", GlobalFn::Mod(ModifierOp::Le)),
    ("field", GlobalFn::Branch(NavMethodKind::Field)),
    ("child", GlobalFn::Branch(NavMethodKind::Child)),
    ("contains", GlobalFn::Branch(NavMethodKind::Contains)),
    ("parent", GlobalFn::Branch(NavMethodKind::Parent)),
    ("ancestor", GlobalFn::Branch(NavMethodKind::Ancestor)),
    ("nearest", GlobalFn::Branch(NavMethodKind::Nearest)),
    ("prev", GlobalFn::Branch(NavMethodKind::Prev)),
    ("next", GlobalFn::Branch(NavMethodKind::Next)),
    ("prior", GlobalFn::Branch(NavMethodKind::Prior)),
    ("leading", GlobalFn::Branch(NavMethodKind::Leading)),
    ("declaration", GlobalFn::Branch(NavMethodKind::Declaration)),
    ("shadowed", GlobalFn::Branch(NavMethodKind::Shadowed)),
    ("after", GlobalFn::Branch(NavMethodKind::After)),
    ("before", GlobalFn::Branch(NavMethodKind::Before)),
    ("after_same", GlobalFn::Branch(NavMethodKind::AfterSame)),
    ("before_same", GlobalFn::Branch(NavMethodKind::BeforeSame)),
    (
        "char_len",
        GlobalFn::UnaryScalar(SimpleUnaryScalar::CharLen),
    ),
    ("lower", GlobalFn::UnaryScalar(SimpleUnaryScalar::Lower)),
    (
        "natural_key",
        GlobalFn::UnaryScalar(SimpleUnaryScalar::NaturalKey),
    ),
    (
        "first_in_file",
        GlobalFn::UnaryScalar(SimpleUnaryScalar::FirstInFile),
    ),
    (
        "prev_in_file",
        GlobalFn::UnaryScalar(SimpleUnaryScalar::PrevInFile),
    ),
    (
        "prior_count_in_file",
        GlobalFn::UnaryScalar(SimpleUnaryScalar::PriorCountInFile),
    ),
    (
        "count_in_file",
        GlobalFn::UnaryScalar(SimpleUnaryScalar::CountInFile),
    ),
    (
        "count_matches",
        GlobalFn::PatternScalar(PatternScalar::CountMatches),
    ),
    (
        "distinct_matches",
        GlobalFn::PatternScalar(PatternScalar::DistinctMatches),
    ),
    (
        "strip_prefix",
        GlobalFn::PatternScalar(PatternScalar::StripPrefix),
    ),
    (
        "strip_suffix",
        GlobalFn::PatternScalar(PatternScalar::StripSuffix),
    ),
    ("between", GlobalFn::Scalar(MultiScalar::Between)),
    ("leading_gap", GlobalFn::Scalar(MultiScalar::LeadingGap)),
    ("trailing_gap", GlobalFn::Scalar(MultiScalar::TrailingGap)),
    ("concat", GlobalFn::Scalar(MultiScalar::Concat)),
    ("tuple_", GlobalFn::Scalar(MultiScalar::Tuple)),
    (
        "ancestor_count",
        GlobalFn::Scalar(MultiScalar::AncestorCount),
    ),
    ("child_count", GlobalFn::Scalar(MultiScalar::ChildCount)),
    ("series_start", GlobalFn::Series(SeriesGlobal::Start)),
    ("series_col", GlobalFn::Series(SeriesGlobal::Col)),
    ("series_value", GlobalFn::Series(SeriesGlobal::Value)),
    ("series_diff", GlobalFn::Series(SeriesGlobal::Diff)),
    ("series_prior_max", GlobalFn::Series(SeriesGlobal::PriorMax)),
    ("maximum", GlobalFn::Series(SeriesGlobal::Maximum)),
    (
        "distinct_count",
        GlobalFn::Series(SeriesGlobal::DistinctCount),
    ),
    ("flow_void", GlobalFn::Policy(PolicyGlobal::FlowVoid)),
    ("path_before", GlobalFn::Policy(PolicyGlobal::PathBefore)),
    ("flow_step_op", GlobalFn::Policy(PolicyGlobal::FlowStepOp)),
    (
        "flow_selector",
        GlobalFn::Policy(PolicyGlobal::FlowSelector),
    ),
    ("path_count", GlobalFn::Policy(PolicyGlobal::PathCount)),
    ("keyed", GlobalFn::Policy(PolicyGlobal::Keyed)),
    ("key_by", GlobalFn::Policy(PolicyGlobal::KeyBy)),
    (
        "suppress_comments",
        GlobalFn::Policy(PolicyGlobal::SuppressComments),
    ),
    (
        "suppress_scoped",
        GlobalFn::Policy(PolicyGlobal::SuppressScoped),
    ),
    (
        "audit_comments",
        GlobalFn::Policy(PolicyGlobal::AuditComments),
    ),
];

/// The 5 locked starter methods exposed on `select`.
pub(crate) const SELECT_METHODS: &[MethodEntry<SelectMethod>] = &[
    entry("lang", SelectMethod::Lang),
    entry("glob", SelectMethod::Glob),
    entry("contents", SelectMethod::Contents),
    entry("line", SelectMethod::Line),
    entry("ast", SelectMethod::Ast),
];

/// The 4 coarse-to-specific narrowing methods exposed on `select.lang(...)`.
pub(crate) const LANG_METHODS: &[MethodEntry<LangMethod>] = &[
    entry("glob", LangMethod::Glob),
    entry("contents", LangMethod::Contents),
    entry("line", LangMethod::Line),
    entry("ast", LangMethod::Ast),
];

/// Methods exposed on `GlobSelector` (`GlobScope`).
pub(crate) const GLOB_METHODS: &[MethodEntry<GlobMethod>] = &[
    entry("ast", GlobMethod::Ast),
    entry("contents", GlobMethod::Contents),
    entry("line", GlobMethod::Line),
    entry("has", GlobMethod::Has),
    entry("no", GlobMethod::No),
    entry("count", GlobMethod::Count),
    entry("with_fields", GlobMethod::WithFields),
    entry("suppress", GlobMethod::Suppress),
];

/// Methods exposed on `Selector` (zero SQL verbs).
pub(crate) const SELECTOR_METHODS: &[MethodEntry<SelectorMethod>] = &[
    entry("field", SelectorMethod::Nav(NavMethodKind::Field)),
    entry("parent", SelectorMethod::Nav(NavMethodKind::Parent)),
    entry("prev", SelectorMethod::Nav(NavMethodKind::Prev)),
    entry("next", SelectorMethod::Nav(NavMethodKind::Next)),
    entry("prior", SelectorMethod::Nav(NavMethodKind::Prior)),
    entry("leading", SelectorMethod::Nav(NavMethodKind::Leading)),
    entry(
        "declaration",
        SelectorMethod::Nav(NavMethodKind::Declaration),
    ),
    entry("shadowed", SelectorMethod::Nav(NavMethodKind::Shadowed)),
    entry("after_same", SelectorMethod::Nav(NavMethodKind::AfterSame)),
    entry(
        "before_same",
        SelectorMethod::Nav(NavMethodKind::BeforeSame),
    ),
    entry("after", SelectorMethod::Nav(NavMethodKind::After)),
    entry("before", SelectorMethod::Nav(NavMethodKind::Before)),
    entry("child", SelectorMethod::Nav(NavMethodKind::Child)),
    entry("contains", SelectorMethod::Nav(NavMethodKind::Contains)),
    entry("ancestor", SelectorMethod::Nav(NavMethodKind::Ancestor)),
    entry("nearest", SelectorMethod::Nav(NavMethodKind::Nearest)),
    entry("is_first", SelectorMethod::Boundary(BoundaryMethod::First)),
    entry("is_last", SelectorMethod::Boundary(BoundaryMethod::Last)),
    entry("is_only", SelectorMethod::Boundary(BoundaryMethod::Only)),
    entry("emit", SelectorMethod::Emit(EmitMethod::Emit)),
    entry("emit_line", SelectorMethod::Emit(EmitMethod::EmitLine)),
    entry("emit_first", SelectorMethod::Emit(EmitMethod::EmitFirst)),
    entry("keyed", SelectorMethod::Emit(EmitMethod::Keyed)),
    entry("span", SelectorMethod::Emit(EmitMethod::Span)),
    entry("has", SelectorMethod::Has),
    entry("no", SelectorMethod::No),
    entry("count", SelectorMethod::Count),
    entry("flow_void", SelectorMethod::FlowVoid),
    entry("with_fields", SelectorMethod::WithFields),
    entry("suppress", SelectorMethod::Suppress),
    entry("cycles", SelectorMethod::Cycles),
    entry("reachable", SelectorMethod::Reachable),
];

/// Methods exposed on `Branch`.
pub(crate) const BRANCH_METHODS: &[MethodEntry<BranchMethod>] = &[
    entry("first", BranchMethod::First),
    entry("last", BranchMethod::Last),
    entry("field", BranchMethod::Nav(NavMethodKind::Field)),
    entry("parent", BranchMethod::Nav(NavMethodKind::Parent)),
    entry("prev", BranchMethod::Nav(NavMethodKind::Prev)),
    entry("next", BranchMethod::Nav(NavMethodKind::Next)),
    entry("prior", BranchMethod::Nav(NavMethodKind::Prior)),
    entry("leading", BranchMethod::Nav(NavMethodKind::Leading)),
    entry("declaration", BranchMethod::Nav(NavMethodKind::Declaration)),
    entry("shadowed", BranchMethod::Nav(NavMethodKind::Shadowed)),
    entry("after_same", BranchMethod::Nav(NavMethodKind::AfterSame)),
    entry("before_same", BranchMethod::Nav(NavMethodKind::BeforeSame)),
    entry("after", BranchMethod::Nav(NavMethodKind::After)),
    entry("before", BranchMethod::Nav(NavMethodKind::Before)),
    entry("child", BranchMethod::Nav(NavMethodKind::Child)),
    entry("contains", BranchMethod::Nav(NavMethodKind::Contains)),
    entry("ancestor", BranchMethod::Nav(NavMethodKind::Ancestor)),
    entry("nearest", BranchMethod::Nav(NavMethodKind::Nearest)),
    entry("is_first", BranchMethod::Boundary(BoundaryMethod::First)),
    entry("is_last", BranchMethod::Boundary(BoundaryMethod::Last)),
    entry("is_only", BranchMethod::Boundary(BoundaryMethod::Only)),
    entry("has", BranchMethod::Has),
    entry("no", BranchMethod::No),
    entry("count", BranchMethod::Count),
];

/// Predicate methods exposed on `PropRef` and `Expr`.
pub(crate) const SCALAR_METHODS: &[MethodEntry<ScalarMethod>] = &[
    entry("is_", ScalarMethod::Is),
    entry("matches", ScalarMethod::Matches),
    entry("starts_with", ScalarMethod::StartsWith),
    entry("ends_with", ScalarMethod::EndsWith),
    entry("glob", ScalarMethod::Glob),
];

/// Built-in inline predicate keyword mappings (sorted alphabetically for O(log N) binary search).
pub(crate) const INLINE_PRED_KEYS: &[(&str, PredKey)] = &[
    ("capture", PredKey::Capture),
    ("ends_with", PredKey::EndsWith),
    ("line", PredKey::Line),
    ("line_head", PredKey::LineHead),
    ("matches", PredKey::Matches),
    ("op", PredKey::Op),
    ("starts_with", PredKey::StartsWith),
    ("tag", PredKey::Tag),
    ("text", PredKey::Text),
];
