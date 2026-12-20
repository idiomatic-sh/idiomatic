//! Discovery of broad per-file `A ⋈ B` views eligible for join reassociation.

use super::exprs::{
    all_expr_cols, expr_purity, flatten_and, is_negative_only_filter, is_per_file_base,
    map_expr_cols,
};
use crate::expansion::types::{PlanRelation, Steps};
use crate::lower::concepts::unfold::types::{
    BroadBaseInput, EquijoinBridge, FilterPurity, LocalityStatus, ReassocView, UniqueKey,
    ViewColumnOrigin, ViewSide,
};
use crate::lower::types::{MergeKeys, ProjectedColumns};
use rustc_hash::{FxHashMap, FxHashSet};
use ryo_operators::compare::types::{
    AliasName, Comparator, ExpressionColumn, PlanExpression, SourceAlias,
};
use ryo_operators::operands::types::{CountMark, ProbeMark, RowCondition, SelectedColumns};
use ryo_operators::operator_catalog::types::{OperatorCall, SelectArguments};
use ryo_operators::steps::types::StepNumber;
use ryo_table::table::types::{ColumnName, Count};
use ryo_tree::tree_read::types::Presence;

/// Canonical alias for the view's left native base during reassociation.
pub(super) const ALIAS_LEFT: &str = "$l";
/// Canonical alias for the view's right native base during reassociation.
pub(super) const ALIAS_RIGHT: &str = "$r";

/// Reports whether `col_name` is a native tree probe key supported by `NativeKeyed`.
pub(super) fn is_native_probe_key(col_name: &str) -> Presence {
    if matches!(col_name, "id" | "parent" | "child" | "span") {
        Presence::Present
    } else {
        Presence::Absent
    }
}

/// Collect all broad views eligible for join reassociation.
pub(super) fn collect_reassoc_views(
    steps: &Steps,
    relations: &[PlanRelation],
    unique_keys: &MergeKeys,
) -> FxHashMap<StepNumber, ReassocView> {
    let mut views: FxHashMap<StepNumber, ReassocView> = FxHashMap::default();
    for (step_idx, call) in steps.0.calls.iter().enumerate() {
        let OperatorCall::Select(mid) = call else {
            continue;
        };
        if let Some(view) = extract_reassoc_view(steps, mid, relations, unique_keys) {
            let _prev = views.insert(StepNumber::from(step_idx), view);
        }
    }
    views
}

/// Resolve one input of a view to a native per-file `Base` (directly or through a weak negative filter).
fn resolve_broad_base(
    steps: &Steps,
    step: StepNumber,
    relations: &[PlanRelation],
    unique_keys: &MergeKeys,
) -> Option<BroadBaseInput> {
    let call = steps.0.calls.get(usize::from(step))?;
    match call {
        OperatorCall::Base(rel_input) => {
            if is_per_file_base(steps, step) != LocalityStatus::PerFile {
                return None;
            }
            let rel_idx = usize::try_from(u32::from(*rel_input)).unwrap_or(usize::MAX);
            let plan_rel = relations.get(rel_idx)?;
            let unique_key = UniqueKey::lookup(unique_keys, rel_idx);
            if unique_key == UniqueKey::Absent {
                return None;
            }
            let mut col_map = FxHashMap::default();
            for field in plan_rel.shape.as_ref() {
                let _prev = col_map.insert(field.name.clone(), field.name.clone());
            }
            Some(BroadBaseInput {
                base_step: step,
                rel_index: Count::from(rel_idx),
                unique_key,
                col_map: ProjectedColumns(col_map),
                extra_condition: RowCondition::Every,
            })
        }
        OperatorCall::Select(sel) => resolve_weak_filtered_base(steps, sel, relations, unique_keys),
        OperatorCall::Antijoin(_)
        | OperatorCall::AsOf(_)
        | OperatorCall::Axis(_)
        | OperatorCall::Capture(_)
        | OperatorCall::Closure(_)
        | OperatorCall::Cycles(_)
        | OperatorCall::Difference(_)
        | OperatorCall::Extend(_)
        | OperatorCall::FitsRendered(_)
        | OperatorCall::Follow(_)
        | OperatorCall::GroupCount(_)
        | OperatorCall::GroupDigest(_)
        | OperatorCall::GroupMax(_)
        | OperatorCall::GroupMin(_)
        | OperatorCall::GroupOrdinal(_)
        | OperatorCall::Intersection(_)
        | OperatorCall::Order(_)
        | OperatorCall::OrderedDfs(_)
        | OperatorCall::OrderedMatch(_)
        | OperatorCall::Prefixes(_)
        | OperatorCall::Project(_)
        | OperatorCall::Rank(_)
        | OperatorCall::RenderSyntax(_)
        | OperatorCall::Replace(_)
        | OperatorCall::Rows(_)
        | OperatorCall::SourceMatches(_)
        | OperatorCall::SpanBetween(_)
        | OperatorCall::SpanBounds(_)
        | OperatorCall::SubtreeClass(_)
        | OperatorCall::Union(_)
        | OperatorCall::Words(_)
        | OperatorCall::Worklist(_) => None,
    }
}

