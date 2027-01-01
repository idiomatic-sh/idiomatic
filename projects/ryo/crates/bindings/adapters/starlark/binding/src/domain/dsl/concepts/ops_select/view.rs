//! Pure borrowed view executing `select`, `LanguageScope`, `GlobScope`, and scalar predicate methods.

use super::super::super::constants;
use super::super::super::errors::DslError;
use super::super::super::types::DslByteBudget;
use super::super::args::types::ReservedKwargs;
use super::super::args::view::ArgsView;
use super::super::glob_args::types::{GlobBuildState, GlobVecLen};
use super::super::glob_args::view::GlobOptionView;
use super::super::ir_call::types::{
    ArgIdx, ArgNode, CallInput, GlobMethod, LangMethod, RyoData, ScalarMethod, SelectMethod,
};
use super::super::ir_expr::types::ExprVal;
use super::super::ir_handle::types::{
    AppliedPred, DirFilterCompat, GlobScopeHandle, SelectorSeed, SelectorStep, StarGlob, StarLang,
    StarSelector, StarStage, StepHandle,
};
use super::super::ir_ids::types::{ArgIndex, StarAttr, TickCount};
use super::super::ir_ops::types::LowerLimitKind;
use super::super::ir_ops::view::{BudgetView, FaultView, SuppressionView};
use super::super::ops_cross::types::{CountMode, CrossLeftSource, CrossMatchKind, HasNoMode};
use super::super::ops_cross::view::OpsCrossView;
use super::super::path_args::view::PathArgsView;
use super::super::pred_apply::view::{PredApplyView, PredBytesView};
use super::super::pred_args::types::{AffixPredKind, PatternPredKind};
use super::super::pred_args::view::{PredArgsView, PredPreflightView};
use super::super::value_text::constants as val_const;
use super::types::{GlobChainPromotion, GlobOrigin, ParsedAstArgs, ParsedGlobArgs, ParsedLineArgs};
use ryo::query::select::{NodeVar, Selector};

/// Pure `Copy` view wrapping a freshly seeded [`SelectorSeed`] into a compact `StarSelector`.
#[derive(Clone, Copy)]
struct SeedStageView(StarStage);

impl SeedStageView {
    /// Deduct `STEP_HANDLE_BYTES` from `budget` before preflighting a seeded selector call.
    fn reserve_step(self, budget: DslByteBudget) -> Result<DslByteBudget, DslError> {
        let step = match self.0 {
            StarStage::FileGlob | StarStage::DirGlob => 128_usize,
            StarStage::Contents | StarStage::Line | StarStage::Ast => constants::STEP_HANDLE_BYTES,
        };
        if step > budget.0 {
            return Err(FaultView(StarAttr(constants::ERR_NATIVE_BUDGET)).into_error());
        }
        Ok(DslByteBudget(budget.0.saturating_sub(step)))
    }

    /// Wrap a freshly seeded [`SelectorSeed`] into an O(1)-clone `StarSelector` enforcing `MAX_LOWER_CONDS` and `budget`.
    fn seed(
        self,
        seed: SelectorSeed,
        var: NodeVar,
        pred_bytes: TickCount,
        budget: DslByteBudget,
    ) -> Result<StarSelector, DslError> {
        let bytes = TickCount(pred_bytes.0.saturating_add(constants::STEP_HANDLE_BYTES));
        if bytes.0 > budget.0 {
            return Err(FaultView(StarAttr(constants::ERR_NATIVE_BUDGET)).into_error());
        }
        let raw_conds = match &seed {
            SelectorSeed::Ast { preds, .. }
            | SelectorSeed::Line { preds, .. }
            | SelectorSeed::Contents { preds, .. }
            | SelectorSeed::LangAst { preds, .. }
            | SelectorSeed::LangLine { preds, .. }
            | SelectorSeed::LangContents { preds, .. }
            | SelectorSeed::GlobAst { preds, .. }
            | SelectorSeed::GlobLine { preds, .. }
            | SelectorSeed::GlobContents { preds, .. } => PredBytesView(preds).cond_count(),
            SelectorSeed::Glob(_) => TickCount(0_usize),
        };
        let cond_count =
            BudgetView(TickCount(0_usize)).add_within_limit(raw_conds, LowerLimitKind::Conds)?;
        Ok(StarSelector {
            step: StepHandle::from(SelectorStep::Seed(seed)),
            stage: self.0,
            cursor_var: var,
            primary_var: var,
            node_count: TickCount(1_usize),
            cond_count,
            field_count: TickCount(0_usize),
            payload_bytes: bytes,
            step_bytes: bytes,
        })
    }
}

