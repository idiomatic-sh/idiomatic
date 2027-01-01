//! Pure borrowed view dispatching globals, attribute lookup, invocation, arithmetic, and query extraction on `RyoData`.

use super::super::super::constants;
use super::super::super::errors::DslError;
use super::super::super::types::{
    DslArithOp, DslArithOutcome, DslAttrLookup, DslByteBudget, DslByteEstimate, DslGlobalEntry,
    DslVarNeed,
};
use super::super::args::view::{ArgsView, RyoExprView};
use super::super::globals::view::GlobalsView;
use super::super::ir_call::types::{
    BranchMethod, CallInput, CallableTarget, GlobMethod, GlobalFn, LangMethod, MethodEntry,
    RyoData, ScalarMethod, SelectMethod, SelectorMethod, StarPropRef,
};
use super::super::ir_handle::types::{QueryHandle, StarBranch, StarSelector};
use super::super::ir_ids::types::StarAttr;
use super::super::ir_ops::types::BinaryExprOp;
use super::super::ir_ops::view::{
    ExprOpsView, FaultView, ModifierPayloadView, NodeVarView, SuppressionView,
};
use super::super::ops_cross::view::OpsCrossView;
use super::super::ops_select::view::OpsSelectView;
use super::super::ops_selector::view::OpsSelectorView;
use super::super::value_tables::constants as val_tables;
use super::super::value_text::constants as val_const;
use super::super::vocab::types::{AttrProp, VocabLookup};
use super::super::vocab::view::VocabView;
use super::types::MethodLookup;
use ryo::query::select::NodeVar;

/// Pure borrowed view resolving a method name against a static `MethodEntry` table.
#[derive(Clone, Copy)]
struct MethodTableView<'a>(StarAttr<'a>);

impl MethodTableView<'_> {
    /// Resolve `self.0` against `table`.
    fn lookup<T>(self, table: &[MethodEntry<T>]) -> MethodLookup<T>
    where
        T: Copy,
    {
        match table.iter().find(|entry| entry.name.0 == self.0.0) {
            Some(entry) => MethodLookup::Found(entry.method),
            None => MethodLookup::Missing,
        }
    }
}

/// Pure borrowed view dispatching all top-level operations on a `RyoData` handle.
#[derive(Clone, Copy)]
pub(crate) struct ValueDispatchView<'a>(pub(crate) &'a RyoData);

