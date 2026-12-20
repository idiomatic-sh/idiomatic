//! Unfolding of 1-to-1 base projections, view predicate pushdown, and join reassociation.
mod exprs;
mod op_unfold;
mod reassociate;
mod reassociate_filter;
mod reassociate_plan;
mod reassociate_views;
mod select_unfold;
mod view_pushdown;
mod view_pushdown_collect;

use super::interface::UnfoldServicePort;
use crate::expansion::types::PlanRelation;
use crate::expansion::types::Steps;
use crate::lower::concepts::canonical::interface::ProjectionColumnsServicePort;
use crate::lower::concepts::unfold::types::{BaseProj, IdentityStatus, UniqueKey};
use crate::lower::types::MergeKeys;
use crate::lower::types::ProjectedColumns;
use instrumentation::Instruments;
use rustc_hash::{FxHashMap, FxHashSet};
use ryo_operators::compare::types::PlanExpression;
use ryo_operators::compare::types::SourceAlias;
use ryo_operators::operands::types::CountMark;
use ryo_operators::operands::types::ProbeMark;
use ryo_operators::operands::types::RowCondition;
use ryo_operators::operands::types::SelectedColumns;
use ryo_operators::operator_catalog::types::OperatorCall;
use ryo_operators::operator_catalog::types::SelectArguments;
use ryo_operators::steps::types::StepNumber;
use ryo_table::table::types::ColumnName;
use ryo_table::table::types::Count;
use ryo_table::table::types::ShapeColumn;
use ryo_tree::tree_read::types::Presence;

/// Whether a projection reads a `Base` step directly or chains through an earlier `BaseProj`.
enum UpstreamColumns<'a> {
    /// Reads the `Base` step directly.
    DirectBase,
    /// Reads an already-collected `BaseProj` with this column mapping.
    Chained(&'a ProjectedColumns),
}

/// Underlying base relation resolved for a `Select(Base, ..., Every)` or transitive chain.
struct BaseOrigin<'a> {
    /// Underlying `Base` step.
    base_step: StepNumber,
    /// Index of the relation in `Plan::relations`.
    rel_idx: usize,
    /// Admitted base columns.
    base_cols: &'a [ShapeColumn],
    /// Unique key column of the underlying relation.
    unique_key: UniqueKey,
    /// Upstream column source when reading directly or chaining through a prior `BaseProj`.
    upstream: UpstreamColumns<'a>,
}

/// Resolve the underlying `BaseOrigin` for `src_step` if it is a `Base` or already a `BaseProj`.
fn resolve_base_origin<'a>(
    steps: &Steps,
    relations: &'a [PlanRelation],
    unique_keys: &MergeKeys,
    base_projs: &'a FxHashMap<StepNumber, BaseProj>,
    src_step: StepNumber,
) -> Option<BaseOrigin<'a>> {
    if let Some(OperatorCall::Base(rel_input)) = steps.0.calls.get(usize::from(src_step)) {
        let rel_idx = usize::try_from(u32::from(*rel_input)).unwrap_or(usize::MAX);
        let plan_rel = relations.get(rel_idx)?;
        let unique_key = UniqueKey::lookup(unique_keys, rel_idx);
        return Some(BaseOrigin {
            base_step: src_step,
            rel_idx,
            base_cols: plan_rel.shape.as_ref(),
            unique_key,
            upstream: UpstreamColumns::DirectBase,
        });
    }
    let parent = base_projs.get(&src_step)?;
    let rel_idx = usize::from(parent.relation_index);
    let plan_rel = relations.get(rel_idx)?;
    Some(BaseOrigin {
        base_step: parent.base_step,
        rel_idx,
        base_cols: plan_rel.shape.as_ref(),
        unique_key: parent.unique_key,
        upstream: UpstreamColumns::Chained(&parent.col_map),
    })
}

