//! Closed string, digit, and budget constants for capture slots, cross-file relations, and companion file checks.

use super::types::SyntaxFact;

/// Maximum selector or branch nesting depth permitted during lowering.
pub(super) const MAX_ARENA_DEPTH: usize = 64_usize;
/// Maximum total arena node visits permitted while lowering one query.
pub(super) const MAX_ARENA_NODES: usize = 4_096_usize;
/// Maximum total Stage-2 `(positive_arm, exclusion)` `NotExists` pairs permitted per query.
pub(super) const MAX_STAGE2_EXCLUSION_PAIRS: usize = 4_096_usize;
/// Decimal ASCII digit table indexed by `n % 10`.
pub(super) const DIGIT_BYTES: [u8; 10] = *b"0123456789";
/// Lowercase hexadecimal ASCII digit table indexed by `n & 0xf`.
pub(super) const HEX_BYTES: [u8; 16] = *b"0123456789abcdef";
/// Unscoped variable capture prefix (`_var_1`, `_var_2`, ...).
pub(super) const VAR_PREFIX: &str = "_var_";
/// Scoped module capture prefix (`_m{scope}_v{ordinal}`).
pub(super) const SCOPED_MODULE_PREFIX: &str = "_m";
/// Scoped module capture variable separator (`_v`).
pub(super) const SCOPED_VAR_INFIX: &str = "_v";
/// Deterministic capture prefix for canonicalized auto-bound handles (`_b0`, `_b1`, ...).
pub(super) const AUTO_BIND_PREFIX: &str = "_b";
/// Default root capture name when no explicit variable is bound to root.
pub(super) const ROOT_CAPTURE: &str = "_root";
/// Canonical capture spelling of [`crate::select::types::NodeVar::root()`] (`_var_0`).
pub(super) const ROOT_VAR_CAPTURE: &str = "_var_0";
/// Extracted primary anchor column name for cross-file relations.
pub(super) const COL_ANCHOR: &str = "_anchor";
/// Extracted Stage-1 witness identity column name preserving cardinality through Stage-2 dedup.
pub(super) const COL_WITNESS: &str = "_witness";
/// Extracted join/group key column prefix (`_k0`, `_k1`, ...).
pub(super) const COL_KEY_PREFIX: &str = "_k";
/// Extracted payload field column prefix (`_f0`, `_f1`, ...).
pub(super) const COL_FIELD_PREFIX: &str = "_f";
/// Extracted distinct grouping column name.
pub(super) const COL_DISTINCT: &str = "_distinct";
/// Extracted cycle source vertex column name.
pub(super) const COL_FROM: &str = "_from";
/// Extracted cycle destination vertex column name.
pub(super) const COL_TO: &str = "_to";
/// Rule-ordinal prefix for explicitly scoped synthetic cross-file relations.
pub(super) const RULE_SCOPE_PREFIX: &str = "_r";
/// Extracted group-by relation prefix.
pub(super) const REL_GROUP_PREFIX: &str = "_group_";
/// Extracted left join/anti-join relation prefix.
pub(super) const REL_LEFT_PREFIX: &str = "_left_";
/// Extracted right join/anti-join relation prefix.
pub(super) const REL_RIGHT_PREFIX: &str = "_right_";
/// Extracted cycle edge relation prefix.
pub(super) const REL_EDGES_PREFIX: &str = "_edges_";
/// Extracted reachability edge relation prefix.
pub(super) const REL_REACH_PREFIX: &str = "_reach_";
/// Extracted single-file field-bearing selector relation prefix.
pub(super) const REL_SINGLE_PREFIX: &str = "_single_";
/// Extracted exclusion selector relation prefix for Stage-2 `unless` subtraction.
pub(super) const REL_EXCL_PREFIX: &str = "_excl_";
/// Cross-file exclusion binding alias prefix.
pub(super) const ALIAS_EXCL_PREFIX: &str = "ex_";
/// Cross-file left/primary binding alias.
pub(super) const ALIAS_A: &str = "a";
/// Cross-file right/inner binding alias.
pub(super) const ALIAS_B: &str = "b";
/// Cross-file cycle edge binding alias.
pub(super) const ALIAS_EDGE: &str = "e";
/// Built-in files binding alias.
pub(super) const ALIAS_FILE: &str = "f";
/// Companion required-file binding alias prefix.
pub(super) const ALIAS_HAS_PREFIX: &str = "has_";
/// Companion forbidden-file binding alias prefix.
pub(super) const ALIAS_NO_PREFIX: &str = "no_";
/// Built-in files relation name.
pub(super) const REL_FILES: &str = "files";
/// Built-in files path column name.
pub(super) const COL_PATH: &str = "path";
/// Built-in files line-count column name.
pub(super) const COL_LINES: &str = "lines";
/// Path separator literal.
pub(super) const PATH_SEP: &str = "/";
/// Glob wildcard matching any file directly under a directory.
pub(super) const DIR_WILD_FILE: &str = "*";
/// Regex capturing parent directory prefix from a file path.
pub(super) const DIR_PREFIX_REGEX: &str = "^(.*)/[^/]+$";
/// Empty literal sentinel used when taking owned fields out of a `Drop` expression node.
pub(super) const EMPTY_LITERAL: &str = "";

/// Closed catalog of all 41 [`SyntaxFact`] variants in canonical order.
pub(super) const ALL_SYNTAX_FACTS: [SyntaxFact; 41] = [
    SyntaxFact::ExpressionKey,
    SyntaxFact::ExpressionPure,
    SyntaxFact::NumericRadix,
    SyntaxFact::NumericValue,
    SyntaxFact::NumericDigits,
    SyntaxFact::NumericSuffix,
    SyntaxFact::NumericFloat,
    SyntaxFact::RangeStart,
    SyntaxFact::NumericOrder,
    SyntaxFact::RangeEnd,
    SyntaxFact::StaticName,
    SyntaxFact::QualifiedName,
    SyntaxFact::NumericExact,
    SyntaxFact::StringDecoded,
    SyntaxFact::StringRaw,
    SyntaxFact::StringEscaped,
    SyntaxFact::DecorationTarget,
    SyntaxFact::DecorationArguments,
    SyntaxFact::DecorationItem,
    SyntaxFact::BindingId,
    SyntaxFact::BindingKind,
    SyntaxFact::BindingState,
    SyntaxFact::BindingAccess,
    SyntaxFact::BindingReads,
    SyntaxFact::BindingWrites,
    SyntaxFact::ScopeId,
    SyntaxFact::FlowReachable,
    SyntaxFact::FlowImplicitReturn,
    SyntaxFact::PatternStatus,
    SyntaxFact::PatternFlags,
    SyntaxFact::PatternCharacter,
    SyntaxFact::PatternClass,
    SyntaxFact::BindingDepth,
    SyntaxFact::BindingValueReads,
    SyntaxFact::BindingDeclaration,
    SyntaxFact::FlowPath,
    SyntaxFact::PatternSequence,
    SyntaxFact::PatternIssue,
    SyntaxFact::PatternReference,
    SyntaxFact::BindingTarget,
    SyntaxFact::ConstantKey,
];