/// Resolve a 1-to-1 single-source `Select(Base, Items, Tested(negative_only))` wrapper.
fn resolve_weak_filtered_base(
    steps: &Steps,
    sel: &SelectArguments,
    relations: &[PlanRelation],
    unique_keys: &MergeKeys,
) -> Option<BroadBaseInput> {
    if sel.probe != ProbeMark::Unmarked || sel.count != CountMark::Unmarked {
        return None;
    }
    let [src] = sel.sources.as_slice() else {
        return None;
    };
    if is_per_file_base(steps, src.step) != LocalityStatus::PerFile {
        return None;
    }
    let Some(OperatorCall::Base(rel_input)) = steps.0.calls.get(usize::from(src.step)) else {
        return None;
    };
    let rel_idx = usize::try_from(u32::from(*rel_input)).unwrap_or(usize::MAX);
    let plan_rel = relations.get(rel_idx)?;
    let base_cols = plan_rel.shape.as_ref();
    let unique_key = UniqueKey::lookup(unique_keys, rel_idx);
    if unique_key == UniqueKey::Absent {
        return None;
    }
    let (RowCondition::Tested(cond), SelectedColumns::Items(shared_items)) =
        (&sel.condition, &sel.columns)
    else {
        return None;
    };
    if expr_purity(cond.as_ref()) != FilterPurity::Pure
        || is_negative_only_filter(cond.as_ref()) != Presence::Present
    {
        return None;
    }
    let cond_valid = all_expr_cols(cond.as_ref(), &|col| {
        let alias_ok = col.alias == SourceAlias::Unwritten || col.alias == src.alias;
        if alias_ok && base_cols.iter().any(|field| field.name == col.column) {
            Presence::Present
        } else {
            Presence::Absent
        }
    });
    if cond_valid == Presence::Absent {
        return None;
    }
    let mut col_map: FxHashMap<ColumnName, ColumnName> = FxHashMap::default();
    let mut seen_src: FxHashSet<ColumnName> = FxHashSet::default();
    let mut keeps_key = Presence::Absent;
    for item in shared_items.as_ref() {
        let PlanExpression::Column(col) = &item.value else {
            return None;
        };
        if (col.alias != SourceAlias::Unwritten && col.alias != src.alias)
            || !base_cols.iter().any(|field| field.name == col.column)
        {
            return None;
        }
        if !seen_src.insert(col.column.clone())
            || col_map
                .insert(item.name.clone(), col.column.clone())
                .is_some()
        {
            return None;
        }
        if unique_key.as_str() == Some(col.column.as_ref()) {
            keeps_key = Presence::Present;
        }
    }
    if col_map.is_empty() || (col_map.len() < base_cols.len() && keeps_key == Presence::Absent) {
        return None;
    }
    Some(BroadBaseInput {
        base_step: src.step,
        rel_index: Count::from(rel_idx),
        unique_key,
        col_map: ProjectedColumns(col_map),
        extra_condition: RowCondition::Tested(cond.clone()),
    })
}

/// Output column retaining a base side's unique key, if projected by the view.
enum KeyOutput {
    /// View projects the base unique key under this column name.
    Named(ColumnName),
    /// View does not project this side's unique key.
    Absent,
}