/// Pure borrowed view executing two-phase preflight + parsing for `line(...)` and `ast(...)` starter/chain calls.
#[derive(Clone, Copy)]
struct SelectChainArgsView<'a>(&'a CallInput<'a>);

impl SelectChainArgsView<'_> {
    /// Parse `line(outside = None, inside = None, **preds)` via strict two-phase preflight within `budget`.
    fn parse_line_args(
        self,
        ctx: StarAttr<'_>,
        budget: DslByteBudget,
    ) -> Result<ParsedLineArgs, DslError> {
        let args = ArgsView(self.0);
        args.check_max_pos(ArgIndex(2_usize), ctx)?;
        let outside = args.get_arg(ArgIndex(0_usize), val_const::KW_OUTSIDE, ctx)?;
        let inside = args.get_arg(ArgIndex(1_usize), val_const::KW_INSIDE, ctx)?;
        let path_view = PathArgsView(self.0);
        let scope_est = path_view.estimate_line_scope_bytes(outside, inside, budget)?;
        let pred_cap = DslByteBudget(budget.0.saturating_sub(scope_est.0));
        let pre = PredPreflightView(self.0).preflight_inline_preds(
            StarStage::Line,
            ReservedKwargs::LineScope,
            TickCount(0_usize),
            pred_cap,
        )?;
        if scope_est.0.saturating_add(pre.bytes.0) > budget.0 {
            return Err(FaultView(StarAttr(constants::ERR_NATIVE_BUDGET)).into_error());
        }
        let scope = path_view.parse_line_scope(outside, inside, budget)?;
        let rem = DslByteBudget(budget.0.saturating_sub(scope.payload_bytes().0));
        let preds = PredArgsView(self.0).parse_inline_preds(ReservedKwargs::LineScope, rem)?;
        Ok(ParsedLineArgs { scope, preds })
    }

    /// Parse `ast(kind, **preds)` via strict two-phase preflight within `budget`.
    fn parse_ast_args(
        self,
        ctx: StarAttr<'_>,
        budget: DslByteBudget,
    ) -> Result<ParsedAstArgs, DslError> {
        let args = ArgsView(self.0);
        args.check_max_pos(ArgIndex(1_usize), ctx)?;
        let kind_idx = args.require_arg(ArgIndex(0_usize), val_const::KW_KIND, ctx)?;
        let kind_est = PathArgsView(self.0).estimate_kind_selection_bytes(kind_idx, budget)?;
        let pred_cap = DslByteBudget(budget.0.saturating_sub(kind_est.0));
        let pre = PredPreflightView(self.0).preflight_inline_preds(
            StarStage::Ast,
            ReservedKwargs::Kind,
            TickCount(0_usize),
            pred_cap,
        )?;
        if kind_est.0.saturating_add(pre.bytes.0) > budget.0 {
            return Err(FaultView(StarAttr(constants::ERR_NATIVE_BUDGET)).into_error());
        }
        let parsed_kinds = args.parse_kind_selection(kind_idx, budget)?;
        let rem = DslByteBudget(budget.0.saturating_sub(parsed_kinds.payload_bytes.0));
        let preds = PredArgsView(self.0).parse_inline_preds(ReservedKwargs::Kind, rem)?;
        Ok(ParsedAstArgs {
            kinds: parsed_kinds.kinds,
            kind_bytes: parsed_kinds.payload_bytes,
            preds,
        })
    }
}

/// Pure borrowed view executing `select`, `LanguageScope`, `GlobScope`, and scalar predicates.
#[derive(Clone, Copy)]
pub(crate) struct OpsSelectView<'a>(pub(crate) &'a CallInput<'a>);

