//! Pure `From` conversions wrapping DSL handles into `Arc`-backed `RyoData` and `CallableTarget`.

use super::super::super::ir_expr::types::{CondVal, ExprVal, SeriesVal};
use super::super::super::ir_handle::types::{
    BranchHandle, QueryHandle, StarBranch, StarCross, StarFlowSelector, StarGlob, StarLang,
    StarReachable, StarSelector, StarSuppression,
};
use super::{
    BranchMethod, CallableTarget, GlobMethod, LangMethod, RyoData, ScalarMethod, SelectorMethod,
};
use ryo::query::select::{Cond, Query};
use std::sync::Arc;

impl From<StarLang> for RyoData {
    fn from(value: StarLang) -> Self {
        Self::Lang(Arc::new(value))
    }
}

impl From<StarGlob> for RyoData {
    fn from(value: StarGlob) -> Self {
        Self::Glob(Arc::new(value))
    }
}

impl From<StarSelector> for RyoData {
    fn from(value: StarSelector) -> Self {
        Self::Selector(Arc::new(value))
    }
}

impl From<StarCross> for RyoData {
    fn from(value: StarCross) -> Self {
        Self::Cross(Arc::new(value))
    }
}

impl From<StarBranch> for RyoData {
    fn from(value: StarBranch) -> Self {
        Self::Branch(BranchHandle::from(value))
    }
}

impl From<BranchHandle> for RyoData {
    fn from(value: BranchHandle) -> Self {
        Self::Branch(value)
    }
}

impl From<StarReachable> for RyoData {
    fn from(value: StarReachable) -> Self {
        Self::Reachable(Arc::new(value))
    }
}

impl From<ExprVal> for RyoData {
    fn from(value: ExprVal) -> Self {
        Self::Expr(Arc::new(value))
    }
}

impl From<SeriesVal> for RyoData {
    fn from(value: SeriesVal) -> Self {
        Self::Series(Arc::new(value))
    }
}

impl From<CondVal> for RyoData {
    fn from(value: CondVal) -> Self {
        Self::Cond(Arc::new(value))
    }
}

impl From<Cond> for RyoData {
    fn from(value: Cond) -> Self {
        Self::Cond(Arc::new(CondVal::from(value)))
    }
}

impl From<Query> for RyoData {
    fn from(value: Query) -> Self {
        Self::Query(QueryHandle::from(value))
    }
}

impl From<StarSuppression> for RyoData {
    fn from(value: StarSuppression) -> Self {
        Self::Suppress(Arc::new(value))
    }
}

impl From<StarFlowSelector> for RyoData {
    fn from(value: StarFlowSelector) -> Self {
        Self::FlowSelector(Arc::new(value))
    }
}

impl From<CallableTarget> for RyoData {
    fn from(value: CallableTarget) -> Self {
        Self::Callable(Arc::new(value))
    }
}

impl From<(ExprVal, ScalarMethod)> for CallableTarget {
    fn from((value, method): (ExprVal, ScalarMethod)) -> Self {
        Self::Scalar(Arc::new(value), method)
    }
}

impl From<(&Arc<StarLang>, LangMethod)> for CallableTarget {
    fn from((lang, method): (&Arc<StarLang>, LangMethod)) -> Self {
        Self::Lang(Arc::clone(lang), method)
    }
}

impl From<(&Arc<StarGlob>, GlobMethod)> for CallableTarget {
    fn from((glob, method): (&Arc<StarGlob>, GlobMethod)) -> Self {
        Self::Glob(Arc::clone(glob), method)
    }
}

impl From<(&Arc<StarSelector>, SelectorMethod)> for CallableTarget {
    fn from((sel, method): (&Arc<StarSelector>, SelectorMethod)) -> Self {
        Self::Selector(Arc::clone(sel), method)
    }
}

impl From<(&Arc<StarCross>, SelectorMethod)> for CallableTarget {
    fn from((cross, method): (&Arc<StarCross>, SelectorMethod)) -> Self {
        Self::Cross(Arc::clone(cross), method)
    }
}

impl From<(&BranchHandle, BranchMethod)> for CallableTarget {
    fn from((branch, method): (&BranchHandle, BranchMethod)) -> Self {
        Self::Branch(branch.clone(), method)
    }
}

impl From<&Arc<StarReachable>> for CallableTarget {
    fn from(reach: &Arc<StarReachable>) -> Self {
        Self::ReachableCount(Arc::clone(reach))
    }
}

impl From<(&Arc<ExprVal>, ScalarMethod)> for CallableTarget {
    fn from((val, method): (&Arc<ExprVal>, ScalarMethod)) -> Self {
        Self::Scalar(Arc::clone(val), method)
    }
}
