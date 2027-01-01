//! Pure borrowed views streaming `glob(...)` options directly onto `GlobScope` with exact power-of-two `Vec` capacity preflight.

use super::super::super::constants;
use super::super::super::errors::DslError;
use super::super::super::types::DslByteBudget;
use super::super::args::view::ArgsView;
use super::super::ir_call::types::{
    ArgIdx, ArgNode, CallInput, RyoData, WalkCursor, WalkEnter, WalkFrame,
};
use super::super::ir_expr::types::{ModifierOp, ModifierPayload};
use super::super::ir_handle::types::{DirFilterCompat, StarFlagFilter};
use super::super::ir_ids::types::{StarAttr, TickCount};
use super::super::ir_ops::view::FaultView;
use super::super::path_args::view::PathArgsView;
use super::super::value_text::constants as val_const;
use super::types::{
    GlobBuildState, GlobPreflightState, GlobStrPreflight, GlobVecLen, PathRegexPreflight,
    PathRegexPreflightStep, PathRegexStep,
};

/// Fixed stack depth for zero-allocation nested `path_matches` streaming (`MAX_LOWER_DEPTH + 2`).
const REGEX_STACK_CAP: usize = constants::MAX_LOWER_DEPTH + 2_usize;

/// Pure `Copy` view pricing exact power-of-two `Vec<Box<str>>` backing capacity growth.
#[derive(Clone, Copy)]
struct VecCapView(GlobVecLen);

impl VecCapView {
    /// Compute exact backing-array growth bytes when pushing `added` entries onto a `Vec<Box<str>>`.
    fn growth_bytes(self, added: GlobVecLen) -> TickCount {
        let old_cap = if self.0.0 == 0_usize {
            0_usize
        } else {
            self.0.0.next_power_of_two().max(4_usize)
        };
        let new_len = self.0.0.saturating_add(added.0);
        let new_cap = if new_len == 0_usize {
            0_usize
        } else {
            new_len.next_power_of_two().max(4_usize)
        };
        TickCount(
            new_cap
                .saturating_sub(old_cap)
                .saturating_mul(size_of::<Box<str>>()),
        )
    }
}

/// Pure `Copy` view checking projected `GlobScope` vector backing growth + string bytes against `DslByteBudget`.
#[derive(Clone, Copy)]
struct PathRegexBudgetView(PathRegexPreflight);

impl PathRegexBudgetView {
    /// Reject immediately if `used + exact Vec backing growth + string bytes > budget`, returning projected bytes.
    fn check_within_counts(
        self,
        used: TickCount,
        match_count: GlobVecLen,
        exclude_count: GlobVecLen,
        budget: DslByteBudget,
    ) -> Result<TickCount, DslError> {
        let match_cap = VecCapView(match_count).growth_bytes(self.0.match_count);
        let excl_cap = VecCapView(exclude_count).growth_bytes(self.0.exclude_count);
        let projected = used
            .0
            .saturating_add(match_cap.0)
            .saturating_add(excl_cap.0)
            .saturating_add(self.0.string_bytes.0);
        if projected > budget.0 {
            return Err(FaultView(StarAttr(constants::ERR_NATIVE_BUDGET)).into_error());
        }
        Ok(TickCount(projected))
    }
}

/// Zero-allocation fixed-stack preflight counting exact regex counts and string bytes before `GlobScope` mutation.
#[derive(Clone, Copy)]
struct PathRegexPreflightView<'a>(&'a CallInput<'a>);