/// Extracted view column provenance and unique-key retention summary.
struct ExtractedViewColumns {
    /// Mapping from view output column name to `(side, base_column)`.
    col_map: FxHashMap<ColumnName, ViewColumnOrigin>,
    /// Output column name retaining the left base's unique key, if present.
    left_key_output: KeyOutput,
    /// Output column name retaining the right base's unique key, if present.
    right_key_output: KeyOutput,
}

/// Map simple column items of a two-source view onto their underlying left/right base columns.
fn extract_view_columns(
    items: &[ryo_operators::operands::types::SelectItem],
    left_alias: &SourceAlias,
    right_alias: &SourceAlias,
    left: &BroadBaseInput,
    right: &BroadBaseInput,
) -> Option<ExtractedViewColumns> {
    let mut col_map: FxHashMap<ColumnName, ViewColumnOrigin> = FxHashMap::default();
    let mut left_key_output = KeyOutput::Absent;
    let mut right_key_output = KeyOutput::Absent;
    for item in items {
        let PlanExpression::Column(col) = &item.value else {
            return None;
        };
        let (side, base_col) = if col.alias == *left_alias {
            let mapped = left.col_map.0.get(&col.column)?.clone();
            if left.unique_key.as_str() == Some(mapped.as_ref())
                && matches!(left_key_output, KeyOutput::Absent)
            {
                left_key_output = KeyOutput::Named(item.name.clone());
            }
            (ViewSide::Left, mapped)
        } else if col.alias == *right_alias {
            let mapped = right.col_map.0.get(&col.column)?.clone();
            if right.unique_key.as_str() == Some(mapped.as_ref())
                && matches!(right_key_output, KeyOutput::Absent)
            {
                right_key_output = KeyOutput::Named(item.name.clone());
            }
            (ViewSide::Right, mapped)
        } else {
            return None;
        };
        if col_map
            .insert(
                item.name.clone(),
                ViewColumnOrigin {
                    side,
                    column: base_col,
                },
            )
            .is_some()
        {
            return None;
        }
    }
    if col_map.is_empty() {
        return None;
    }
    Some(ExtractedViewColumns {
        col_map,
        left_key_output,
        right_key_output,
    })
}

/// Parsed equijoin bridge and verified negative-only side predicates for a [`ReassocView`].
struct ParsedViewPredicate {
    /// Conjuncts rewritten to `$l` / `$r` base aliases.
    conjuncts: Vec<PlanExpression>,
    /// Native probe-key equijoin bridge between the two base sides.
    bridge: EquijoinBridge,
    /// Whether an equijoin targets the left base unique key.
    eq_on_left_key: Presence,
    /// Whether an equijoin targets the right base unique key.
    eq_on_right_key: Presence,
}

/// Inspect canonicalized `$l`/`$r` view conjuncts, finding a unique-key equijoin bridge.
fn parse_view_predicate(
    rewritten_cond: &PlanExpression,
    canon_left: &SourceAlias,
    canon_right: &SourceAlias,
    left_key: UniqueKey,
    right_key: UniqueKey,
) -> Option<ParsedViewPredicate> {
    let mut raw_terms = Vec::new();
    flatten_and(rewritten_cond, &mut raw_terms);
    let mut bridge: Option<EquijoinBridge> = None;
    let mut eq_on_left_key = Presence::Absent;
    let mut eq_on_right_key = Presence::Absent;
    let mut conjuncts = Vec::with_capacity(raw_terms.len());
    for term in raw_terms {
        let mut is_equijoin = Presence::Absent;
        if let PlanExpression::Compare(cmp) = term
            && cmp.comparator == Comparator::Equal
            && let (PlanExpression::Column(lhs), PlanExpression::Column(rhs)) =
                (cmp.left.as_ref(), cmp.right.as_ref())
        {
            let pair = if lhs.alias == *canon_left && rhs.alias == *canon_right {
                Some((&lhs.column, &rhs.column))
            } else if rhs.alias == *canon_left && lhs.alias == *canon_right {
                Some((&rhs.column, &lhs.column))
            } else {
                None
            };
            if let Some((left_col, right_col)) = pair {
                is_equijoin = Presence::Present;
                let left_is_key = left_key.as_str() == Some(left_col.as_ref());
                let right_is_key = right_key.as_str() == Some(right_col.as_ref());
                if left_is_key {
                    eq_on_left_key = Presence::Present;
                }
                if right_is_key {
                    eq_on_right_key = Presence::Present;
                }
                if bridge.is_none()
                    && (left_is_key || right_is_key)
                    && is_native_probe_key(left_col.as_ref()) == Presence::Present
                    && is_native_probe_key(right_col.as_ref()) == Presence::Present
                {
                    bridge = Some(EquijoinBridge {
                        left_col: left_col.clone(),
                        right_col: right_col.clone(),
                    });
                }
            }
        }
        if is_equijoin == Presence::Absent && is_negative_only_filter(term) != Presence::Present {
            return None;
        }
        conjuncts.push(term.clone());
    }
    Some(ParsedViewPredicate {
        conjuncts,
        bridge: bridge?,
        eq_on_left_key,
        eq_on_right_key,
    })
}

