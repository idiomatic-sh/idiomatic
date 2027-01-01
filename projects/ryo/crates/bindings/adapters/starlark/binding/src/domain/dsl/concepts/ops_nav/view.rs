//! Pure borrowed view planning navigation verbs and parsing step arguments for `Selector` and `Branch`.

use super::super::super::constants;
use super::super::super::errors::DslError;
use super::super::super::types::DslByteBudget;
use super::super::args::types::{KwargRole, ReservedKwargs};
use super::super::args::view::{ArgsView, KwargRoleView};
use super::super::ir_call::types::{ArgLookup, ArgNode, CallInput, NavMethodKind};
use super::super::ir_handle::types::{StarAxis, StarStage, StarStepKey};
use super::super::ir_ids::types::{ArgIndex, StarAttr, StarText, TickCount};
use super::super::ir_ops::view::FaultView;
use super::super::path_args::view::PathArgsView;
use super::super::pred_args::view::{PredArgsView, PredPreflightView};
use super::super::value_text::constants as val_const;
use super::super::vocab::view::VocabView;
use super::types::{NavAxisPlan, NavKindReq, NavPreflightCtx, NavStepArgs, NavVerbPlan};
use ryo::query::select::{Kinds, NodeVar};

/// Pure `Copy` view measuring and materializing a borrowed [`NavAxisPlan`] only after Phase-1 preflight passes.
#[derive(Clone, Copy)]
pub(crate) struct NavAxisPlanView<'a>(pub(crate) NavAxisPlan<'a>);

impl NavAxisPlanView<'_> {
    /// Return the owned string byte footprint required when materializing `self.0`.
    pub(crate) const fn axis_bytes(self) -> TickCount {
        match self.0 {
            NavAxisPlan::Field(name) => TickCount(name.0.len()),
            NavAxisPlan::Child
            | NavAxisPlan::Contains
            | NavAxisPlan::Parent
            | NavAxisPlan::Nearest
            | NavAxisPlan::Ancestor
            | NavAxisPlan::After
            | NavAxisPlan::Before
            | NavAxisPlan::Prev
            | NavAxisPlan::Next
            | NavAxisPlan::Prior
            | NavAxisPlan::Leading
            | NavAxisPlan::Declaration
            | NavAxisPlan::Shadowed => TickCount(0_usize),
        }
    }

    /// Convert `self.0` into an owned [`StarAxis`] AFTER whole-call preflight has succeeded.
    pub(crate) fn into_owned(self) -> StarAxis {
        match self.0 {
            NavAxisPlan::Field(name) => StarAxis::Field(StarText(Box::from(name.0))),
            NavAxisPlan::Child => StarAxis::Child,
            NavAxisPlan::Contains => StarAxis::Contains,
            NavAxisPlan::Parent => StarAxis::Parent,
            NavAxisPlan::Nearest => StarAxis::Nearest,
            NavAxisPlan::Ancestor => StarAxis::Ancestor,
            NavAxisPlan::After => StarAxis::After,
            NavAxisPlan::Before => StarAxis::Before,
            NavAxisPlan::Prev => StarAxis::Prev,
            NavAxisPlan::Next => StarAxis::Next,
            NavAxisPlan::Prior => StarAxis::Prior,
            NavAxisPlan::Leading => StarAxis::Leading,
            NavAxisPlan::Declaration => StarAxis::Declaration,
            NavAxisPlan::Shadowed => StarAxis::Shadowed,
        }
    }
}

/// Pure `Copy` view resolving standard single-axis navigation templates.
#[derive(Clone, Copy)]
struct NavVerbView(NavMethodKind);

impl NavVerbView {
    /// Build the default borrowed `NavVerbPlan` for standard single-axis navigation verbs.
    fn simple_plan(self) -> NavVerbPlan<'static> {
        let (axis, require_kind, reserved) = match self.0 {
            NavMethodKind::Parent => (
                NavAxisPlan::Parent,
                NavKindReq::Optional,
                ReservedKwargs::KindThroughOutside,
            ),
            NavMethodKind::Prev => (
                NavAxisPlan::Prev,
                NavKindReq::Optional,
                ReservedKwargs::Kind,
            ),
            NavMethodKind::Next => (
                NavAxisPlan::Next,
                NavKindReq::Optional,
                ReservedKwargs::Kind,
            ),
            NavMethodKind::Prior => (
                NavAxisPlan::Prior,
                NavKindReq::Optional,
                ReservedKwargs::Kind,
            ),
            NavMethodKind::Leading => (
                NavAxisPlan::Leading,
                NavKindReq::Optional,
                ReservedKwargs::Kind,
            ),
            NavMethodKind::Declaration => (
                NavAxisPlan::Declaration,
                NavKindReq::Optional,
                ReservedKwargs::Kind,
            ),
            NavMethodKind::Shadowed => (
                NavAxisPlan::Shadowed,
                NavKindReq::Optional,
                ReservedKwargs::Kind,
            ),
            NavMethodKind::After => (
                NavAxisPlan::After,
                NavKindReq::Optional,
                ReservedKwargs::Kind,
            ),
            NavMethodKind::Before => (
                NavAxisPlan::Before,
                NavKindReq::Optional,
                ReservedKwargs::Kind,
            ),
            NavMethodKind::Child => (
                NavAxisPlan::Child,
                NavKindReq::Optional,
                ReservedKwargs::KindThrough,
            ),
            NavMethodKind::Contains => (
                NavAxisPlan::Contains,
                NavKindReq::Required,
                ReservedKwargs::KindOutside,
            ),
            NavMethodKind::Ancestor => (
                NavAxisPlan::Ancestor,
                NavKindReq::Required,
                ReservedKwargs::KindOutside,
            ),
            NavMethodKind::Nearest
            | NavMethodKind::Field
            | NavMethodKind::AfterSame
            | NavMethodKind::BeforeSame => (
                NavAxisPlan::Nearest,
                NavKindReq::Required,
                ReservedKwargs::KindThroughOutside,
            ),
        };
        NavVerbPlan {
            axis,
            key: StarStepKey::Auto,
            kind_pos: ArgIndex(0_usize),
            require_kind,
            reserved,
        }
    }
}

