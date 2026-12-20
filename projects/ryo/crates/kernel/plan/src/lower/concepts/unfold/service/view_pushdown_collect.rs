//! Discovery of broad two-source `Base ⋈ Base` views eligible for single-source filter pushdown.

use super::exprs::{
    alias_matches, classify_single_side_conjunct, expr_purity, flatten_and, is_per_file_base,
};
use crate::expansion::types::{PlanRelation, Steps};
use crate::lower::concepts::unfold::types::{
    BaseJoinView, FilterKind, FilterPurity, LocalityStatus, UniqueKey, ViewColumnOrigin, ViewSide,
};
use crate::lower::types::MergeKeys;
use rustc_hash::FxHashMap;
use ryo_operators::compare::types::{Comparator, PlanExpression, SourceAlias};
use ryo_operators::operands::types::{
    CountMark, ProbeMark, RowCondition, SelectItem, SelectedColumns,
};
use ryo_operators::operator_catalog::types::{OperatorCall, SelectArguments};
use ryo_operators::steps::types::StepNumber;
use ryo_table::table::types::ColumnName;
use ryo_tree::tree_read::types::Presence;

/// Which side(s) of a two-source `Select` a conjunct references.
#[derive(Clone, Copy, PartialEq, Eq)]
enum ConjunctSides {
    /// No column references.
    Constant,
    /// Only left source columns.
    LeftOnly,
    /// Only right source columns.
    RightOnly,
    /// Both left and right source columns.
    Both,
    /// Unrecognized alias.
    Other,
}

/// Classify which source aliases `expr` mentions inside a two-source `Select`.
fn classify_conjunct_sides(
    expr: &PlanExpression,
    left_alias: &SourceAlias,
    right_alias: &SourceAlias,
) -> ConjunctSides {
    let mut has_left = Presence::Absent;
    let mut has_right = Presence::Absent;
    let mut unknown = Presence::Absent;
    let mut stack = vec![expr];
    while let Some(node) = stack.pop() {
        match node {
            PlanExpression::Column(col) => {
                if alias_matches(&col.alias, left_alias) == Presence::Present {
                    has_left = Presence::Present;
                } else if alias_matches(&col.alias, right_alias) == Presence::Present {
                    has_right = Presence::Present;
                } else {
                    unknown = Presence::Present;
                }
            }
            PlanExpression::Not(inner) => stack.push(inner),
            PlanExpression::And(pair)
            | PlanExpression::Or(pair)
            | PlanExpression::In(pair)
            | PlanExpression::NotIn(pair) => {
                stack.push(&pair.left);
                stack.push(&pair.right);
            }
            PlanExpression::Compare(cmp) => {
                stack.push(&cmp.left);
                stack.push(&cmp.right);
            }
            PlanExpression::List(items) => stack.extend(items),
            PlanExpression::Call(call) => stack.extend(&call.arguments),
            PlanExpression::Literal(_) | PlanExpression::Number(_) => {}
        }
    }
    if unknown == Presence::Present {
        ConjunctSides::Other
    } else {
        match (has_left, has_right) {
            (Presence::Absent, Presence::Absent) => ConjunctSides::Constant,
            (Presence::Present, Presence::Absent) => ConjunctSides::LeftOnly,
            (Presence::Absent, Presence::Present) => ConjunctSides::RightOnly,
            (Presence::Present, Presence::Present) => ConjunctSides::Both,
        }
    }
}

/// Summary of equijoin keys and single-side positive filters on a `Base ⋈ Base` view.
struct ViewPredicateSummary {
    /// Equijoin targets the left side's unique key.
    eq_on_left_key: Presence,
    /// Equijoin targets the right side's unique key.
    eq_on_right_key: Presence,
    /// Left side has a positive single-side literal filter.
    left_positive: Presence,
    /// Right side has a positive single-side literal filter.
    right_positive: Presence,
}