impl PathRegexPreflightView<'_> {
    /// Classify one borrowed `path_matches` node and accumulate its exact counts and string bytes.
    fn measure_node(
        self,
        mut pre: PathRegexPreflight,
        cur: ArgIdx,
    ) -> Result<PathRegexPreflightStep, DslError> {
        match self.0.node(cur)? {
            ArgNode::None => Ok(PathRegexPreflightStep {
                pre,
                enter: WalkEnter::Leaf,
            }),
            ArgNode::Text(pat) => {
                pre.match_count = GlobVecLen(pre.match_count.0.saturating_add(1_usize));
                pre.string_bytes = TickCount(
                    pre.string_bytes
                        .0
                        .saturating_add(pat.as_ref().len())
                        .saturating_add(16_usize),
                );
                Ok(PathRegexPreflightStep {
                    pre,
                    enter: WalkEnter::Leaf,
                })
            }
            ArgNode::Ryo(data) => {
                let RyoData::Modifier(op, payload) = *data else {
                    return Err(FaultView(StarAttr(val_const::ERR_PATH_MATCHES_MOD)).into_error());
                };
                if *op != ModifierOp::Not {
                    return Err(FaultView(StarAttr(val_const::ERR_PATH_MATCHES_MOD)).into_error());
                }
                match payload.as_ref() {
                    ModifierPayload::Text(pat) => {
                        pre.exclude_count = GlobVecLen(pre.exclude_count.0.saturating_add(1_usize));
                        pre.string_bytes = TickCount(
                            pre.string_bytes
                                .0
                                .saturating_add(pat.0.len())
                                .saturating_add(16_usize),
                        );
                        Ok(PathRegexPreflightStep {
                            pre,
                            enter: WalkEnter::Leaf,
                        })
                    }
                    ModifierPayload::TextList(pats) => {
                        pre.exclude_count =
                            GlobVecLen(pre.exclude_count.0.saturating_add(pats.len()));
                        pre.string_bytes =
                            TickCount(pats.iter().fold(pre.string_bytes.0, |acc, item| {
                                acc.saturating_add(item.0.len()).saturating_add(16_usize)
                            }));
                        Ok(PathRegexPreflightStep {
                            pre,
                            enter: WalkEnter::Leaf,
                        })
                    }
                    ModifierPayload::TupleSet(_)
                    | ModifierPayload::Number(_)
                    | ModifierPayload::Expr(_) => {
                        Err(FaultView(StarAttr(val_const::ERR_PATH_MATCHES_NOT_STR)).into_error())
                    }
                }
            }
            ArgNode::List(items) => Ok(PathRegexPreflightStep {
                pre,
                enter: if items.is_empty() {
                    WalkEnter::Leaf
                } else {
                    WalkEnter::Container
                },
            }),
            ArgNode::BoolTrue
            | ArgNode::BoolFalse
            | ArgNode::Int(_)
            | ArgNode::Tuple(_)
            | ArgNode::Dict(_) => {
                Err(FaultView(StarAttr(val_const::ERR_PATH_MATCHES_ARG)).into_error())
            }
        }
    }

    /// Preflight `idx` with zero heap allocation and reject before any `GlobScope` push if capacity + strings exceed `budget`.
    fn preflight(
        self,
        idx: ArgIdx,
        used: TickCount,
        match_count: GlobVecLen,
        exclude_count: GlobVecLen,
        budget: DslByteBudget,
    ) -> Result<PathRegexPreflight, DslError> {
        let mut pre = PathRegexPreflight {
            match_count: GlobVecLen(0_usize),
            exclude_count: GlobVecLen(0_usize),
            string_bytes: TickCount(0_usize),
        };
        let mut frames = [WalkFrame {
            idx: ArgIdx(0_usize),
            next_child: WalkCursor(0_usize),
        }; REGEX_STACK_CAP];
        let mut depth = 0_usize;
        let init_step = self.measure_node(pre, idx)?;
        pre = init_step.pre;
        let mut projected = PathRegexBudgetView(pre).check_within_counts(
            used,
            match_count,
            exclude_count,
            budget,
        )?;
        if init_step.enter == WalkEnter::Container {
            let Some(slot) = frames.get_mut(depth) else {
                return Err(FaultView(StarAttr(constants::ERR_LOWER_DEPTH)).into_error());
            };
            *slot = WalkFrame {
                idx,
                next_child: WalkCursor(0_usize),
            };
            depth = depth.saturating_add(1_usize);
        }
        while depth > 0_usize {
            let top_idx = depth.saturating_sub(1_usize);
            let Some(&WalkFrame {
                idx: container_idx,
                next_child: WalkCursor(child_pos),
            }) = frames.get(top_idx)
            else {
                break;
            };
            if let ArgNode::List(items) = self.0.node(container_idx)?
                && let Some(&child) = items.get(child_pos)
            {
                if let Some(slot) = frames.get_mut(top_idx) {
                    slot.next_child = WalkCursor(child_pos.saturating_add(1_usize));
                }
                let next_step = self.measure_node(pre, child)?;
                pre = next_step.pre;
                projected = PathRegexBudgetView(pre).check_within_counts(
                    used,
                    match_count,
                    exclude_count,
                    budget,
                )?;
                if next_step.enter == WalkEnter::Container {
                    let Some(slot) = frames.get_mut(depth) else {
                        return Err(FaultView(StarAttr(constants::ERR_LOWER_DEPTH)).into_error());
                    };
                    *slot = WalkFrame {
                        idx: child,
                        next_child: WalkCursor(0_usize),
                    };
                    depth = depth.saturating_add(1_usize);
                }
            } else {
                depth = top_idx;
            }
        }
        if projected.0 > budget.0 {
            return Err(FaultView(StarAttr(constants::ERR_NATIVE_BUDGET)).into_error());
        }
        Ok(pre)
    }
}