/// Pure borrowed view resolving navigation axes, keys, and step arguments from `CallInput`.
#[derive(Clone, Copy)]
pub(crate) struct OpsNavView<'a>(pub(crate) &'a CallInput<'a>);

impl<'a> OpsNavView<'a> {
    /// Resolve `after_same` or `before_same` keyed sibling navigation plan.
    fn resolve_same_nav(
        self,
        ctx: StarAttr<'_>,
        axis: NavAxisPlan<'static>,
        owner_var: NodeVar,
        new_var: NodeVar,
    ) -> Result<NavVerbPlan<'a>, DslError> {
        let args = ArgsView(self.0);
        let prop_idx = args.require_arg(ArgIndex(0_usize), val_const::KW_PROP, ctx)?;
        let prop = VocabView(args.unpack_str(prop_idx, ctx)?).parse_fact_property()?;
        Ok(NavVerbPlan {
            axis,
            key: StarStepKey::SameProp {
                owner: owner_var,
                sibling: new_var,
                property: prop,
            },
            kind_pos: ArgIndex(1_usize),
            require_kind: NavKindReq::Optional,
            reserved: ReservedKwargs::PropKindThroughOutside,
        })
    }

    /// Resolve the borrowed axis, key plan, and reserved keywords for a navigation verb without allocating `Box<str>`.
    pub(crate) fn resolve_nav_verb_plan(
        self,
        kind: NavMethodKind,
        owner_var: NodeVar,
        new_var: NodeVar,
        budget: DslByteBudget,
    ) -> Result<NavVerbPlan<'a>, DslError> {
        match kind {
            NavMethodKind::Field => {
                let args = ArgsView(self.0);
                let name_idx =
                    args.require_arg(ArgIndex(0_usize), val_const::KW_NAME, val_const::CTX_FIELD)?;
                let name = args.unpack_str(name_idx, val_const::CTX_FIELD)?;
                if name.0.len().saturating_add(64_usize) > budget.0 {
                    return Err(FaultView(StarAttr(constants::ERR_NATIVE_BUDGET)).into_error());
                }
                Ok(NavVerbPlan {
                    axis: NavAxisPlan::Field(name),
                    key: StarStepKey::Auto,
                    kind_pos: ArgIndex(1_usize),
                    require_kind: NavKindReq::Optional,
                    reserved: ReservedKwargs::NameKindThrough,
                })
            }
            NavMethodKind::AfterSame => self.resolve_same_nav(
                val_const::CTX_AFTER_SAME,
                NavAxisPlan::After,
                owner_var,
                new_var,
            ),
            NavMethodKind::BeforeSame => self.resolve_same_nav(
                val_const::CTX_BEFORE_SAME,
                NavAxisPlan::Before,
                owner_var,
                new_var,
            ),
            NavMethodKind::Parent
            | NavMethodKind::Prev
            | NavMethodKind::Next
            | NavMethodKind::Prior
            | NavMethodKind::Leading
            | NavMethodKind::Declaration
            | NavMethodKind::Shadowed
            | NavMethodKind::After
            | NavMethodKind::Before
            | NavMethodKind::Child
            | NavMethodKind::Contains
            | NavMethodKind::Ancestor
            | NavMethodKind::Nearest => Ok(NavVerbView(kind).simple_plan()),
        }
    }

    /// Phase-1 zero-allocation whole-call preflight for `kind`, `through`/`outside`, and inline predicate kwargs.
    pub(crate) fn preflight_nav_args(
        self,
        ctx: NavPreflightCtx,
        budget: DslByteBudget,
    ) -> Result<(), DslError> {
        let base_step = constants::STEP_HANDLE_BYTES;
        if base_step.saturating_add(ctx.axis_bytes.0) > budget.0 {
            return Err(FaultView(StarAttr(constants::ERR_NATIVE_BUDGET)).into_error());
        }
        let kw = KwargRoleView(ctx.reserved);
        let through_arg = if kw.classify(val_const::KW_THROUGH) == KwargRole::Reserved {
            self.0.named_at(val_const::KW_THROUGH)
        } else {
            ArgLookup::Absent
        };
        let outside_arg = if kw.classify(val_const::KW_OUTSIDE) == KwargRole::Reserved {
            self.0.named_at(val_const::KW_OUTSIDE)
        } else {
            ArgLookup::Absent
        };
        let path_view = PathArgsView(self.0);
        let kind_budget = DslByteBudget(
            budget
                .0
                .saturating_sub(base_step)
                .saturating_sub(ctx.axis_bytes.0),
        );
        let pre_kind = match ctx.kind_arg {
            ArgLookup::Present(idx) => path_view.estimate_kind_selection_bytes(idx, kind_budget)?.0,
            ArgLookup::Absent => {
                if ctx.require_kind == NavKindReq::Required {
                    return Err(FaultView(StarAttr(val_const::ERR_KIND_REQUIRED)).into_error());
                }
                0_usize
            }
        };
        let pre_path_budget = DslByteBudget(kind_budget.0.saturating_sub(pre_kind));
        let pre_path = path_view
            .estimate_edge_path_kwargs(through_arg, outside_arg, pre_path_budget)?
            .0;
        let pre_pred_budget = DslByteBudget(pre_path_budget.0.saturating_sub(pre_path));
        let pre_preds = PredPreflightView(self.0)
            .preflight_inline_preds(ctx.stage, ctx.reserved, ctx.existing_conds, pre_pred_budget)?
            .bytes
            .0;
        if base_step
            .saturating_add(ctx.axis_bytes.0)
            .saturating_add(pre_kind)
            .saturating_add(pre_path)
            .saturating_add(pre_preds)
            > budget.0
        {
            return Err(FaultView(StarAttr(constants::ERR_NATIVE_BUDGET)).into_error());
        }
        Ok(())
    }

    /// Parse arguments for any navigation method (`field`, `parent`, `prev`, `after_same`, `contains`, ...) via two-phase preflight.
    pub(crate) fn parse_nav_step(
        self,
        kind: NavMethodKind,
        owner_var: NodeVar,
        new_var: NodeVar,
        stage: StarStage,
        existing_conds: TickCount,
        budget: DslByteBudget,
    ) -> Result<NavStepArgs, DslError> {
        let base_step = constants::STEP_HANDLE_BYTES;
        if base_step > budget.0 {
            return Err(FaultView(StarAttr(constants::ERR_NATIVE_BUDGET)).into_error());
        }
        let rem_after_step = DslByteBudget(budget.0.saturating_sub(base_step));
        let args = ArgsView(self.0);
        let plan = self.resolve_nav_verb_plan(kind, owner_var, new_var, rem_after_step)?;
        let axis_bytes = NavAxisPlanView(plan.axis).axis_bytes();
        args.check_max_pos(
            ArgIndex(plan.kind_pos.0.saturating_add(1_usize)),
            val_const::CTX_NAV,
        )?;
        let kind_arg = args.get_arg(plan.kind_pos, val_const::KW_KIND, val_const::CTX_NAV)?;
        self.preflight_nav_args(
            NavPreflightCtx {
                axis_bytes,
                stage,
                existing_conds,
                kind_arg,
                require_kind: plan.require_kind,
                reserved: plan.reserved,
            },
            budget,
        )?;
        let axis = NavAxisPlanView(plan.axis).into_owned();
        let kw = KwargRoleView(plan.reserved);
        let through_arg = if kw.classify(val_const::KW_THROUGH) == KwargRole::Reserved {
            self.0.named_at(val_const::KW_THROUGH)
        } else {
            ArgLookup::Absent
        };
        let outside_arg = if kw.classify(val_const::KW_OUTSIDE) == KwargRole::Reserved {
            self.0.named_at(val_const::KW_OUTSIDE)
        } else {
            ArgLookup::Absent
        };
        let kind_budget = DslByteBudget(rem_after_step.0.saturating_sub(axis_bytes.0));
        let (kinds, kind_bytes) = match kind_arg {
            ArgLookup::Present(idx) => {
                if matches!(self.0.node(idx)?, ArgNode::None) {
                    (Kinds::wildcard(), TickCount(0_usize))
                } else {
                    let parsed = args.parse_kind_selection(idx, kind_budget)?;
                    (parsed.kinds, parsed.payload_bytes)
                }
            }
            ArgLookup::Absent => (Kinds::wildcard(), TickCount(0_usize)),
        };
        let path_budget = DslByteBudget(kind_budget.0.saturating_sub(kind_bytes.0));
        let path =
            PathArgsView(self.0).parse_edge_path_kwargs(through_arg, outside_arg, path_budget)?;
        let pred_budget = DslByteBudget(path_budget.0.saturating_sub(path.payload_bytes().0));
        let preds = PredArgsView(self.0).parse_inline_preds(plan.reserved, pred_budget)?;
        Ok(NavStepArgs {
            axis,
            path,
            key: plan.key,
            kinds,
            kind_bytes,
            preds,
        })
    }
}