/// Extract a [`ReassocView`] from a two-source `Select` if it is a broad, key-preserving base join.
fn extract_reassoc_view(
    steps: &Steps,
    mid: &SelectArguments,
    relations: &[PlanRelation],
    unique_keys: &MergeKeys,
) -> Option<ReassocView> {
    if mid.probe != ProbeMark::Unmarked || mid.count != CountMark::Unmarked {
        return None;
    }
    let [left_src, right_src] = mid.sources.as_slice() else {
        return None;
    };
    if left_src.alias == SourceAlias::Unwritten
        || right_src.alias == SourceAlias::Unwritten
        || left_src.alias == right_src.alias
    {
        return None;
    }
    let (RowCondition::Tested(cond), SelectedColumns::Items(shared_items)) =
        (&mid.condition, &mid.columns)
    else {
        return None;
    };
    if expr_purity(cond.as_ref()) != FilterPurity::Pure {
        return None;
    }
    let left = resolve_broad_base(steps, left_src.step, relations, unique_keys)?;
    let right = resolve_broad_base(steps, right_src.step, relations, unique_keys)?;
    let cond_ok = all_expr_cols(cond.as_ref(), &|col| {
        let valid = (col.alias == left_src.alias && left.col_map.0.contains_key(&col.column))
            || (col.alias == right_src.alias && right.col_map.0.contains_key(&col.column));
        if valid {
            Presence::Present
        } else {
            Presence::Absent
        }
    });
    if cond_ok == Presence::Absent {
        return None;
    }
    let cols = extract_view_columns(
        shared_items.as_ref(),
        &left_src.alias,
        &right_src.alias,
        &left,
        &right,
    )?;
    let canon_left = SourceAlias::Written(AliasName::from(ALIAS_LEFT.to_owned()));
    let canon_right = SourceAlias::Written(AliasName::from(ALIAS_RIGHT.to_owned()));
    let rewritten_cond = map_expr_cols(cond.as_ref(), &|col| {
        if col.alias == left_src.alias
            && let Some(base_col) = left.col_map.0.get(&col.column)
        {
            ExpressionColumn {
                column: base_col.clone(),
                alias: canon_left.clone(),
            }
        } else if col.alias == right_src.alias
            && let Some(base_col) = right.col_map.0.get(&col.column)
        {
            ExpressionColumn {
                column: base_col.clone(),
                alias: canon_right.clone(),
            }
        } else {
            col.clone()
        }
    });
    let parsed = parse_view_predicate(
        &rewritten_cond,
        &canon_left,
        &canon_right,
        left.unique_key,
        right.unique_key,
    )?;
    let unique_key_output = if parsed.eq_on_right_key == Presence::Present
        && let KeyOutput::Named(key_col) = cols.left_key_output
    {
        key_col
    } else if parsed.eq_on_left_key == Presence::Present
        && let KeyOutput::Named(key_col) = cols.right_key_output
    {
        key_col
    } else {
        return None;
    };
    Some(ReassocView {
        left,
        right,
        col_map: cols.col_map,
        view_conjuncts: parsed.conjuncts,
        bridge: parsed.bridge,
        unique_key_output,
    })
}
