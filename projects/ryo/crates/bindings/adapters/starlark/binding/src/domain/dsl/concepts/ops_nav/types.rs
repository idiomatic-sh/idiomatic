//! Data types for navigation verb plans and parsed navigation steps.

use super::super::args::types::ReservedKwargs;
use super::super::ir_call::types::ArgLookup;
use super::super::ir_expr::types::InlinePred;
use super::super::ir_handle::types::{StarAxis, StarPath, StarStage, StarStepKey};
use super::super::ir_ids::types::{ArgIndex, StarAttr, TickCount};
use ryo::query::select::Kinds;

/// Borrowed parameter bundle passed to `OpsNavView::preflight_nav_args`.
#[derive(Clone, Copy)]
pub(crate) struct NavPreflightCtx {
    /// Owned string bytes required when materializing the navigation axis.
    pub(crate) axis_bytes: TickCount,
    /// Anchor stage governing inline predicate compilation (`Ast` or `Line`).
    pub(crate) stage: StarStage,
    /// Clause-level condition count already accumulated on the receiver selector.
    pub(crate) existing_conds: TickCount,
    /// Optional positional or keyword `kind` argument lookup.
    pub(crate) kind_arg: ArgLookup,
    /// Whether `kind` is required by this navigation verb.
    pub(crate) require_kind: NavKindReq,
    /// Reserved keyword set excluded from inline predicate parsing.
    pub(crate) reserved: ReservedKwargs,
}

/// Borrowed Phase-1 navigation axis deferring `StarText(Box::from(...))` allocation until whole-call preflight passes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum NavAxisPlan<'a> {
    /// Named AST field borrowed directly from Starlark argument storage (`field(name, ...)`).
    Field(StarAttr<'a>),
    /// Direct child.
    Child,
    /// Proper descendant.
    Contains,
    /// Immediate parent.
    Parent,
    /// Nearest matching ancestor.
    Nearest,
    /// Any matching ancestor.
    Ancestor,
    /// Following sibling.
    After,
    /// Preceding sibling.
    Before,
    /// Immediately preceding sibling or line.
    Prev,
    /// Immediately following sibling or line.
    Next,
    /// Earlier node in prior order.
    Prior,
    /// Leading trivia/token.
    Leading,
    /// Semantic declaration edge.
    Declaration,
    /// Semantic shadowed-binding edge.
    Shadowed,
}

/// Whether a navigation verb or branch starter requires an explicit `kind` argument.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum NavKindReq {
    /// `kind` must be supplied.
    Required,
    /// `kind` defaults to `"*"`.
    Optional,
}

/// Resolved borrowed navigation verb template shared by branch starters and navigation chaining.
pub(crate) struct NavVerbPlan<'a> {
    /// Borrowed navigation axis (converted to owned [`StarAxis`] only after Phase-1 preflight passes).
    pub(crate) axis: NavAxisPlan<'a>,
    /// Sibling equality key plan.
    pub(crate) key: StarStepKey,
    /// Positional slot for `kind`.
    pub(crate) kind_pos: ArgIndex,
    /// Whether `kind` is required.
    pub(crate) require_kind: NavKindReq,
    /// Reserved keyword set.
    pub(crate) reserved: ReservedKwargs,
}

/// Parsed navigation arguments shared by `Selector` and `Branch` chaining methods.
pub(crate) struct NavStepArgs {
    /// Navigation axis.
    pub(crate) axis: StarAxis,
    /// Traversal path modifier.
    pub(crate) path: StarPath,
    /// Sibling key plan.
    pub(crate) key: StarStepKey,
    /// Target kind selection.
    pub(crate) kinds: Kinds,
    /// Proportional byte footprint of kind strings in `kinds`.
    pub(crate) kind_bytes: TickCount,
    /// Inline predicates on the target node.
    pub(crate) preds: Vec<InlinePred>,
}
