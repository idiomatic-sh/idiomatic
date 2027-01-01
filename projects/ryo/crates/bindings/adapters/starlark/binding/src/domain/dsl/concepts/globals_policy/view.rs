//! Pure borrowed view executing CFG path queries, witness dedup, and suppression policy globals.

use super::super::super::constants;
use super::super::super::errors::DslError;
use super::super::super::types::DslByteBudget;
use super::super::args::view::ArgsView;
use super::super::ir_call::types::{ArgLookup, ArgNode, CallInput, PolicyGlobal, RyoData};
use super::super::ir_expr::types::{BudgetedFlow, ExprVal};
use super::super::ir_handle::types::{
    SelectorStep, StarBranchKey, StarFlowSelector, StarFlowStepOp, StarGlob, StarSelector,
    StarSuppressScope, StarSuppression, StepHandle,
};
use super::super::ir_ids::types::{ArgIndex, StarAttr, StarText, TickCount};
use super::super::ir_ops::view::FaultView;
use super::super::value_text::constants as val_const;
use super::super::vocab::types::StarFlowOccurrence;
use super::super::vocab::view::VocabView;
use ryo::query::select::{Expr, Flow, FlowStep, SyntaxProperty};

/// Pure borrowed view executing CFG, witness dedup, and suppression policy globals from `CallInput`.
#[derive(Clone, Copy)]
pub(crate) struct GlobalsPolicyView<'a>(pub(crate) &'a CallInput<'a>);