/// Inspect one single-source `Select` and build its [`BaseProj`] summary when 1-to-1 with `Base`.
fn build_base_proj(mid: &SelectArguments, origin: &BaseOrigin<'_>) -> Option<BaseProj> {
    let src = mid.sources.first()?;
    let base_cols = origin.base_cols;
    let mut col_map: FxHashMap<ColumnName, ColumnName> = FxHashMap::default();
    let mut seen_base: FxHashSet<ColumnName> = FxHashSet::default();
    let mut strict_identity = Presence::Present;
    let mid_width: usize;

    match &mid.columns {
        SelectedColumns::All => {
            if let UpstreamColumns::Chained(upstream) = origin.upstream {
                // Keep exact upstream mapping for `select *` over a prior BaseProj.
                if upstream.0.len() != base_cols.len() {
                    strict_identity = Presence::Absent;
                }
                for field in base_cols {
                    if let Some(mapped) = upstream.0.get(&field.name) {
                        if mapped != &field.name {
                            strict_identity = Presence::Absent;
                        }
                        if !seen_base.insert(mapped.clone()) {
                            return None;
                        }
                        let _prev = col_map.insert(field.name.clone(), mapped.clone());
                    }
                }
                if col_map.len() != upstream.0.len() {
                    return None;
                }
                mid_width = col_map.len();
            } else {
                for field in base_cols {
                    let _seen = seen_base.insert(field.name.clone());
                    let _prev = col_map.insert(field.name.clone(), field.name.clone());
                }
                mid_width = base_cols.len();
            }
        }
        SelectedColumns::Items(shared) => {
            let items = shared.as_ref();
            mid_width = items.len();
            if items.len() != base_cols.len() {
                strict_identity = Presence::Absent;
            }
            for (pos, item) in items.iter().enumerate() {
                let PlanExpression::Column(col) = &item.value else {
                    return None;
                };
                if col.alias != SourceAlias::Unwritten && col.alias != src.alias {
                    return None;
                }
                let base_col = if let UpstreamColumns::Chained(upstream) = origin.upstream {
                    upstream.0.get(&col.column)?.clone()
                } else if base_cols.iter().any(|field| field.name == col.column) {
                    col.column.clone()
                } else {
                    return None;
                };
                if strict_identity == Presence::Present
                    && base_cols
                        .get(pos)
                        .is_none_or(|field| field.name != item.name || field.name != base_col)
                {
                    strict_identity = Presence::Absent;
                }
                if !seen_base.insert(base_col.clone())
                    || col_map.insert(item.name.clone(), base_col).is_some()
                {
                    return None;
                }
            }
        }
    }

    if col_map.is_empty() {
        return None;
    }
    let full_width = if mid_width == base_cols.len() {
        Presence::Present
    } else {
        Presence::Absent
    };
    let preserves_key = origin
        .unique_key
        .as_str()
        .is_some_and(|key_str| seen_base.contains(&ColumnName::from(key_str.to_owned())));
    if full_width == Presence::Absent && !preserves_key {
        return None;
    }
    let identity = if strict_identity == Presence::Present && full_width == Presence::Present {
        IdentityStatus::StrictIdentity
    } else {
        IdentityStatus::Projected
    };
    Some(BaseProj {
        base_step: origin.base_step,
        relation_index: Count::from(origin.rel_idx),
        col_map: ProjectedColumns(col_map),
        mid_width: Count::from(mid_width),
        full_width,
        identity,
        unique_key: origin.unique_key,
    })
}

/// Collect all 1-to-1 unfiltered `Select(Base, ..., Every)` projections (including transitive chains).
fn collect_base_projections(
    steps: &Steps,
    relations: &[PlanRelation],
    unique_keys: &MergeKeys,
) -> FxHashMap<StepNumber, BaseProj> {
    let mut base_projs: FxHashMap<StepNumber, BaseProj> = FxHashMap::default();
    loop {
        let mut added = Presence::Absent;
        for (step_idx, call) in steps.0.calls.iter().enumerate() {
            let step_num = StepNumber::from(step_idx);
            if base_projs.contains_key(&step_num) {
                continue;
            }
            let OperatorCall::Select(mid) = call else {
                continue;
            };
            if mid.sources.len() != 1_usize
                || mid.probe != ProbeMark::Unmarked
                || mid.count != CountMark::Unmarked
                || !matches!(mid.condition, RowCondition::Every)
            {
                continue;
            }
            let Some(src) = mid.sources.first() else {
                continue;
            };
            let Some(origin) =
                resolve_base_origin(steps, relations, unique_keys, &base_projs, src.step)
            else {
                continue;
            };
            if let Some(proj) = build_base_proj(mid, &origin) {
                let _prev = base_projs.insert(step_num, proj);
                added = Presence::Present;
            }
        }
        if added == Presence::Absent {
            break;
        }
    }
    base_projs
}

/// Unfold one-to-one projections, push filters into broad base joins, and reassociate tree joins.
#[derive(Debug)]
pub(super) struct UnfoldService<I, N> {
    /// Shared with the lowering service.
    instruments: I,
    /// Normalization operations required by this pass.
    normalization: N,
}

impl<I: Instruments, N: ProjectionColumnsServicePort> UnfoldService<I, N> {
    /// Bind the recorder and normalization contract for this pass.
    pub(super) const fn new(instruments: I, normalization: N) -> Self {
        Self {
            instruments,
            normalization,
        }
    }
}

impl<I: Instruments, N: ProjectionColumnsServicePort> UnfoldServicePort for UnfoldService<I, N> {
    /// Unfold 1-to-1 base projections, push selective filters into broad `Base ⋈ Base` views, and
    /// reassociate `T ⋈ (Base1 ⋈ Base2)` joins into native-keyed probes.
    fn unfold_base_projections(
        &self,
        steps: &mut Steps,
        relations: &[PlanRelation],
        unique_keys: &MergeKeys,
    ) {
        let point = concat!(module_path!(), stringify!(::unfold_base_projections)).into();
        self.instruments.measure(point, || {
            let base_projs = collect_base_projections(steps, relations, unique_keys);
            if !base_projs.is_empty() {
                select_unfold::unfold_consumers(steps, relations, &base_projs, &self.normalization);
            }
            view_pushdown::pushdown_into_base_joins(steps, relations, unique_keys);
            reassociate::reassociate_base_joins(steps, relations, unique_keys);
        });
    }
}