/// Inspect `cond` conjuncts of a two-source `Base ⋈ Base` view.
fn summarize_view_predicate(
    cond: &PlanExpression,
    left_alias: &SourceAlias,
    right_alias: &SourceAlias,
    left_key: UniqueKey,
    right_key: UniqueKey,
) -> ViewPredicateSummary {
    let mut terms = Vec::new();
    flatten_and(cond, &mut terms);
    let mut eq_on_left_key = Presence::Absent;
    let mut eq_on_right_key = Presence::Absent;
    let mut left_positive = Presence::Absent;
    let mut right_positive = Presence::Absent;
    for term in terms {
        if let PlanExpression::Compare(cmp) = term
            && cmp.comparator == Comparator::Equal
            && let (PlanExpression::Column(lhs), PlanExpression::Column(rhs)) =
                (cmp.left.as_ref(), cmp.right.as_ref())
        {
            let pair = if alias_matches(&lhs.alias, left_alias) == Presence::Present
                && alias_matches(&rhs.alias, right_alias) == Presence::Present
            {
                Some((&lhs.column, &rhs.column))
            } else if alias_matches(&rhs.alias, left_alias) == Presence::Present
                && alias_matches(&lhs.alias, right_alias) == Presence::Present
            {
                Some((&rhs.column, &lhs.column))
            } else {
                None
            };
            if let Some((left_col, right_col)) = pair {
                if left_key.as_str() == Some(left_col.as_ref()) {
                    eq_on_left_key = Presence::Present;
                }
                if right_key.as_str() == Some(right_col.as_ref()) {
                    eq_on_right_key = Presence::Present;
                }
            }
        }
        match classify_conjunct_sides(term, left_alias, right_alias) {
            ConjunctSides::LeftOnly
                if classify_single_side_conjunct(term) == FilterKind::Positive =>
            {
                left_positive = Presence::Present;
            }
            ConjunctSides::RightOnly
                if classify_single_side_conjunct(term) == FilterKind::Positive =>
            {
                right_positive = Presence::Present;
            }
            ConjunctSides::Constant
            | ConjunctSides::LeftOnly
            | ConjunctSides::RightOnly
            | ConjunctSides::Both
            | ConjunctSides::Other => {}
        }
    }
    ViewPredicateSummary {
        eq_on_left_key,
        eq_on_right_key,
        left_positive,
        right_positive,
    }
}

/// Reports whether `relation` has a `kind` column in its admitted shape.
fn has_kind_column(relation: &PlanRelation) -> Presence {
    if relation
        .shape
        .as_ref()
        .iter()
        .any(|field| field.name.as_ref() == "kind")
    {
        Presence::Present
    } else {
        Presence::Absent
    }
}

/// Extracted column provenance and unique-key retention flags for a `Base ⋈ Base` view.
struct BaseViewColumns {
    /// Mapping from view output name to `(side, base_column)`.
    col_map: FxHashMap<ColumnName, ViewColumnOrigin>,
    /// Whether the view retains the left base's unique key.
    keeps_left_key: Presence,
    /// Whether the view retains the right base's unique key.
    keeps_right_key: Presence,
}

/// Map simple projected columns of a two-source `Base ⋈ Base` view onto their base sides.
fn extract_base_view_columns(
    items: &[SelectItem],
    left_alias: &SourceAlias,
    right_alias: &SourceAlias,
    left_key: UniqueKey,
    right_key: UniqueKey,
) -> Option<BaseViewColumns> {
    let mut col_map: FxHashMap<ColumnName, ViewColumnOrigin> = FxHashMap::default();
    let mut keeps_left_key = Presence::Absent;
    let mut keeps_right_key = Presence::Absent;
    for item in items {
        let PlanExpression::Column(col) = &item.value else {
            return None;
        };
        let side = if col.alias == *left_alias {
            if left_key.as_str() == Some(col.column.as_ref()) {
                keeps_left_key = Presence::Present;
            }
            ViewSide::Left
        } else if col.alias == *right_alias {
            if right_key.as_str() == Some(col.column.as_ref()) {
                keeps_right_key = Presence::Present;
            }
            ViewSide::Right
        } else {
            return None;
        };
        if col_map
            .insert(
                item.name.clone(),
                ViewColumnOrigin {
                    side,
                    column: col.column.clone(),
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
    Some(BaseViewColumns {
        col_map,
        keeps_left_key,
        keeps_right_key,
    })
}

/// Resolved per-file native base metadata for one side of a `Base ⋈ Base` view.
struct ResolvedViewBase<'a> {
    /// Admitted relation descriptor.
    relation: &'a PlanRelation,
    /// Native unique key column of the relation.
    unique_key: UniqueKey,
}

/// Resolve one `Base` source of a `Base ⋈ Base` view to its per-file relation and unique key.
fn resolve_view_base<'a>(
    steps: &Steps,
    step: StepNumber,
    relations: &'a [PlanRelation],
    unique_keys: &MergeKeys,
) -> Option<ResolvedViewBase<'a>> {
    if is_per_file_base(steps, step) != LocalityStatus::PerFile {
        return None;
    }
    let Some(OperatorCall::Base(rel_input)) = steps.0.calls.get(usize::from(step)) else {
        return None;
    };
    let rel_idx = usize::try_from(u32::from(*rel_input)).unwrap_or(usize::MAX);
    let relation = relations.get(rel_idx)?;
    let unique_key = UniqueKey::lookup(unique_keys, rel_idx);
    if unique_key == UniqueKey::Absent {
        return None;
    }
    Some(ResolvedViewBase {
        relation,
        unique_key,
    })
}