impl ValueDispatchView<'_> {
    /// Build the complete table of native DSL globals seeding `select` from `self.0`.
    pub(crate) fn globals(self) -> Vec<DslGlobalEntry> {
        let mut entries =
            Vec::with_capacity(val_tables::GLOBAL_FUNCTIONS.len().saturating_add(1_usize));
        entries.push(DslGlobalEntry {
            name: StarAttr(val_const::GLOBAL_SELECT),
            value: self.0.clone(),
        });
        entries.extend(
            val_tables::GLOBAL_FUNCTIONS
                .iter()
                .map(|&(name, func)| DslGlobalEntry {
                    name: StarAttr(name),
                    value: RyoData::from(CallableTarget::Global(func)),
                }),
        );
        entries
    }

    /// Determine whether invoking `self.0` allocates a fresh `NodeVar`.
    pub(crate) fn var_need(self) -> DslVarNeed {
        let RyoData::Callable(target) = self.0 else {
            return DslVarNeed::Zero;
        };
        match target.as_ref() {
            CallableTarget::Global(GlobalFn::Branch(_)) | CallableTarget::Lang(..) => {
                DslVarNeed::One
            }
            CallableTarget::Select(method) => match method {
                SelectMethod::Lang => DslVarNeed::Zero,
                SelectMethod::Glob
                | SelectMethod::Contents
                | SelectMethod::Line
                | SelectMethod::Ast => DslVarNeed::One,
            },
            CallableTarget::Global(
                GlobalFn::Query
                | GlobalFn::Mod(_)
                | GlobalFn::UnaryScalar(_)
                | GlobalFn::PatternScalar(_)
                | GlobalFn::Scalar(_)
                | GlobalFn::Series(_)
                | GlobalFn::Policy(_),
            )
            | CallableTarget::Cross(..)
            | CallableTarget::ReachableCount(_)
            | CallableTarget::Scalar(..) => DslVarNeed::Zero,
            CallableTarget::Glob(_, method) => match method {
                GlobMethod::Ast | GlobMethod::Contents | GlobMethod::Line => DslVarNeed::One,
                GlobMethod::Has
                | GlobMethod::No
                | GlobMethod::Count
                | GlobMethod::WithFields
                | GlobMethod::Suppress => DslVarNeed::Zero,
            },
            CallableTarget::Selector(_, method) => match method {
                SelectorMethod::Nav(_) => DslVarNeed::One,
                SelectorMethod::Boundary(_)
                | SelectorMethod::Emit(_)
                | SelectorMethod::Has
                | SelectorMethod::No
                | SelectorMethod::Count
                | SelectorMethod::FlowVoid
                | SelectorMethod::WithFields
                | SelectorMethod::Suppress
                | SelectorMethod::Cycles
                | SelectorMethod::Reachable => DslVarNeed::Zero,
            },
            CallableTarget::Branch(_, method) => match method {
                BranchMethod::Nav(_) => DslVarNeed::One,
                BranchMethod::Boundary(_)
                | BranchMethod::First
                | BranchMethod::Last
                | BranchMethod::Has
                | BranchMethod::No
                | BranchMethod::Count => DslVarNeed::Zero,
            },
        }
    }

    /// Return the static human-readable display label for `self.0`.
    pub(crate) const fn display_label(self) -> StarAttr<'static> {
        let label = match self.0 {
            RyoData::Select => val_const::DISP_SELECT,
            RyoData::Lang(_) => val_const::DISP_LANG,
            RyoData::Glob(_) => val_const::DISP_GLOB,
            RyoData::Selector(_) | RyoData::Cross(_) => val_const::DISP_SELECTOR,
            RyoData::Branch(_) => val_const::DISP_BRANCH,
            RyoData::Reachable(_) => val_const::DISP_REACHABLE,
            RyoData::PropRef(..) => val_const::DISP_PROP,
            RyoData::Expr(_) => val_const::DISP_EXPR,
            RyoData::Modifier(..) => val_const::DISP_MODIFIER,
            RyoData::Series(_) => val_const::DISP_SERIES,
            RyoData::Cond(_) => val_const::DISP_COND,
            RyoData::Query(_) => val_const::DISP_QUERY,
            RyoData::Suppress(_) => val_const::DISP_SUPPRESS,
            RyoData::FlowStepOp(_) => val_const::DISP_FLOW_STEP_OP,
            RyoData::FlowSelector(_) => val_const::DISP_FLOW_SELECTOR,
            RyoData::Callable(_) => val_const::DISP_CALLABLE,
        };
        StarAttr(label)
    }

    /// Resolve attribute access on `self.0` without mentioning `Option` or `Arc`.
    pub(crate) fn resolve_attr(self, attr: StarAttr<'_>) -> DslAttrLookup {
        let table = MethodTableView(attr);
        let next_data = match self.0 {
            RyoData::Select => match table.lookup::<SelectMethod>(val_tables::SELECT_METHODS) {
                MethodLookup::Found(method) => RyoData::from(CallableTarget::Select(method)),
                MethodLookup::Missing => return DslAttrLookup::Missing,
            },
            RyoData::Lang(lang) => match table.lookup::<LangMethod>(val_tables::LANG_METHODS) {
                MethodLookup::Found(method) => RyoData::from(CallableTarget::from((lang, method))),
                MethodLookup::Missing => return DslAttrLookup::Missing,
            },
            RyoData::Glob(glob) => match table.lookup::<GlobMethod>(val_tables::GLOB_METHODS) {
                MethodLookup::Found(method) => RyoData::from(CallableTarget::from((glob, method))),
                MethodLookup::Missing => match VocabView(attr).lookup_attr_prop() {
                    VocabLookup::Found(prop) => RyoData::PropRef(Box::new(StarPropRef {
                        var: glob.cursor_var,
                        prop,
                    })),
                    VocabLookup::Unknown => return DslAttrLookup::Missing,
                },
            },
            RyoData::Selector(sel) => {
                match table.lookup::<SelectorMethod>(val_tables::SELECTOR_METHODS) {
                    MethodLookup::Found(method) => {
                        RyoData::from(CallableTarget::from((sel, method)))
                    }
                    MethodLookup::Missing => match VocabView(attr).lookup_attr_prop() {
                        VocabLookup::Found(prop) => RyoData::PropRef(Box::new(StarPropRef {
                            var: sel.cursor_var,
                            prop,
                        })),
                        VocabLookup::Unknown => return DslAttrLookup::Missing,
                    },
                }
            }
            RyoData::Cross(cross) => {
                match table.lookup::<SelectorMethod>(val_tables::SELECTOR_METHODS) {
                    MethodLookup::Found(method) => {
                        RyoData::from(CallableTarget::from((cross, method)))
                    }
                    MethodLookup::Missing => match VocabView(attr).lookup_attr_prop() {
                        VocabLookup::Found(prop) => RyoData::PropRef(Box::new(StarPropRef {
                            var: cross.cursor_var(),
                            prop,
                        })),
                        VocabLookup::Unknown => return DslAttrLookup::Missing,
                    },
                }
            }
            RyoData::Branch(branch) => {
                match table.lookup::<BranchMethod>(val_tables::BRANCH_METHODS) {
                    MethodLookup::Found(method) => {
                        RyoData::from(CallableTarget::from((branch, method)))
                    }
                    MethodLookup::Missing => match VocabView(attr).lookup_attr_prop() {
                        VocabLookup::Found(prop) => RyoData::PropRef(Box::new(StarPropRef {
                            var: branch.as_ref().target.cursor_var,
                            prop,
                        })),
                        VocabLookup::Unknown => return DslAttrLookup::Missing,
                    },
                }
            }
            RyoData::Reachable(reach) => {
                if attr.0 == val_const::KW_COUNT {
                    RyoData::from(CallableTarget::from(reach))
                } else {
                    return DslAttrLookup::Missing;
                }
            }
            RyoData::PropRef(pref) => match pref.prop {
                AttrProp::Fact(prop) => {
                    match table.lookup::<ScalarMethod>(val_tables::SCALAR_METHODS) {
                        MethodLookup::Found(method) => RyoData::from(CallableTarget::from((
                            NodeVarView(pref.var).read_expr(prop),
                            method,
                        ))),
                        MethodLookup::Missing => return DslAttrLookup::Missing,
                    }
                }
                AttrProp::Bound(_) => return DslAttrLookup::Missing,
            },
            RyoData::Expr(val) => match table.lookup::<ScalarMethod>(val_tables::SCALAR_METHODS) {
                MethodLookup::Found(method) => RyoData::from(CallableTarget::from((val, method))),
                MethodLookup::Missing => return DslAttrLookup::Missing,
            },
            RyoData::Modifier(..)
            | RyoData::Series(_)
            | RyoData::Cond(_)
            | RyoData::Query(_)
            | RyoData::Suppress(_)
            | RyoData::FlowStepOp(_)
            | RyoData::FlowSelector(_)
            | RyoData::Callable(_) => return DslAttrLookup::Missing,
        };
        DslAttrLookup::Found(next_data)
    }

    /// Execute `self.0` as a callable target against unpacked `input`, optional `new_var`, and remaining byte cap.
    pub(crate) fn invoke(
        self,
        input: &CallInput<'_>,
        new_var: NodeVar,
        budget: DslByteBudget,
    ) -> Result<RyoData, DslError> {
        let RyoData::Callable(target) = self.0 else {
            return Err(FaultView(StarAttr(constants::ERR_NOT_CALLABLE)).into_error());
        };
        match target.as_ref() {
            CallableTarget::Global(func) => {
                GlobalsView(input).invoke_global(*func, new_var, budget)
            }
            CallableTarget::Select(method) => {
                OpsSelectView(input).invoke_select(*method, new_var, budget)
            }
            CallableTarget::Lang(lang, method) => {
                OpsSelectView(input).invoke_lang(lang, *method, new_var, budget)
            }
            CallableTarget::Glob(glob, method) => {
                OpsSelectView(input).invoke_glob(glob, *method, new_var, budget)
            }
            CallableTarget::Selector(sel, method) => {
                OpsSelectorView(input).invoke_selector(sel, *method, new_var, budget)
            }
            CallableTarget::Cross(cross, method) => {
                OpsCrossView(input).invoke_cross(cross, *method, budget)
            }
            CallableTarget::Branch(branch, method) => {
                OpsSelectorView(input).invoke_branch(branch.as_ref(), *method, new_var, budget)
            }
            CallableTarget::ReachableCount(reach) => {
                OpsCrossView(input).invoke_reachable_count(reach, budget)
            }
            CallableTarget::Scalar(lhs, method) => {
                OpsSelectView(input).invoke_scalar(lhs, *method, budget)
            }
        }
    }

    /// Evaluate binary arithmetic (`+`, reverse `+`, `-`) on a `PropRef` or `Expr` payload within `budget`.
    pub(crate) fn eval_arith(
        self,
        op: DslArithOp,
        operand: &CallInput<'_>,
        budget: DslByteBudget,
    ) -> Result<DslArithOutcome, DslError> {
        if !matches!(self.0, RyoData::PropRef(..) | RyoData::Expr(_)) {
            return Ok(DslArithOutcome::NotScalar);
        }
        let self_expr = RyoExprView(self.0).to_expr_val(budget)?;
        let Some(&other_idx) = operand.pos.first() else {
            return Err(FaultView(StarAttr(val_const::ERR_MISSING_ARITH_OPERAND)).into_error());
        };
        let rem = DslByteBudget(budget.0.saturating_sub(self_expr.payload_bytes.0));
        let other_expr = ArgsView(operand).unpack_expr_val(other_idx, rem)?;
        let ops = ExprOpsView(budget);
        let built = match op {
            DslArithOp::Add => ops.combine_binary(self_expr, other_expr, BinaryExprOp::Add)?,
            DslArithOp::RAdd => ops.combine_binary(other_expr, self_expr, BinaryExprOp::Add)?,
            DslArithOp::Sub => ops.combine_binary(self_expr, other_expr, BinaryExprOp::Subtract)?,
        };
        Ok(DslArithOutcome::Applied(RyoData::from(built)))
    }

    /// Extract a shared [`QueryHandle`] from an exported `RyoData::Query`.
    pub(crate) fn extract_query_handle(self) -> Result<QueryHandle, DslError> {
        match self.0 {
            RyoData::Query(query) => Ok(query.clone()),
            RyoData::Select
            | RyoData::Lang(_)
            | RyoData::Glob(_)
            | RyoData::Selector(_)
            | RyoData::Cross(_)
            | RyoData::Branch(_)
            | RyoData::Reachable(_)
            | RyoData::PropRef(..)
            | RyoData::Expr(_)
            | RyoData::Modifier(..)
            | RyoData::Series(_)
            | RyoData::Cond(_)
            | RyoData::Suppress(_)
            | RyoData::FlowStepOp(_)
            | RyoData::FlowSelector(_)
            | RyoData::Callable(_) => {
                Err(FaultView(StarAttr(constants::ERR_EXPECTED_QUERY_VALUE)).into_error())
            }
        }
    }

    /// Estimate the newly allocated or cloned native Rust byte footprint of `self.0`.
    pub(crate) fn estimate_bytes(self) -> DslByteEstimate {
        let bytes = match self.0 {
            RyoData::Selector(sel) => sel
                .step_bytes
                .0
                .saturating_add(size_of::<StarSelector>())
                .saturating_add(2_usize.saturating_mul(size_of::<usize>())),
            RyoData::Glob(glob) => glob.payload_bytes.0.max(
                glob.field_count
                    .0
                    .saturating_add(1_usize)
                    .saturating_mul(128_usize),
            ),
            RyoData::Cross(cross) => {
                let fp = cross.footprint();
                fp.bytes.0.max(
                    fp.fields
                        .0
                        .saturating_add(4_usize)
                        .saturating_mul(128_usize),
                )
            }
            RyoData::Branch(branch) => branch
                .as_ref()
                .target
                .step_bytes
                .0
                .saturating_add(size_of::<StarBranch>())
                .saturating_add(2_usize.saturating_mul(size_of::<usize>())),
            RyoData::Lang(lang) => lang.payload_bytes.0,
            RyoData::Modifier(_, payload) => {
                ModifierPayloadView(payload.as_ref()).payload_bytes().0
            }
            RyoData::Suppress(spec) => SuppressionView(spec.as_ref()).payload_bytes().0,
            RyoData::Expr(expr) => expr
                .payload_bytes
                .0
                .max(expr.nodes.0.saturating_mul(64_usize)),
            RyoData::Series(series) => series
                .payload_bytes
                .0
                .max(series.nodes.0.saturating_mul(64_usize)),
            RyoData::Query(query) => query.estimated_bytes.0,
            RyoData::Reachable(reach) => reach.footprint.bytes.0,
            RyoData::Cond(cond) => cond.payload_bytes.0.max(128_usize),
            RyoData::FlowSelector(sel) => sel.payload_bytes.0.max(64_usize),
            RyoData::Select
            | RyoData::PropRef(..)
            | RyoData::FlowStepOp(_)
            | RyoData::Callable(_) => 64_usize,
        };
        DslByteEstimate(bytes)
    }
}