/// Zero-allocation preflight view validating one string-or-list glob option against exact `Vec` capacity growth.
#[derive(Clone, Copy)]
struct GlobStrPreflightView<'a>(&'a CallInput<'a>);

impl GlobStrPreflightView<'_> {
    /// Compute exact entry count and projected `used_bytes` (including power-of-two `Vec` backing growth) before any push.
    fn preflight(
        self,
        key: StarAttr<'_>,
        val_idx: ArgIdx,
        old_count: GlobVecLen,
        used_bytes: TickCount,
        budget: DslByteBudget,
    ) -> Result<GlobStrPreflight, DslError> {
        let args = ArgsView(self.0);
        let (added_count, str_bytes) = match self.0.node(val_idx)? {
            ArgNode::Text(text) => (
                GlobVecLen(1_usize),
                text.as_ref().len().saturating_add(16_usize),
            ),
            ArgNode::List(items) | ArgNode::Tuple(items) => {
                if items.is_empty() {
                    return Err(FaultView(key).with_detail(StarAttr(val_const::ERR_LIST_NON_EMPTY)));
                }
                let added = GlobVecLen(items.len());
                let cap_bytes = VecCapView(old_count).growth_bytes(added).0;
                let mut total_str = 0_usize;
                for &child in items {
                    let text = args.unpack_str(child, key)?;
                    total_str = total_str
                        .saturating_add(text.0.len())
                        .saturating_add(16_usize);
                    if used_bytes
                        .0
                        .saturating_add(cap_bytes)
                        .saturating_add(total_str)
                        > budget.0
                    {
                        return Err(FaultView(StarAttr(constants::ERR_NATIVE_BUDGET)).into_error());
                    }
                }
                (added, total_str)
            }
            ArgNode::None
            | ArgNode::BoolTrue
            | ArgNode::BoolFalse
            | ArgNode::Int(_)
            | ArgNode::Dict(_)
            | ArgNode::Ryo(_) => {
                return Err(
                    FaultView(key).with_detail(StarAttr(val_const::ERR_EXPECTED_STR_OR_LIST))
                );
            }
        };
        let cap_delta = VecCapView(old_count).growth_bytes(added_count);
        let next_used = used_bytes
            .0
            .saturating_add(cap_delta.0)
            .saturating_add(str_bytes);
        if next_used > budget.0 {
            return Err(FaultView(StarAttr(constants::ERR_NATIVE_BUDGET)).into_error());
        }
        Ok(GlobStrPreflight {
            added_count,
            next_used: TickCount(next_used),
        })
    }
}

/// Pure borrowed view streaming named `glob(...)` options directly onto [`GlobBuildState`].
#[derive(Clone, Copy)]
pub(crate) struct GlobOptionView<'a>(pub(crate) &'a CallInput<'a>);