/// Extract one candidate broad `Base ⋈ Base` view from `mid` if all safety invariants hold.
fn extract_base_join_view(
    steps: &Steps,
    mid: &SelectArguments,
    relations: &[PlanRelation],
    unique_keys: &MergeKeys,
) -> Option<BaseJoinView> {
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
    let left_base = resolve_view_base(steps, left_src.step, relations, unique_keys)?;
    let right_base = resolve_view_base(steps, right_src.step, relations, unique_keys)?;
    let (RowCondition::Tested(cond), SelectedColumns::Items(shared_items)) =
        (&mid.condition, &mid.columns)
    else {
        return None;
    };
    if expr_purity(cond.as_ref()) != FilterPurity::Pure {
        return None;
    }
    let cols = extract_base_view_columns(
        shared_items.as_ref(),
        &left_src.alias,
        &right_src.alias,
        left_base.unique_key,
        right_base.unique_key,
    )?;
    let summary = summarize_view_predicate(
        cond.as_ref(),
        &left_src.alias,
        &right_src.alias,
        left_base.unique_key,
        right_base.unique_key,
    );
    let has_any_positive_filter = if summary.left_positive == Presence::Present
        || summary.right_positive == Presence::Present
    {
        Presence::Present
    } else {
        Presence::Absent
    };
    let left_unfiltered_kind = if has_kind_column(left_base.relation) == Presence::Present
        && summary.left_positive == Presence::Absent
    {
        Presence::Present
    } else {
        Presence::Absent
    };
    let right_unfiltered_kind = if has_kind_column(right_base.relation) == Presence::Present
        && summary.right_positive == Presence::Absent
    {
        Presence::Present
    } else {
        Presence::Absent
    };
    if has_any_positive_filter == Presence::Present
        && left_unfiltered_kind == Presence::Absent
        && right_unfiltered_kind == Presence::Absent
    {
        return None;
    }
    let preserves_unique_key = if (summary.eq_on_right_key == Presence::Present
        && cols.keeps_left_key == Presence::Present)
        || (summary.eq_on_left_key == Presence::Present
            && cols.keeps_right_key == Presence::Present)
    {
        Presence::Present
    } else {
        Presence::Absent
    };
    Some(BaseJoinView {
        left_step: left_src.step,
        right_step: right_src.step,
        left_alias: left_src.alias.clone(),
        right_alias: right_src.alias.clone(),
        left_key: left_base.unique_key,
        right_key: right_base.unique_key,
        col_map: cols.col_map,
        condition: cond.as_ref().clone(),
        eq_on_right_key: summary.eq_on_right_key,
        eq_on_left_key: summary.eq_on_left_key,
        preserves_unique_key,
        has_any_positive_filter,
        left_unfiltered_kind,
        right_unfiltered_kind,
    })
}

/// Collect all broad `Base ⋈ Base` views eligible for single-source filter pushdown.
pub(super) fn collect_base_join_views(
    steps: &Steps,
    relations: &[PlanRelation],
    unique_keys: &MergeKeys,
) -> FxHashMap<StepNumber, BaseJoinView> {
    let mut views: FxHashMap<StepNumber, BaseJoinView> = FxHashMap::default();
    for (step_idx, call) in steps.0.calls.iter().enumerate() {
        let OperatorCall::Select(mid) = call else {
            continue;
        };
        if let Some(view) = extract_base_join_view(steps, mid, relations, unique_keys) {
            let _prev = views.insert(StepNumber::from(step_idx), view);
        }
    }
    views
}