impl OpsSelectView<'_> {
    /// Parse and stream `select.glob(pattern, **opts)` or `lang.glob(pattern, **opts)` straight onto `GlobScope` within `budget`.
    fn parse_glob_args(
        self,
        origin: GlobOrigin<'_>,
        budget: DslByteBudget,
    ) -> Result<ParsedGlobArgs, DslError> {
        let args = ArgsView(self.0);
        args.check_max_pos(ArgIndex(1_usize), val_const::CTX_SELECT_GLOB)?;
        let pat_idx = args.require_arg(
            ArgIndex(0_usize),
            val_const::KW_PATTERN,
            val_const::CTX_SELECT_GLOB,
        )?;
        let pat_est = args.estimate_arg_bytes(pat_idx, budget)?;
        let (first_pat, extra_indices, dir_count, pat_count, pat_bytes) =
            if let ArgNode::Text(pat) = self.0.node(pat_idx)? {
                let text = pat.as_ref();
                let bytes = text.len().saturating_add(128_usize).max(pat_est.0);
                (
                    text,
                    &[][..],
                    usize::from(text.ends_with('/')),
                    1_usize,
                    bytes,
                )
            } else if let ArgNode::List(items) | ArgNode::Tuple(items) = self.0.node(pat_idx)? {
                let Some((&first_idx, rest)) = items.split_first() else {
                    return Err(FaultView(val_const::CTX_SELECT_GLOB)
                        .with_detail(StarAttr(val_const::ERR_LIST_NON_EMPTY)));
                };
                let first_str = args.unpack_str(first_idx, val_const::CTX_SELECT_GLOB)?.0;
                let mut dirs = usize::from(first_str.ends_with('/'));
                let mut bytes = first_str.len().saturating_add(128_usize);
                for &extra_idx in rest {
                    let extra_str = args.unpack_str(extra_idx, val_const::CTX_SELECT_GLOB)?.0;
                    if extra_str.ends_with('/') {
                        dirs = dirs.saturating_add(1_usize);
                    }
                    bytes = bytes
                        .saturating_add(extra_str.len())
                        .saturating_add(24_usize);
                    if bytes > budget.0 {
                        return Err(FaultView(StarAttr(constants::ERR_NATIVE_BUDGET)).into_error());
                    }
                }
                (first_str, rest, dirs, items.len(), bytes.max(pat_est.0))
            } else {
                return Err(FaultView(val_const::CTX_SELECT_GLOB)
                    .with_detail(StarAttr(val_const::ERR_EXPECTED_STR_OR_LIST)));
            };
        if pat_bytes > budget.0 {
            return Err(FaultView(StarAttr(constants::ERR_NATIVE_BUDGET)).into_error());
        }
        if dir_count > 0_usize && dir_count != pat_count {
            return Err(FaultView(StarAttr(val_const::ERR_GLOB_MIX_DIR_FILE)).into_error());
        }
        let preflighted = GlobOptionView(self.0).preflight_all(TickCount(pat_bytes), budget)?;
        if preflighted.used_bytes.0 > budget.0 {
            return Err(FaultView(StarAttr(constants::ERR_NATIVE_BUDGET)).into_error());
        }
        let init_scope = match origin {
            GlobOrigin::Root => Selector::glob(first_pat),
            GlobOrigin::Lang(lang) => lang.scope.clone().glob(first_pat),
        };
        let scope_with_globs =
            extra_indices
                .iter()
                .try_fold(init_scope, |scope, &extra_idx: &ArgIdx| {
                    let extra = args.unpack_str(extra_idx, val_const::CTX_SELECT_GLOB)?.0;
                    Ok(scope.path_glob(extra))
                })?;
        let init_state = GlobBuildState {
            scope: scope_with_globs,
            used_bytes: TickCount(pat_bytes),
            dir_compat: DirFilterCompat::Allowed,
            exclude_count: GlobVecLen(0_usize),
            module_count: GlobVecLen(0_usize),
            path_match_count: GlobVecLen(0_usize),
            path_exclude_count: GlobVecLen(0_usize),
            path_prefix_count: GlobVecLen(0_usize),
            path_suffix_count: GlobVecLen(0_usize),
        };
        let built = self.0.named.iter().try_fold(init_state, |state, entry| {
            GlobOptionView(self.0).apply_option(state, StarAttr(entry.name.0), entry.value, budget)
        })?;
        let stage = if dir_count > 0_usize {
            StarStage::DirGlob
        } else {
            StarStage::FileGlob
        };
        Ok(ParsedGlobArgs {
            scope: built.scope,
            payload_bytes: built.used_bytes,
            dir_compat: built.dir_compat,
            stage,
        })
    }

    /// Parse `contents(**preds)` and eagerly compile inline predicates within `budget`.
    fn compile_contents_preds(
        self,
        var: NodeVar,
        budget: DslByteBudget,
    ) -> Result<Vec<AppliedPred>, DslError> {
        ArgsView(self.0).check_max_pos(ArgIndex(0_usize), val_const::CTX_SELECT_CONTENTS)?;
        let preds = PredArgsView(self.0).preflight_and_parse_inline_preds(
            StarStage::Contents,
            ReservedKwargs::None,
            budget,
        )?;
        PredApplyView(StarStage::Contents).compile_inline_preds(var, preds)
    }

    /// Execute one of the 5 locked starter methods on the global `select` singleton within `budget`.
    pub(crate) fn invoke_select(
        self,
        method: SelectMethod,
        var: NodeVar,
        budget: DslByteBudget,
    ) -> Result<RyoData, DslError> {
        match method {
            SelectMethod::Lang => {
                let args = ArgsView(self.0);
                args.check_max_pos(ArgIndex(1_usize), val_const::CTX_SELECT_LANG)?;
                args.reject_unknown_kwargs(&[val_const::KW_LANGUAGE], val_const::CTX_SELECT_LANG)?;
                let lang_idx = args.require_arg(
                    ArgIndex(0_usize),
                    val_const::KW_LANGUAGE,
                    val_const::CTX_SELECT_LANG,
                )?;
                let name = args.unpack_str(lang_idx, val_const::CTX_SELECT_LANG)?;
                if name.0.is_empty() || name.0.trim() != name.0 {
                    return Err(FaultView(StarAttr(val_const::ERR_BLANK_LANG)).into_error());
                }
                let payload_bytes = TickCount(name.0.len().saturating_add(64_usize));
                if payload_bytes.0 > budget.0 {
                    return Err(FaultView(StarAttr(constants::ERR_NATIVE_BUDGET)).into_error());
                }
                Ok(RyoData::from(StarLang {
                    scope: Selector::lang(name.0),
                    payload_bytes,
                }))
            }
            SelectMethod::Glob => {
                let parsed = self.parse_glob_args(GlobOrigin::Root, budget)?;
                Ok(RyoData::from(StarGlob {
                    scope: GlobScopeHandle::from(parsed.scope),
                    stage: parsed.stage,
                    dir_compat: parsed.dir_compat,
                    has_companions: DirFilterCompat::Allowed,
                    cursor_var: var,
                    field_count: TickCount(0_usize),
                    payload_bytes: parsed.payload_bytes,
                }))
            }
            SelectMethod::Contents => {
                let rem = SeedStageView(StarStage::Contents).reserve_step(budget)?;
                let preds = self.compile_contents_preds(var, rem)?;
                let pred_bytes = PredBytesView(&preds).bytes();
                Ok(RyoData::from(SeedStageView(StarStage::Contents).seed(
                    SelectorSeed::Contents { var, preds },
                    var,
                    pred_bytes,
                    budget,
                )?))
            }
            SelectMethod::Line => {
                let rem = SeedStageView(StarStage::Line).reserve_step(budget)?;
                let parsed =
                    SelectChainArgsView(self.0).parse_line_args(val_const::CTX_SELECT_LINE, rem)?;
                let preds =
                    PredApplyView(StarStage::Line).compile_inline_preds(var, parsed.preds)?;
                let pred_bytes = TickCount(
                    PredBytesView(&preds)
                        .bytes()
                        .0
                        .saturating_add(parsed.scope.payload_bytes().0),
                );
                Ok(RyoData::from(SeedStageView(StarStage::Line).seed(
                    SelectorSeed::Line {
                        scope: parsed.scope,
                        var,
                        preds,
                    },
                    var,
                    pred_bytes,
                    budget,
                )?))
            }
            SelectMethod::Ast => {
                let rem = SeedStageView(StarStage::Ast).reserve_step(budget)?;
                let parsed =
                    SelectChainArgsView(self.0).parse_ast_args(val_const::CTX_SELECT_AST, rem)?;
                let preds =
                    PredApplyView(StarStage::Ast).compile_inline_preds(var, parsed.preds)?;
                let pred_bytes = TickCount(
                    PredBytesView(&preds)
                        .bytes()
                        .0
                        .saturating_add(parsed.kind_bytes.0),
                );
                Ok(RyoData::from(SeedStageView(StarStage::Ast).seed(
                    SelectorSeed::Ast {
                        kinds: parsed.kinds,
                        var,
                        preds,
                    },
                    var,
                    pred_bytes,
                    budget,
                )?))
            }
        }
    }

    /// Execute one of the 4 coarse-to-specific narrowing methods on `select.lang(...)`.
    pub(crate) fn invoke_lang(
        self,
        lang: &StarLang,
        method: LangMethod,
        var: NodeVar,
        budget: DslByteBudget,
    ) -> Result<RyoData, DslError> {
        if lang.payload_bytes.0 > budget.0 {
            return Err(FaultView(StarAttr(constants::ERR_NATIVE_BUDGET)).into_error());
        }
        let rem = DslByteBudget(budget.0.saturating_sub(lang.payload_bytes.0));
        match method {
            LangMethod::Glob => {
                let parsed = self.parse_glob_args(GlobOrigin::Lang(lang), rem)?;
                let payload_bytes =
                    TickCount(parsed.payload_bytes.0.saturating_add(lang.payload_bytes.0));
                if payload_bytes.0 > budget.0 {
                    return Err(FaultView(StarAttr(constants::ERR_NATIVE_BUDGET)).into_error());
                }
                Ok(RyoData::from(StarGlob {
                    scope: GlobScopeHandle::from(parsed.scope),
                    stage: parsed.stage,
                    dir_compat: parsed.dir_compat,
                    has_companions: DirFilterCompat::Allowed,
                    cursor_var: var,
                    field_count: TickCount(0_usize),
                    payload_bytes,
                }))
            }
            LangMethod::Contents => {
                let seed_rem = SeedStageView(StarStage::Contents).reserve_step(rem)?;
                let preds = self.compile_contents_preds(var, seed_rem)?;
                let pred_bytes = TickCount(
                    PredBytesView(&preds)
                        .bytes()
                        .0
                        .saturating_add(lang.payload_bytes.0),
                );
                Ok(RyoData::from(SeedStageView(StarStage::Contents).seed(
                    SelectorSeed::LangContents {
                        lang: Box::new(lang.scope.clone()),
                        var,
                        preds,
                    },
                    var,
                    pred_bytes,
                    budget,
                )?))
            }
            LangMethod::Line => {
                let seed_rem = SeedStageView(StarStage::Line).reserve_step(rem)?;
                let parsed = SelectChainArgsView(self.0)
                    .parse_line_args(val_const::CTX_SELECT_LINE, seed_rem)?;
                let preds =
                    PredApplyView(StarStage::Line).compile_inline_preds(var, parsed.preds)?;
                let pred_bytes = TickCount(
                    PredBytesView(&preds)
                        .bytes()
                        .0
                        .saturating_add(parsed.scope.payload_bytes().0)
                        .saturating_add(lang.payload_bytes.0),
                );
                Ok(RyoData::from(SeedStageView(StarStage::Line).seed(
                    SelectorSeed::LangLine {
                        lang: Box::new(lang.scope.clone()),
                        scope: parsed.scope,
                        var,
                        preds,
                    },
                    var,
                    pred_bytes,
                    budget,
                )?))
            }
            LangMethod::Ast => {
                let seed_rem = SeedStageView(StarStage::Ast).reserve_step(rem)?;
                let parsed = SelectChainArgsView(self.0)
                    .parse_ast_args(val_const::CTX_SELECT_AST, seed_rem)?;
                let preds =
                    PredApplyView(StarStage::Ast).compile_inline_preds(var, parsed.preds)?;
                let pred_bytes = TickCount(
                    PredBytesView(&preds)
                        .bytes()
                        .0
                        .saturating_add(parsed.kind_bytes.0)
                        .saturating_add(lang.payload_bytes.0),
                );
                Ok(RyoData::from(SeedStageView(StarStage::Ast).seed(
                    SelectorSeed::LangAst {
                        lang: Box::new(lang.scope.clone()),
                        kinds: parsed.kinds,
                        var,
                        preds,
                    },
                    var,
                    pred_bytes,
                    budget,
                )?))
            }
        }
    }

    /// Parse arguments for `.ast(...)`, `.contents(...)`, or `.line(...)` chained onto a file glob via two-phase preflight.
    fn parse_glob_chain_promotion(
        self,
        method: GlobMethod,
        budget: DslByteBudget,
    ) -> Result<GlobChainPromotion, DslError> {
        let chain = SelectChainArgsView(self.0);
        match method {
            GlobMethod::Ast => {
                let parsed = chain.parse_ast_args(val_const::CTX_GLOB_AST, budget)?;
                Ok(GlobChainPromotion::Ast(
                    parsed.kinds,
                    parsed.kind_bytes,
                    parsed.preds,
                ))
            }
            GlobMethod::Contents => {
                ArgsView(self.0).check_max_pos(ArgIndex(0_usize), val_const::CTX_GLOB_CONTENTS)?;
                let preds = PredArgsView(self.0).preflight_and_parse_inline_preds(
                    StarStage::Contents,
                    ReservedKwargs::None,
                    budget,
                )?;
                Ok(GlobChainPromotion::Contents(preds))
            }
            GlobMethod::Line => {
                let parsed = chain.parse_line_args(val_const::CTX_GLOB_LINE, budget)?;
                Ok(GlobChainPromotion::Line(parsed.scope, parsed.preds))
            }
            GlobMethod::Has
            | GlobMethod::No
            | GlobMethod::Count
            | GlobMethod::WithFields
            | GlobMethod::Suppress => {
                Err(FaultView(StarAttr(val_const::ERR_UNEXPECTED_GLOB_METHOD)).into_error())
            }
        }
    }

    /// Chain `.has(...)` or `.no(...)` companion filenames onto a directory `GlobScope` within `budget`.
    fn invoke_glob_companion(
        self,
        glob: &StarGlob,
        method: GlobMethod,
        budget: DslByteBudget,
    ) -> Result<RyoData, DslError> {
        if glob.payload_bytes.0 > budget.0 {
            return Err(FaultView(StarAttr(constants::ERR_NATIVE_BUDGET)).into_error());
        }
        let args = ArgsView(self.0);
        args.check_no_kwargs(val_const::CTX_GLOB_HAS_NO)?;
        if self.0.pos.is_empty() {
            return Err(FaultView(StarAttr(val_const::ERR_DIR_HAS_NO_EMPTY)).into_error());
        }
        if glob.dir_compat == DirFilterCompat::Forbidden {
            return Err(FaultView(StarAttr(val_const::ERR_DIR_UNSUPPORTED_FILTER)).into_error());
        }
        if glob.stage != StarStage::DirGlob {
            return Err(FaultView(StarAttr(val_const::ERR_GLOB_HAS_NO_DIR)).into_error());
        }
        let rem_cap = budget.0.saturating_sub(glob.payload_bytes.0);
        let est_bytes = self.0.pos.iter().try_fold(0_usize, |spent, &arg_idx| {
            let rem = DslByteBudget(rem_cap.saturating_sub(spent));
            let next = spent.saturating_add(args.estimate_arg_bytes(arg_idx, rem)?.0);
            if next > rem_cap {
                return Err(FaultView(StarAttr(constants::ERR_NATIVE_BUDGET)).into_error());
            }
            Ok(next)
        })?;
        let mut spent = 0_usize;
        let groups = self
            .0
            .pos
            .iter()
            .map(|&arg_idx| {
                let rem = DslByteBudget(rem_cap.saturating_sub(spent));
                let items = args.unpack_str_or_list(arg_idx, val_const::CTX_GLOB_COMPANION, rem)?;
                spent = items.iter().fold(spent, |acc, item| {
                    acc.saturating_add(item.0.len()).saturating_add(24_usize)
                });
                if spent > rem_cap {
                    return Err(FaultView(StarAttr(constants::ERR_NATIVE_BUDGET)).into_error());
                }
                Ok(items)
            })
            .collect::<Result<Vec<_>, DslError>>()?;
        let next_bytes = glob.payload_bytes.0.saturating_add(spent.max(est_bytes));
        if next_bytes > budget.0 {
            return Err(FaultView(StarAttr(constants::ERR_NATIVE_BUDGET)).into_error());
        }
        let mut next = glob.clone();
        let updated_scope =
            groups
                .into_iter()
                .flatten()
                .fold(glob.scope.as_ref().clone(), |scope, item| match method {
                    GlobMethod::No => scope.no_file(item.0.as_ref()),
                    GlobMethod::Has
                    | GlobMethod::Ast
                    | GlobMethod::Contents
                    | GlobMethod::Line
                    | GlobMethod::Count
                    | GlobMethod::WithFields
                    | GlobMethod::Suppress => scope.has_file(item.0.as_ref()),
                });
        next.scope = GlobScopeHandle::from(updated_scope);
        next.has_companions = DirFilterCompat::Forbidden;
        next.payload_bytes = TickCount(next_bytes);
        Ok(RyoData::from(next))
    }

    /// Promote a file glob (`StarGlob`) into `.ast(...)`, `.contents(...)`, or `.line(...)` within `budget`.
    fn promote_glob_chain(
        self,
        glob: &StarGlob,
        method: GlobMethod,
        var: NodeVar,
        budget: DslByteBudget,
    ) -> Result<RyoData, DslError> {
        if glob.stage == StarStage::DirGlob {
            let err_msg = if method == GlobMethod::Ast {
                val_const::ERR_DIR_CHAIN_AST
            } else if method == GlobMethod::Contents {
                val_const::ERR_DIR_CHAIN_CONTENTS
            } else {
                val_const::ERR_DIR_CHAIN_LINE
            };
            return Err(FaultView(StarAttr(err_msg)).into_error());
        }
        let rem = SeedStageView(StarStage::Ast).reserve_step(budget)?;
        let promotion = self.parse_glob_chain_promotion(method, rem)?;
        let (seed, next_stage, pred_bytes) = match promotion {
            GlobChainPromotion::Ast(kinds, kind_bytes, preds) => {
                let compiled = PredApplyView(StarStage::Ast).compile_inline_preds(var, preds)?;
                let bytes = PredBytesView(&compiled)
                    .bytes()
                    .0
                    .saturating_add(kind_bytes.0);
                (
                    SelectorSeed::GlobAst {
                        glob: glob.scope.clone(),
                        kinds,
                        var,
                        preds: compiled,
                    },
                    StarStage::Ast,
                    bytes,
                )
            }
            GlobChainPromotion::Contents(preds) => {
                let compiled =
                    PredApplyView(StarStage::Contents).compile_inline_preds(var, preds)?;
                let bytes = PredBytesView(&compiled).bytes().0;
                (
                    SelectorSeed::GlobContents {
                        glob: glob.scope.clone(),
                        var,
                        preds: compiled,
                    },
                    StarStage::Contents,
                    bytes,
                )
            }
            GlobChainPromotion::Line(scope, preds) => {
                let compiled = PredApplyView(StarStage::Line).compile_inline_preds(var, preds)?;
                let bytes = PredBytesView(&compiled)
                    .bytes()
                    .0
                    .saturating_add(scope.payload_bytes().0);
                (
                    SelectorSeed::GlobLine {
                        glob: glob.scope.clone(),
                        scope,
                        var,
                        preds: compiled,
                    },
                    StarStage::Line,
                    bytes,
                )
            }
        };
        if pred_bytes > rem.0 {
            return Err(FaultView(StarAttr(constants::ERR_NATIVE_BUDGET)).into_error());
        }
        let step_bytes = TickCount(pred_bytes.saturating_add(constants::STEP_HANDLE_BYTES));
        let mut sel = SeedStageView(next_stage).seed(
            seed,
            var,
            TickCount(glob.payload_bytes.0.saturating_add(pred_bytes)),
            DslByteBudget(usize::MAX),
        )?;
        sel.step_bytes = step_bytes;
        sel.field_count = glob.field_count;
        Ok(RyoData::from(sel))
    }

    /// Execute a method bound on a `GlobScope` (`StarGlob`) within `budget`.
    pub(crate) fn invoke_glob(
        self,
        glob: &StarGlob,
        method: GlobMethod,
        var: NodeVar,
        budget: DslByteBudget,
    ) -> Result<RyoData, DslError> {
        let cross = OpsCrossView(self.0);
        match method {
            GlobMethod::Has | GlobMethod::No => {
                if cross.classify_has_no_mode() == HasNoMode::CrossFile {
                    let kind = if method == GlobMethod::Has {
                        CrossMatchKind::Matching
                    } else {
                        CrossMatchKind::Without
                    };
                    cross.invoke_cross_match(CrossLeftSource::Glob(glob), kind, budget)
                } else {
                    self.invoke_glob_companion(glob, method, budget)
                }
            }
            GlobMethod::Count => {
                if cross.classify_count_mode() != CountMode::RepoBy {
                    return Err(FaultView(StarAttr(val_const::ERR_COUNT_REQUIRES_BY)).into_error());
                }
                cross.invoke_count_by(CrossLeftSource::Glob(glob), budget)
            }
            GlobMethod::WithFields => {
                if glob.payload_bytes.0 > budget.0 {
                    return Err(FaultView(StarAttr(constants::ERR_NATIVE_BUDGET)).into_error());
                }
                let rem = DslByteBudget(budget.0.saturating_sub(glob.payload_bytes.0));
                let added = PredArgsView(self.0).parse_payload_fields(glob.field_count, rem)?;
                let next_count = BudgetView(glob.field_count)
                    .add_within_limit(TickCount(added.len()), LowerLimitKind::Fields)?;
                let added_bytes = added.iter().fold(0_usize, |acc, field| {
                    acc.saturating_add(field.payload_bytes.0)
                });
                let next_bytes = glob.payload_bytes.0.saturating_add(added_bytes);
                if next_bytes > budget.0 {
                    return Err(FaultView(StarAttr(constants::ERR_NATIVE_BUDGET)).into_error());
                }
                let mut next = glob.clone();
                let updated = added
                    .into_iter()
                    .fold(glob.scope.as_ref().clone(), |acc, field| {
                        acc.with_field(field.name.0.as_ref(), field.value)
                    });
                next.scope = GlobScopeHandle::from(updated);
                next.field_count = next_count;
                next.payload_bytes = TickCount(next_bytes);
                Ok(RyoData::from(next))
            }
            GlobMethod::Suppress => {
                if glob.payload_bytes.0 > budget.0 {
                    return Err(FaultView(StarAttr(constants::ERR_NATIVE_BUDGET)).into_error());
                }
                let rem = DslByteBudget(budget.0.saturating_sub(glob.payload_bytes.0));
                let policy = ArgsView(self.0).unpack_suppress_arg(rem)?;
                let suppress_bytes = SuppressionView(&policy).payload_bytes().0;
                let next_bytes = glob.payload_bytes.0.saturating_add(suppress_bytes);
                if next_bytes > budget.0 {
                    return Err(FaultView(StarAttr(constants::ERR_NATIVE_BUDGET)).into_error());
                }
                let mut next = glob.clone();
                next.scope = GlobScopeHandle::from(
                    SuppressionView(&policy).apply_glob(glob.scope.as_ref().clone()),
                );
                next.payload_bytes = TickCount(next_bytes);
                Ok(RyoData::from(next))
            }
            GlobMethod::Ast | GlobMethod::Contents | GlobMethod::Line => {
                self.promote_glob_chain(glob, method, var, budget)
            }
        }
    }

    /// Execute `.is_`/`.matches`/`.starts_with`/`.ends_with`/`.glob` on a scalar `ExprVal` within `budget`.
    pub(crate) fn invoke_scalar(
        self,
        lhs: &ExprVal,
        method: ScalarMethod,
        budget: DslByteBudget,
    ) -> Result<RyoData, DslError> {
        if lhs.payload_bytes.0 > budget.0 {
            return Err(FaultView(StarAttr(constants::ERR_NATIVE_BUDGET)).into_error());
        }
        let args = ArgsView(self.0);
        let pred_args = PredArgsView(self.0);
        args.check_max_pos(ArgIndex(1_usize), val_const::CTX_SCALAR_PRED)?;
        args.check_no_kwargs(val_const::CTX_SCALAR_PRED)?;
        let rhs_idx = args.require_arg(
            ArgIndex(0_usize),
            val_const::KW_VALUE,
            val_const::CTX_SCALAR_PRED,
        )?;
        let cond = match method {
            ScalarMethod::Is => pred_args.build_expr_is_cond(lhs.clone(), rhs_idx, budget)?,
            ScalarMethod::Matches => pred_args.build_expr_pattern_cond(
                lhs.clone(),
                rhs_idx,
                PatternPredKind::Regex,
                budget,
            )?,
            ScalarMethod::StartsWith => pred_args.build_expr_affix_cond(
                lhs.clone(),
                rhs_idx,
                AffixPredKind::Prefix,
                budget,
            )?,
            ScalarMethod::EndsWith => pred_args.build_expr_affix_cond(
                lhs.clone(),
                rhs_idx,
                AffixPredKind::Suffix,
                budget,
            )?,
            ScalarMethod::Glob => pred_args.build_expr_pattern_cond(
                lhs.clone(),
                rhs_idx,
                PatternPredKind::Glob,
                budget,
            )?,
        };
        Ok(RyoData::from(cond))
    }
}