impl GlobOptionView<'_> {
    /// Stream one borrowed string-or-list option straight onto `state.scope` after complete zero-alloc capacity preflight.
    fn stream_str_option(
        self,
        mut state: GlobBuildState,
        key: StarAttr<'_>,
        val_idx: ArgIdx,
        budget: DslByteBudget,
    ) -> Result<GlobBuildState, DslError> {
        let args = ArgsView(self.0);
        let old_count = if key == val_const::KW_EXCLUDE {
            state.exclude_count
        } else if key == val_const::KW_MODULE {
            state.module_count
        } else if key == val_const::KW_PATH_EXCLUDES {
            state.path_exclude_count
        } else if key == val_const::KW_PATH_PREFIXES {
            state.path_prefix_count
        } else {
            state.path_suffix_count
        };
        let pre = GlobStrPreflightView(self.0).preflight(
            key,
            val_idx,
            old_count,
            state.used_bytes,
            budget,
        )?;
        let push_one = |mut cur: GlobBuildState, text: StarAttr<'_>| -> GlobBuildState {
            cur.scope = if key == val_const::KW_EXCLUDE {
                cur.scope.exclude(text.0)
            } else if key == val_const::KW_MODULE {
                cur.dir_compat = DirFilterCompat::Forbidden;
                cur.scope.module_glob(text.0)
            } else if key == val_const::KW_PATH_EXCLUDES {
                cur.scope.path_excludes(text.0)
            } else if key == val_const::KW_PATH_PREFIXES {
                cur.scope.path_prefix(text.0)
            } else {
                cur.scope.path_suffix(text.0)
            };
            cur
        };
        state = match self.0.node(val_idx)? {
            ArgNode::Text(text) => push_one(state, *text),
            ArgNode::List(items) | ArgNode::Tuple(items) => {
                for &child in items {
                    let text = args.unpack_str(child, key)?;
                    state = push_one(state, text);
                }
                state
            }
            ArgNode::None
            | ArgNode::BoolTrue
            | ArgNode::BoolFalse
            | ArgNode::Int(_)
            | ArgNode::Dict(_)
            | ArgNode::Ryo(_) => {
                return Err(
                    FaultView(key).with_detail(StarAttr(val_const::ERR_EXPECTED_STR_OR_LIST))
                );
            }
        };
        state.used_bytes = pre.next_used;
        let next_count = GlobVecLen(old_count.0.saturating_add(pre.added_count.0));
        if key == val_const::KW_EXCLUDE {
            state.exclude_count = next_count;
        } else if key == val_const::KW_MODULE {
            state.module_count = next_count;
        } else if key == val_const::KW_PATH_EXCLUDES {
            state.path_exclude_count = next_count;
        } else if key == val_const::KW_PATH_PREFIXES {
            state.path_prefix_count = next_count;
        } else {
            state.path_suffix_count = next_count;
        }
        Ok(state)
    }

    /// Apply one preflighted `path_matches` node directly onto `state.scope` with exact `Vec` capacity tracking.
    fn apply_path_regex_node(
        self,
        mut state: GlobBuildState,
        cur: ArgIdx,
    ) -> Result<PathRegexStep, DslError> {
        match self.0.node(cur)? {
            ArgNode::None => Ok(PathRegexStep {
                state,
                enter: WalkEnter::Leaf,
            }),
            ArgNode::Text(pat) => {
                let cap_delta =
                    VecCapView(state.path_match_count).growth_bytes(GlobVecLen(1_usize));
                state.path_match_count =
                    GlobVecLen(state.path_match_count.0.saturating_add(1_usize));
                state.used_bytes = TickCount(
                    state
                        .used_bytes
                        .0
                        .saturating_add(cap_delta.0)
                        .saturating_add(pat.as_ref().len())
                        .saturating_add(16_usize),
                );
                state.scope = state.scope.path_matches(pat.as_ref());
                Ok(PathRegexStep {
                    state,
                    enter: WalkEnter::Leaf,
                })
            }
            ArgNode::Ryo(data) => {
                let RyoData::Modifier(op, payload) = *data else {
                    return Err(FaultView(StarAttr(val_const::ERR_PATH_MATCHES_MOD)).into_error());
                };
                if *op != ModifierOp::Not {
                    return Err(FaultView(StarAttr(val_const::ERR_PATH_MATCHES_MOD)).into_error());
                }
                match payload.as_ref() {
                    ModifierPayload::Text(pat) => {
                        let cap_delta =
                            VecCapView(state.path_exclude_count).growth_bytes(GlobVecLen(1_usize));
                        state.path_exclude_count =
                            GlobVecLen(state.path_exclude_count.0.saturating_add(1_usize));
                        state.used_bytes = TickCount(
                            state
                                .used_bytes
                                .0
                                .saturating_add(cap_delta.0)
                                .saturating_add(pat.0.len())
                                .saturating_add(16_usize),
                        );
                        state.scope = state.scope.path_excludes(pat.as_ref());
                        Ok(PathRegexStep {
                            state,
                            enter: WalkEnter::Leaf,
                        })
                    }
                    ModifierPayload::TextList(pats) => {
                        let cap_delta = VecCapView(state.path_exclude_count)
                            .growth_bytes(GlobVecLen(pats.len()));
                        let str_bytes = pats.iter().fold(0_usize, |acc, item| {
                            acc.saturating_add(item.0.len()).saturating_add(16_usize)
                        });
                        state.path_exclude_count =
                            GlobVecLen(state.path_exclude_count.0.saturating_add(pats.len()));
                        state.used_bytes = TickCount(
                            state
                                .used_bytes
                                .0
                                .saturating_add(cap_delta.0)
                                .saturating_add(str_bytes),
                        );
                        state.scope = pats.iter().fold(state.scope, |scope, item| {
                            scope.path_excludes(item.as_ref())
                        });
                        Ok(PathRegexStep {
                            state,
                            enter: WalkEnter::Leaf,
                        })
                    }
                    ModifierPayload::TupleSet(_)
                    | ModifierPayload::Number(_)
                    | ModifierPayload::Expr(_) => {
                        Err(FaultView(StarAttr(val_const::ERR_PATH_MATCHES_NOT_STR)).into_error())
                    }
                }
            }
            ArgNode::List(items) => Ok(PathRegexStep {
                state,
                enter: if items.is_empty() {
                    WalkEnter::Leaf
                } else {
                    WalkEnter::Container
                },
            }),
            ArgNode::BoolTrue
            | ArgNode::BoolFalse
            | ArgNode::Int(_)
            | ArgNode::Tuple(_)
            | ArgNode::Dict(_) => {
                Err(FaultView(StarAttr(val_const::ERR_PATH_MATCHES_ARG)).into_error())
            }
        }
    }

    /// Preflight exact `Vec` power-of-two capacity + strings, then stream `path_matches` entries directly onto `state.scope`.
    fn stream_path_regexes(
        self,
        mut state: GlobBuildState,
        idx: ArgIdx,
        budget: DslByteBudget,
    ) -> Result<GlobBuildState, DslError> {
        let pre = PathRegexPreflightView(self.0).preflight(
            idx,
            state.used_bytes,
            state.path_match_count,
            state.path_exclude_count,
            budget,
        )?;
        let cap_check = state.used_bytes.0.saturating_add(pre.string_bytes.0);
        if cap_check > budget.0 {
            return Err(FaultView(StarAttr(constants::ERR_NATIVE_BUDGET)).into_error());
        }
        let mut frames = [WalkFrame {
            idx: ArgIdx(0_usize),
            next_child: WalkCursor(0_usize),
        }; REGEX_STACK_CAP];
        let mut depth = 0_usize;
        let root_step = self.apply_path_regex_node(state, idx)?;
        state = root_step.state;
        if root_step.enter == WalkEnter::Container {
            let Some(slot) = frames.get_mut(depth) else {
                return Err(FaultView(StarAttr(constants::ERR_LOWER_DEPTH)).into_error());
            };
            *slot = WalkFrame {
                idx,
                next_child: WalkCursor(0_usize),
            };
            depth = depth.saturating_add(1_usize);
        }
        while depth > 0_usize {
            let top_idx = depth.saturating_sub(1_usize);
            let Some(&WalkFrame {
                idx: container_idx,
                next_child: WalkCursor(child_pos),
            }) = frames.get(top_idx)
            else {
                break;
            };
            if let ArgNode::List(items) = self.0.node(container_idx)?
                && let Some(&child) = items.get(child_pos)
            {
                if let Some(slot) = frames.get_mut(top_idx) {
                    slot.next_child = WalkCursor(child_pos.saturating_add(1_usize));
                }
                let child_step = self.apply_path_regex_node(state, child)?;
                state = child_step.state;
                if child_step.enter == WalkEnter::Container {
                    let Some(slot) = frames.get_mut(depth) else {
                        return Err(FaultView(StarAttr(constants::ERR_LOWER_DEPTH)).into_error());
                    };
                    *slot = WalkFrame {
                        idx: child,
                        next_child: WalkCursor(0_usize),
                    };
                    depth = depth.saturating_add(1_usize);
                }
            } else {
                depth = top_idx;
            }
        }
        Ok(state)
    }

    /// Phase-1 zero-allocation preflight validating one named `glob(...)` option onto shared `GlobPreflightState`.
    fn preflight_option(
        self,
        mut state: GlobPreflightState,
        key: StarAttr<'_>,
        val_idx: ArgIdx,
        budget: DslByteBudget,
    ) -> Result<GlobPreflightState, DslError> {
        if key == val_const::KW_PATTERN {
            return Ok(state);
        }
        let known = [
            val_const::KW_EXCLUDE,
            val_const::KW_EXECUTABLE,
            val_const::KW_READABLE,
            val_const::KW_MODULE,
            val_const::KW_PATH_MATCHES,
            val_const::KW_PATH_EXCLUDES,
            val_const::KW_PATH_PREFIXES,
            val_const::KW_PATH_SUFFIXES,
        ];
        if !known.contains(&key) {
            return Err(FaultView(StarAttr(val_const::ERR_UNKNOWN_GLOB_OPT)).with_detail(key));
        }
        if matches!(self.0.node(val_idx)?, ArgNode::None) {
            return Ok(state);
        }
        if key == val_const::KW_EXECUTABLE || key == val_const::KW_READABLE {
            return match PathArgsView(self.0).parse_flag_arg(val_idx, key)? {
                StarFlagFilter::Any | StarFlagFilter::Required | StarFlagFilter::Forbidden => {
                    Ok(state)
                }
            };
        }
        if key == val_const::KW_PATH_MATCHES {
            let pre = PathRegexPreflightView(self.0).preflight(
                val_idx,
                state.used_bytes,
                state.path_match_count,
                state.path_exclude_count,
                budget,
            )?;
            state.used_bytes = PathRegexBudgetView(pre).check_within_counts(
                state.used_bytes,
                state.path_match_count,
                state.path_exclude_count,
                budget,
            )?;
            state.path_match_count =
                GlobVecLen(state.path_match_count.0.saturating_add(pre.match_count.0));
            state.path_exclude_count = GlobVecLen(
                state
                    .path_exclude_count
                    .0
                    .saturating_add(pre.exclude_count.0),
            );
            return Ok(state);
        }
        let old_count = if key == val_const::KW_EXCLUDE {
            state.exclude_count
        } else if key == val_const::KW_MODULE {
            state.module_count
        } else if key == val_const::KW_PATH_EXCLUDES {
            state.path_exclude_count
        } else if key == val_const::KW_PATH_PREFIXES {
            state.path_prefix_count
        } else {
            state.path_suffix_count
        };
        let pre = GlobStrPreflightView(self.0).preflight(
            key,
            val_idx,
            old_count,
            state.used_bytes,
            budget,
        )?;
        state.used_bytes = pre.next_used;
        let next_count = GlobVecLen(old_count.0.saturating_add(pre.added_count.0));
        if key == val_const::KW_EXCLUDE {
            state.exclude_count = next_count;
        } else if key == val_const::KW_MODULE {
            state.module_count = next_count;
        } else if key == val_const::KW_PATH_EXCLUDES {
            state.path_exclude_count = next_count;
        } else if key == val_const::KW_PATH_PREFIXES {
            state.path_prefix_count = next_count;
        } else {
            state.path_suffix_count = next_count;
        }
        Ok(state)
    }

    /// Phase-1 whole-call zero-allocation preflight across ALL named `glob(...)` options BEFORE any `GlobScope` mutation.
    pub(crate) fn preflight_all(
        self,
        pat_bytes: TickCount,
        budget: DslByteBudget,
    ) -> Result<GlobPreflightState, DslError> {
        let init_pre = GlobPreflightState {
            used_bytes: pat_bytes,
            exclude_count: GlobVecLen(0_usize),
            module_count: GlobVecLen(0_usize),
            path_match_count: GlobVecLen(0_usize),
            path_exclude_count: GlobVecLen(0_usize),
            path_prefix_count: GlobVecLen(0_usize),
            path_suffix_count: GlobVecLen(0_usize),
        };
        let preflighted = self.0.named.iter().try_fold(init_pre, |pre, entry| {
            self.preflight_option(pre, StarAttr(entry.name.0), entry.value, budget)
        })?;
        if preflighted.used_bytes.0 > budget.0 {
            return Err(FaultView(StarAttr(constants::ERR_NATIVE_BUDGET)).into_error());
        }
        Ok(preflighted)
    }

    /// Apply one named `glob(...)` option directly onto `state` within total `budget` without intermediate copies.
    pub(crate) fn apply_option(
        self,
        mut state: GlobBuildState,
        key: StarAttr<'_>,
        val_idx: ArgIdx,
        budget: DslByteBudget,
    ) -> Result<GlobBuildState, DslError> {
        let is_none = matches!(self.0.node(val_idx)?, ArgNode::None);
        if key == val_const::KW_PATTERN {
            return Ok(state);
        }
        let known = [
            val_const::KW_EXCLUDE,
            val_const::KW_EXECUTABLE,
            val_const::KW_READABLE,
            val_const::KW_MODULE,
            val_const::KW_PATH_MATCHES,
            val_const::KW_PATH_EXCLUDES,
            val_const::KW_PATH_PREFIXES,
            val_const::KW_PATH_SUFFIXES,
        ];
        if !known.contains(&key) {
            return Err(FaultView(StarAttr(val_const::ERR_UNKNOWN_GLOB_OPT)).with_detail(key));
        }
        if is_none {
            return Ok(state);
        }
        if key == val_const::KW_EXECUTABLE {
            state.scope =
                match PathArgsView(self.0).parse_flag_arg(val_idx, val_const::KW_EXECUTABLE)? {
                    StarFlagFilter::Any => state.scope,
                    StarFlagFilter::Required => {
                        state.dir_compat = DirFilterCompat::Forbidden;
                        state.scope.require_executable()
                    }
                    StarFlagFilter::Forbidden => {
                        state.dir_compat = DirFilterCompat::Forbidden;
                        state.scope.forbid_executable()
                    }
                };
            Ok(state)
        } else if key == val_const::KW_READABLE {
            state.scope =
                match PathArgsView(self.0).parse_flag_arg(val_idx, val_const::KW_READABLE)? {
                    StarFlagFilter::Any => state.scope,
                    StarFlagFilter::Required => {
                        state.dir_compat = DirFilterCompat::Forbidden;
                        state.scope.require_readable()
                    }
                    StarFlagFilter::Forbidden => {
                        state.dir_compat = DirFilterCompat::Forbidden;
                        state.scope.forbid_readable()
                    }
                };
            Ok(state)
        } else if key == val_const::KW_PATH_MATCHES {
            self.stream_path_regexes(state, val_idx, budget)
        } else {
            self.stream_str_option(state, key, val_idx, budget)
        }
    }
}
