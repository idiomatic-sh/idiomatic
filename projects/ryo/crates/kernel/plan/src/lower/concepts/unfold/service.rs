//! Unfolding of 1-to-1 unfiltered `Select(Base, ..., Every)` projections directly onto `Base`.
use super::interface::UnfoldServicePort;
use crate::expansion::types::PlanRelation;
use crate::expansion::types::Steps;
use crate::lower::concepts::canonical::interface::ProjectionColumnsServicePort;
use crate::lower::concepts::unfold::types::BaseProj;
use crate::lower::types::ProjectedColumns;
use instrumentation::Instruments;
use rustc_hash::{FxHashMap, FxHashSet};
use ryo_operators::compare::types::PlanExpression;
use ryo_operators::compare::types::SourceAlias;
use ryo_operators::operands::types::CountMark;
use ryo_operators::operands::types::ProbeMark;
use ryo_operators::operands::types::RowCondition;
use ryo_operators::operands::types::SelectItem;
use ryo_operators::operands::types::SelectedColumns;
use ryo_operators::operator_catalog::types::OperatorCall;
use ryo_operators::steps::types::StepNumber;
use ryo_table::table::types::ColumnName;
use ryo_table::table::types::Count;
use ryo_table::table::types::NameText;
use ryo_tree::tree_read::types::Presence;

/// Collect all 1-to-1 unfiltered `Select(Base, ..., Every)` projections eligible for unfolding.
fn collect_base_projections(
    steps: &Steps,
    relations: &[PlanRelation],
    unique_keys: &[Option<NameText<'static>>],
) -> FxHashMap<StepNumber, BaseProj> {
    let mut base_projs: FxHashMap<StepNumber, BaseProj> = FxHashMap::default();
    for (step_idx, call) in steps.as_ref().calls.iter().enumerate() {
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
        let SelectedColumns::Items(shared) = &mid.columns else {
            continue;
        };
        let Some(src) = mid.sources.first() else {
            continue;
        };
        let Some(OperatorCall::Base(rel_input)) = steps.as_ref().calls.get(usize::from(src.step))
        else {
            continue;
        };
        let rel_idx = usize::try_from(u32::from(*rel_input)).unwrap_or(usize::MAX);
        let Some(plan_rel) = relations.get(rel_idx) else {
            continue;
        };
        let base_cols = plan_rel.shape.as_ref();
        let items = shared.as_ref();
        let mut col_map: FxHashMap<ColumnName, ColumnName> = FxHashMap::default();
        let mut seen_src: FxHashSet<ColumnName> = FxHashSet::default();
        let mut valid = true;
        for item in items {
            let PlanExpression::Column(col) = &item.value else {
                valid = false;
                break;
            };
            if (col.alias != SourceAlias::Unwritten && col.alias != src.alias)
                || !base_cols.iter().any(|field| field.name == col.column)
            {
                valid = false;
                break;
            }
            if !seen_src.insert(col.column.clone())
                || col_map
                    .insert(item.name.clone(), col.column.clone())
                    .is_some()
            {
                valid = false;
                break;
            }
        }
        if !valid || col_map.is_empty() {
            continue;
        }
        let base_width = base_cols.len();
        let full_width = if items.len() == base_width {
            Presence::Present
        } else {
            Presence::Absent
        };
        let unique_key = unique_keys.get(rel_idx).copied().flatten();
        let preserves_key = unique_key.is_some_and(|key| {
            let key_str: &str = key.into();
            items.iter().any(|item| {
                matches!(
                    &item.value,
                    PlanExpression::Column(col) if col.column.as_ref() == key_str
                )
            })
        });
        if full_width == Presence::Absent && !preserves_key {
            continue;
        }
        let _prev = base_projs.insert(
            StepNumber::from(step_idx),
            BaseProj {
                base_step: src.step,
                col_map: ProjectedColumns(col_map),
                mid_width: Count::from(items.len()),
                full_width,
                unique_key,
            },
        );
    }
    base_projs
}

/// Unfold one-to-one projections before interning each batch of steps.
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
    /// Unfold single-source `Select` steps reading an unfiltered 1-to-1 `Select(Base, ..., Every)`
    /// projection so filtered scans read `Base` directly (eliminating dead unfiltered projections and
    /// enabling cross-rule CSE across direct-base and helper-projected queries).
    fn unfold_base_projections(
        &self,
        steps: &mut Steps,
        relations: &[PlanRelation],
        unique_keys: &[Option<NameText<'static>>],
    ) {
        let point = concat!(module_path!(), stringify!(::unfold_base_projections)).into();
        self.instruments.measure(point, || {
            let base_projs = collect_base_projections(steps, relations, unique_keys);
            if base_projs.is_empty() {
                return;
            }
            let total = steps.as_ref().calls.len();
            let inner = steps.as_mut();
            for step_idx in 0..total {
                let Some(OperatorCall::Select(select)) = inner.calls.get(step_idx) else {
                    continue;
                };
                if select.sources.len() != 1_usize
                    || select.probe != ProbeMark::Unmarked
                    || select.count != CountMark::Unmarked
                {
                    continue;
                }
                let Some(src) = select.sources.first() else {
                    continue;
                };
                let mid_step = src.step;
                let mid_idx = usize::from(mid_step);
                let Some(proj) = base_projs.get(&mid_step) else {
                    continue;
                };
                let SelectedColumns::Items(shared) = &select.columns else {
                    continue;
                };
                let items = shared.as_ref();
                let cols_valid = self.normalization.projected_columns(select, &proj.col_map);
                if cols_valid == Presence::Absent {
                    continue;
                }
                let preserves_unique = proj.unique_key.is_some_and(|key| {
                    let key_str: &str = key.into();
                    items.iter().any(|item| {
                        matches!(
                            &item.value,
                            PlanExpression::Column(col)
                                if proj
                                    .col_map.0
                                    .get(&col.column)
                                    .is_some_and(|base_col| base_col.as_ref() == key_str)
                        )
                    })
                });
                let multiplicity_safe = proj.full_width == Presence::Present
                    || preserves_unique
                    || items.len() < usize::from(proj.mid_width);
                if !multiplicity_safe {
                    continue;
                }

                let new_items: Vec<SelectItem> = items
                    .iter()
                    .map(|item| SelectItem {
                        name: item.name.clone(),
                        value: self
                            .normalization
                            .rewrite_expr_columns(&item.value, &proj.col_map),
                    })
                    .collect();
                let new_condition = match &select.condition {
                    RowCondition::Every => RowCondition::Every,
                    RowCondition::Tested(cond) => RowCondition::Tested(
                        self.normalization
                            .rewrite_expr_columns(cond.as_ref(), &proj.col_map)
                            .into(),
                    ),
                };
                let mut updated = select.clone();
                if let Some(updated_src) = updated.sources.first_mut() {
                    updated_src.step = proj.base_step;
                }
                updated.columns = SelectedColumns::Items(new_items.into());
                updated.condition = new_condition;
                if let Some(slot) = inner.calls.get_mut(step_idx) {
                    *slot = OperatorCall::Select(updated);
                }
                let step_num = StepNumber::from(step_idx);
                if let Some(ins) = inner.inputs.get_mut(step_idx) {
                    *ins = vec![proj.base_step];
                }
                if let Some(old_readers) = inner.readers.get_mut(mid_idx) {
                    old_readers.retain(|&reader| reader != step_num);
                }
                if let Some(new_readers) = inner.readers.get_mut(usize::from(proj.base_step))
                    && !new_readers.contains(&step_num)
                {
                    new_readers.push(step_num);
                }
            }
        });
    }
}