impl GlobalsPolicyView<'_> {
    /// Build `flow_selector(kinds, operators = None, selection = None)` within `budget`.
    fn invoke_flow_selector(self, budget: DslByteBudget) -> Result<RyoData, DslError> {
        let args = ArgsView(self.0);
        args.check_max_pos(ArgIndex(3_usize), val_const::CTX_FLOW_SELECTOR)?;
        args.reject_unknown_kwargs(
            &[
                val_const::KW_KINDS,
                val_const::KW_OPERATORS,
                val_const::KW_SELECTION,
            ],
            val_const::CTX_FLOW_SELECTOR,
        )?;
        let kinds_idx = args.require_arg(
            ArgIndex(0_usize),
            val_const::KW_KINDS,
            val_const::CTX_FLOW_SELECTOR,
        )?;
        let kinds = args.unpack_str_or_list(kinds_idx, val_const::CTX_FLOW_SELECTOR, budget)?;
        let mut payload_bytes = kinds.iter().fold(64_usize, |acc, item| {
            acc.saturating_add(item.0.len()).saturating_add(24_usize)
        });
        if payload_bytes > budget.0 {
            return Err(FaultView(StarAttr(constants::ERR_NATIVE_BUDGET)).into_error());
        }
        let mut step = FlowStep::kinds(kinds.iter().map(AsRef::as_ref));
        if let ArgLookup::Present(ops_idx) = args.get_arg(
            ArgIndex(1_usize),
            val_const::KW_OPERATORS,
            val_const::CTX_FLOW_SELECTOR,
        )? {
            match self.0.node(ops_idx)? {
                ArgNode::None => {}
                ArgNode::List(items) => {
                    payload_bytes =
                        payload_bytes.saturating_add(items.len().saturating_mul(24_usize));
                    if payload_bytes > budget.0 {
                        return Err(FaultView(StarAttr(constants::ERR_NATIVE_BUDGET)).into_error());
                    }
                    for &child in items {
                        let RyoData::FlowStepOp(op) =
                            args.unpack_ryo(child, val_const::KW_OPERATORS)?
                        else {
                            return Err(
                                FaultView(StarAttr(val_const::ERR_FLOW_SEL_OPS_ITEM)).into_error()
                            );
                        };
                        step = step.with_op(op.step_index.0, op.operator);
                    }
                }
                ArgNode::BoolTrue
                | ArgNode::BoolFalse
                | ArgNode::Int(_)
                | ArgNode::Text(_)
                | ArgNode::Tuple(_)
                | ArgNode::Dict(_)
                | ArgNode::Ryo(_) => {
                    return Err(FaultView(StarAttr(val_const::ERR_FLOW_SEL_OPS_LIST)).into_error());
                }
            }
        }
        if let ArgLookup::Present(sel_idx) = args.get_arg(
            ArgIndex(2_usize),
            val_const::KW_SELECTION,
            val_const::CTX_FLOW_SELECTOR,
        )? {
            match self.0.node(sel_idx)? {
                ArgNode::None => {}
                ArgNode::Text(text) if text.as_ref() == val_const::KW_ALL => {}
                ArgNode::Int(_) => {
                    let at_idx = args.unpack_repeat_count(sel_idx, val_const::KW_SELECTION)?;
                    step = step.at(at_idx.0);
                }
                ArgNode::Text(_)
                | ArgNode::BoolTrue
                | ArgNode::BoolFalse
                | ArgNode::List(_)
                | ArgNode::Tuple(_)
                | ArgNode::Dict(_)
                | ArgNode::Ryo(_) => {
                    return Err(FaultView(StarAttr(val_const::CTX_FLOW_SEL_MODE))
                        .with_detail(StarAttr(val_const::ERR_FLOW_SEL_MODE_VAL)));
                }
            }
        }
        Ok(RyoData::from(StarFlowSelector {
            step,
            payload_bytes: TickCount(payload_bytes),
        }))
    }

    /// Build `path_count(test, selectors)` within `budget` before cloning any `FlowStep`.
    fn invoke_path_count(self, budget: DslByteBudget) -> Result<RyoData, DslError> {
        let args = ArgsView(self.0);
        args.check_max_pos(ArgIndex(2_usize), val_const::CTX_PATH_COUNT)?;
        args.reject_unknown_kwargs(
            &[val_const::KW_TEST, val_const::KW_SELECTORS],
            val_const::CTX_PATH_COUNT,
        )?;
        let test_idx = args.require_arg(
            ArgIndex(0_usize),
            val_const::KW_TEST,
            val_const::CTX_PATH_COUNT,
        )?;
        let sels_idx = args.require_arg(
            ArgIndex(1_usize),
            val_const::KW_SELECTORS,
            val_const::CTX_PATH_COUNT,
        )?;
        let test = VocabView(args.unpack_str(test_idx, val_const::CTX_PATH_COUNT)?)
            .parse_flow_occurrence()?;
        let ArgNode::List(items) = self.0.node(sels_idx)? else {
            return Err(FaultView(StarAttr(val_const::ERR_PATH_COUNT_LIST)).into_error());
        };
        if items.is_empty() {
            return Err(FaultView(StarAttr(val_const::ERR_PATH_COUNT_NON_EMPTY)).into_error());
        }
        let mut total_bytes = 128_usize;
        for &child in items {
            let RyoData::FlowSelector(sel) = args.unpack_ryo(child, val_const::CTX_PATH_COUNT)?
            else {
                return Err(FaultView(StarAttr(val_const::ERR_PATH_COUNT_ITEM)).into_error());
            };
            total_bytes = total_bytes.saturating_add(sel.payload_bytes.0);
            if total_bytes.saturating_mul(2_usize) > budget.0 {
                return Err(FaultView(StarAttr(constants::ERR_NATIVE_BUDGET)).into_error());
            }
        }
        let selectors = items
            .iter()
            .map(
                |&child| match args.unpack_ryo(child, val_const::CTX_PATH_COUNT)? {
                    RyoData::FlowSelector(sel) => Ok(sel.step.clone()),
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
                    | RyoData::Query(_)
                    | RyoData::Suppress(_)
                    | RyoData::FlowStepOp(_)
                    | RyoData::Callable(_) => {
                        Err(FaultView(StarAttr(val_const::ERR_PATH_COUNT_ITEM)).into_error())
                    }
                },
            )
            .collect::<Result<Vec<FlowStep>, DslError>>()?;
        let flow = match test {
            StarFlowOccurrence::Missing => Flow::missing(selectors),
            StarFlowOccurrence::Repeated => Flow::repeated(selectors),
            StarFlowOccurrence::Present => Flow::present(selectors),
            StarFlowOccurrence::Absent => Flow::absent(selectors),
        };
        Ok(RyoData::from(ExprVal::from(BudgetedFlow {
            flow,
            payload_bytes: TickCount(total_bytes.saturating_mul(2_usize)),
        })))
    }

    /// Build `suppress_scoped(arg, scope = None)` within `budget`.
    fn invoke_suppress_scoped(self, budget: DslByteBudget) -> Result<RyoData, DslError> {
        let args = ArgsView(self.0);
        args.check_max_pos(ArgIndex(2_usize), val_const::CTX_SUPPRESS_SCOPED)?;
        args.reject_unknown_kwargs(
            &[val_const::KW_ARG, val_const::KW_SCOPE],
            val_const::CTX_SUPPRESS_SCOPED,
        )?;
        let arg_idx = args.require_arg(
            ArgIndex(0_usize),
            val_const::KW_ARG,
            val_const::CTX_SUPPRESS_SCOPED,
        )?;
        let arg_str = args.unpack_str(arg_idx, val_const::CTX_SUPPRESS_SCOPED)?.0;
        if arg_str.len().saturating_add(64_usize) > budget.0 {
            return Err(FaultView(StarAttr(constants::ERR_NATIVE_BUDGET)).into_error());
        }
        let argument = StarText(Box::from(arg_str));
        let scope = match args.get_arg(
            ArgIndex(1_usize),
            val_const::KW_SCOPE,
            val_const::CTX_SUPPRESS_SCOPED,
        )? {
            ArgLookup::Absent => StarSuppressScope::Finding,
            ArgLookup::Present(scope_idx) => match self.0.node(scope_idx)? {
                ArgNode::None => StarSuppressScope::Finding,
                ArgNode::Text(text) if text.as_ref() == val_const::KW_FINDING => {
                    StarSuppressScope::Finding
                }
                ArgNode::Ryo(_) => {
                    let var = args.unpack_var_id(scope_idx, val_const::CTX_SUPPRESS_SCOPED)?;
                    StarSuppressScope::Binding(var)
                }
                ArgNode::Text(_)
                | ArgNode::BoolTrue
                | ArgNode::BoolFalse
                | ArgNode::Int(_)
                | ArgNode::List(_)
                | ArgNode::Tuple(_)
                | ArgNode::Dict(_) => {
                    return Err(FaultView(StarAttr(val_const::CTX_SUPPRESS_SCOPE))
                        .with_detail(StarAttr(val_const::ERR_SUPPRESS_SCOPE_VAL)));
                }
            },
        };
        Ok(RyoData::from(StarSuppression::Scoped { argument, scope }))
    }

    /// Build `suppress_comments(rules, directive, entry)` or `audit_comments(...)` within `budget`.
    fn invoke_comment_suppression(
        self,
        op: PolicyGlobal,
        budget: DslByteBudget,
    ) -> Result<RyoData, DslError> {
        let args = ArgsView(self.0);
        let label = match op {
            PolicyGlobal::AuditComments => val_const::CTX_AUDIT_COMMENTS,
            PolicyGlobal::SuppressComments
            | PolicyGlobal::SuppressScoped
            | PolicyGlobal::FlowVoid
            | PolicyGlobal::PathBefore
            | PolicyGlobal::FlowStepOp
            | PolicyGlobal::FlowSelector
            | PolicyGlobal::PathCount
            | PolicyGlobal::Keyed
            | PolicyGlobal::KeyBy => val_const::CTX_SUPPRESS_COMMENTS,
        };
        args.check_max_pos(ArgIndex(3_usize), label)?;
        args.reject_unknown_kwargs(
            &[
                val_const::KW_RULES,
                val_const::KW_DIRECTIVE,
                val_const::KW_ENTRY,
            ],
            label,
        )?;
        let rules_idx = args.require_arg(ArgIndex(0_usize), val_const::KW_RULES, label)?;
        let dir_idx = args.require_arg(ArgIndex(1_usize), val_const::KW_DIRECTIVE, label)?;
        let ent_idx = args.require_arg(ArgIndex(2_usize), val_const::KW_ENTRY, label)?;
        let directive_str = args.unpack_str(dir_idx, label)?.0;
        let entry_str = args.unpack_str(ent_idx, label)?.0;
        let fixed_bytes = directive_str
            .len()
            .saturating_add(entry_str.len())
            .saturating_add(64_usize);
        if fixed_bytes > budget.0 {
            return Err(FaultView(StarAttr(constants::ERR_NATIVE_BUDGET)).into_error());
        }
        let rules_cap = DslByteBudget(budget.0.saturating_sub(fixed_bytes));
        let rules = args.unpack_str_or_list(rules_idx, label, rules_cap)?;
        let total_bytes = rules.iter().fold(fixed_bytes, |acc, item| {
            acc.saturating_add(item.0.len()).saturating_add(24_usize)
        });
        if total_bytes > budget.0 {
            return Err(FaultView(StarAttr(constants::ERR_NATIVE_BUDGET)).into_error());
        }
        let directive = StarText(Box::from(directive_str));
        let entry = StarText(Box::from(entry_str));
        let policy = match op {
            PolicyGlobal::AuditComments => StarSuppression::AuditComments {
                rules,
                directive,
                entry,
            },
            PolicyGlobal::SuppressComments
            | PolicyGlobal::SuppressScoped
            | PolicyGlobal::FlowVoid
            | PolicyGlobal::PathBefore
            | PolicyGlobal::FlowStepOp
            | PolicyGlobal::FlowSelector
            | PolicyGlobal::PathCount
            | PolicyGlobal::Keyed
            | PolicyGlobal::KeyBy => StarSuppression::Comments {
                rules,
                directive,
                entry,
            },
        };
        Ok(RyoData::from(policy))
    }

    /// Build `flow_void(var = None)`.
    fn invoke_flow_void(self) -> Result<RyoData, DslError> {
        let args = ArgsView(self.0);
        args.check_max_pos(ArgIndex(1_usize), val_const::CTX_FLOW_VOID)?;
        args.reject_unknown_kwargs(&[val_const::KW_VAR], val_const::CTX_FLOW_VOID)?;
        match args.get_arg(
            ArgIndex(0_usize),
            val_const::KW_VAR,
            val_const::CTX_FLOW_VOID,
        )? {
            ArgLookup::Absent => Ok(RyoData::from(ExprVal::from(Flow::void()))),
            ArgLookup::Present(idx) => {
                if matches!(self.0.node(idx)?, ArgNode::None) {
                    return Ok(RyoData::from(ExprVal::from(Flow::void())));
                }
                let var = args.unpack_var_id(idx, val_const::CTX_FLOW_VOID)?;
                Ok(RyoData::from(
                    Expr::fact(var, SyntaxProperty::FlowPath).eq(Expr::flow(Flow::void())),
                ))
            }
        }
    }

    /// Build `path_before(targets, child, parent)` within `budget`.
    fn invoke_path_before(self, budget: DslByteBudget) -> Result<RyoData, DslError> {
        let args = ArgsView(self.0);
        args.check_max_pos(ArgIndex(3_usize), val_const::CTX_PATH_BEFORE)?;
        args.reject_unknown_kwargs(
            &[
                val_const::KW_TARGETS,
                val_const::KW_CHILD,
                val_const::KW_PARENT,
            ],
            val_const::CTX_PATH_BEFORE,
        )?;
        let targets_idx = args.require_arg(
            ArgIndex(0_usize),
            val_const::KW_TARGETS,
            val_const::CTX_PATH_BEFORE,
        )?;
        let child_idx = args.require_arg(
            ArgIndex(1_usize),
            val_const::KW_CHILD,
            val_const::CTX_PATH_BEFORE,
        )?;
        let parent_idx = args.require_arg(
            ArgIndex(2_usize),
            val_const::KW_PARENT,
            val_const::CTX_PATH_BEFORE,
        )?;
        let child = args.unpack_str(child_idx, val_const::CTX_PATH_BEFORE)?.0;
        let parent = args.unpack_str(parent_idx, val_const::CTX_PATH_BEFORE)?.0;
        let fixed_bytes = 128_usize
            .saturating_add(child.len())
            .saturating_add(parent.len());
        if fixed_bytes.saturating_mul(2_usize) > budget.0 {
            return Err(FaultView(StarAttr(constants::ERR_NATIVE_BUDGET)).into_error());
        }
        let targets_cap = DslByteBudget((budget.0 / 2_usize).saturating_sub(fixed_bytes));
        let targets =
            args.unpack_str_or_list(targets_idx, val_const::CTX_PATH_BEFORE, targets_cap)?;
        let target_bytes = targets.iter().fold(fixed_bytes, |acc, item| {
            acc.saturating_add(item.0.len()).saturating_add(24_usize)
        });
        let total_bytes = target_bytes.saturating_mul(2_usize);
        if total_bytes > budget.0 {
            return Err(FaultView(StarAttr(constants::ERR_NATIVE_BUDGET)).into_error());
        }
        Ok(RyoData::from(ExprVal::from(BudgetedFlow {
            flow: Flow::before(targets.iter().map(AsRef::as_ref), child, parent),
            payload_bytes: TickCount(total_bytes),
        })))
    }

    /// Build `flow_step_op(step_index, operator)`.
    fn invoke_flow_step_op(self) -> Result<RyoData, DslError> {
        let args = ArgsView(self.0);
        args.check_max_pos(ArgIndex(2_usize), val_const::CTX_FLOW_STEP_OP)?;
        args.reject_unknown_kwargs(
            &[val_const::KW_STEP_INDEX, val_const::KW_OPERATOR],
            val_const::CTX_FLOW_STEP_OP,
        )?;
        let idx_arg = args.require_arg(
            ArgIndex(0_usize),
            val_const::KW_STEP_INDEX,
            val_const::CTX_FLOW_STEP_OP,
        )?;
        let op_arg = args.require_arg(
            ArgIndex(1_usize),
            val_const::KW_OPERATOR,
            val_const::CTX_FLOW_STEP_OP,
        )?;
        let step_index = args.unpack_repeat_count(idx_arg, val_const::CTX_FLOW_STEP_OP)?;
        let operator = VocabView(args.unpack_str(op_arg, val_const::CTX_FLOW_STEP_OP)?)
            .parse_flow_operator()?;
        Ok(RyoData::FlowStepOp(StarFlowStepOp {
            step_index,
            operator,
        }))
    }

    /// Build `keyed(selector, key)` within `budget`.
    fn invoke_keyed(self, budget: DslByteBudget) -> Result<RyoData, DslError> {
        let args = ArgsView(self.0);
        args.check_max_pos(ArgIndex(2_usize), val_const::CTX_KEYED)?;
        args.reject_unknown_kwargs(
            &[val_const::KW_SELECTOR, val_const::KW_KEY],
            val_const::CTX_KEYED,
        )?;
        let sel_idx = args.require_arg(
            ArgIndex(0_usize),
            val_const::KW_SELECTOR,
            val_const::CTX_KEYED,
        )?;
        let key_idx =
            args.require_arg(ArgIndex(1_usize), val_const::KW_KEY, val_const::CTX_KEYED)?;
        let target_is_glob = matches!(self.0.node(sel_idx)?, ArgNode::Ryo(RyoData::Glob(_)));
        let required_steps = if target_is_glob {
            constants::STEP_HANDLE_BYTES
                .saturating_mul(2_usize)
                .saturating_add(size_of::<StarGlob>())
        } else {
            constants::STEP_HANDLE_BYTES
        };
        let selector_arc =
            size_of::<StarSelector>().saturating_add(2_usize.saturating_mul(size_of::<usize>()));
        if required_steps.saturating_add(selector_arc) > budget.0 {
            return Err(FaultView(StarAttr(constants::ERR_NATIVE_BUDGET)).into_error());
        }
        let sel_budget = DslByteBudget(
            budget
                .0
                .saturating_sub(constants::STEP_HANDLE_BYTES)
                .saturating_sub(selector_arc),
        );
        let mut sel = match args.unpack_single_selector(sel_idx, val_const::CTX_KEYED, sel_budget) {
            Ok(single) => single,
            Err(err) => {
                if matches!(
                    &err,
                    DslError::Fault(msg) if msg.0.as_ref() == constants::ERR_NATIVE_BUDGET
                ) {
                    return Err(err);
                }
                drop(err);
                return Err(FaultView(StarAttr(val_const::ERR_KEYED_SINGLE)).into_error());
            }
        };
        let key = args.unpack_var_id(key_idx, val_const::CTX_KEYED)?;
        sel.step = StepHandle::from(SelectorStep::Keyed {
            prev: sel.step.clone(),
            primary: sel.primary_var,
            key,
        });
        sel.payload_bytes = TickCount(
            sel.payload_bytes
                .0
                .saturating_add(constants::STEP_HANDLE_BYTES),
        );
        sel.step_bytes = TickCount(required_steps);
        Ok(RyoData::from(sel))
    }

    /// Build `key_by(branch, owner, prop)` within `budget`.
    fn invoke_key_by(self, budget: DslByteBudget) -> Result<RyoData, DslError> {
        if 128_usize > budget.0 {
            return Err(FaultView(StarAttr(constants::ERR_NATIVE_BUDGET)).into_error());
        }
        let args = ArgsView(self.0);
        args.check_max_pos(ArgIndex(3_usize), val_const::CTX_KEY_BY)?;
        args.reject_unknown_kwargs(
            &[
                val_const::KW_BRANCH,
                val_const::KW_OWNER,
                val_const::KW_PROP,
            ],
            val_const::CTX_KEY_BY,
        )?;
        let branch_idx = args.require_arg(
            ArgIndex(0_usize),
            val_const::KW_BRANCH,
            val_const::CTX_KEY_BY,
        )?;
        let owner_idx = args.require_arg(
            ArgIndex(1_usize),
            val_const::KW_OWNER,
            val_const::CTX_KEY_BY,
        )?;
        let prop_idx =
            args.require_arg(ArgIndex(2_usize), val_const::KW_PROP, val_const::CTX_KEY_BY)?;
        let mut branch = args
            .unpack_branch(branch_idx, val_const::CTX_KEY_BY)?
            .clone();
        let owner = args.unpack_var_id(owner_idx, val_const::CTX_KEY_BY)?;
        let property =
            VocabView(args.unpack_str(prop_idx, val_const::CTX_KEY_BY)?).parse_fact_property()?;
        branch.root_key = StarBranchKey::Explicit {
            owner,
            sibling: branch.root_var,
            property,
        };
        branch.target.step_bytes = TickCount(128_usize);
        Ok(RyoData::from(branch))
    }

    /// Build CFG, witness dedup, and suppression policy helpers within `budget`.
    pub(crate) fn invoke_cfg_and_policy(
        self,
        op: PolicyGlobal,
        budget: DslByteBudget,
    ) -> Result<RyoData, DslError> {
        match op {
            PolicyGlobal::FlowSelector => self.invoke_flow_selector(budget),
            PolicyGlobal::PathCount => self.invoke_path_count(budget),
            PolicyGlobal::SuppressScoped => self.invoke_suppress_scoped(budget),
            PolicyGlobal::SuppressComments | PolicyGlobal::AuditComments => {
                self.invoke_comment_suppression(op, budget)
            }
            PolicyGlobal::FlowVoid => self.invoke_flow_void(),
            PolicyGlobal::PathBefore => self.invoke_path_before(budget),
            PolicyGlobal::FlowStepOp => self.invoke_flow_step_op(),
            PolicyGlobal::Keyed => self.invoke_keyed(budget),
            PolicyGlobal::KeyBy => self.invoke_key_by(budget),
        }
    }
}
