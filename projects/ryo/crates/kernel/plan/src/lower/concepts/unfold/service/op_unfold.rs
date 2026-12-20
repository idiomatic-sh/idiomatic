//! Unfolding of 1-to-1 base projections into non-`Select` operators without altering output schemas.

use crate::lower::concepts::unfold::types::{BaseProj, IdentityStatus};
use crate::lower::types::ProjectedColumns;
use rustc_hash::FxHashMap;
use ryo_operators::operands::types::{CountedRows, EdgeKeys, OutputColumn, Side};
use ryo_operators::operator_catalog::types::{
    AntijoinArguments, AsOfArguments, AxisArguments, EdgeArguments, GroupCountArguments,
    OperatorCall, OrderedMatchArguments,
};
use ryo_operators::steps::types::StepNumber;
use ryo_table::table::types::ColumnName;
use ryo_tree::tree_read::types::Presence;

/// Check that every column name in `cols` maps to the identical name in `col_map`.
fn all_identity_columns(cols: &[ColumnName], col_map: &ProjectedColumns) -> Presence {
    if cols
        .iter()
        .all(|col| col_map.0.get(col).is_some_and(|mapped| mapped == col))
    {
        Presence::Present
    } else {
        Presence::Absent
    }
}

/// Rewrite every column name in `cols` through `col_map`, returning `None` if any column is missing.
fn rewrite_column_list(cols: &[ColumnName], col_map: &ProjectedColumns) -> Option<Vec<ColumnName>> {
    let mut out = Vec::with_capacity(cols.len());
    for col in cols {
        let mapped = col_map.0.get(col)?;
        out.push(mapped.clone());
    }
    Some(out)
}

/// Check whether `proj` is eligible to unfold one side of an `AsOf` or `OrderedMatch` call.
fn can_unfold_ordered_side(
    proj: &BaseProj,
    keys: &[ColumnName],
    order_col: &ColumnName,
    output: &[OutputColumn],
    target_side: Side,
) -> Presence {
    let keys_ok = keys.iter().all(|col| proj.col_map.0.contains_key(col));
    let order_ok = proj.col_map.0.contains_key(order_col);
    let out_ok = output
        .iter()
        .filter(|col| col.side == target_side)
        .all(|col| proj.col_map.0.contains_key(&col.column));
    if keys_ok && order_ok && out_ok {
        Presence::Present
    } else {
        Presence::Absent
    }
}

/// Apply `proj` column rewrites onto one side of an `AsOf` or `OrderedMatch` call.
fn apply_ordered_side_rewrite(
    proj: &BaseProj,
    keys: &mut [ColumnName],
    order_col: &mut ColumnName,
    output: &mut [OutputColumn],
    target_side: Side,
) {
    for key in keys.iter_mut() {
        if let Some(mapped) = proj.col_map.0.get(key) {
            *key = mapped.clone();
        }
    }
    if let Some(mapped) = proj.col_map.0.get(order_col) {
        *order_col = mapped.clone();
    }
    for out in output.iter_mut() {
        if out.side == target_side
            && let Some(mapped) = proj.col_map.0.get(&out.column)
        {
            out.column = mapped.clone();
        }
    }
}

/// Unfold eligible `BaseProj` inputs into an `Antijoin` call.
fn unfold_antijoin(
    mut args: AntijoinArguments,
    base_projs: &FxHashMap<StepNumber, BaseProj>,
) -> Option<(OperatorCall, Vec<StepNumber>)> {
    let mut changed = Presence::Absent;
    if let Some(proj) = base_projs.get(&args.left)
        && proj.identity == IdentityStatus::StrictIdentity
    {
        args.left = proj.base_step;
        changed = Presence::Present;
    }
    if let Some(proj) = base_projs.get(&args.right)
        && let Some(new_right_on) = rewrite_column_list(&args.right_on, &proj.col_map)
    {
        args.right = proj.base_step;
        args.right_on = new_right_on;
        changed = Presence::Present;
    }
    (changed == Presence::Present).then(|| {
        let ins = vec![args.left, args.right];
        (OperatorCall::Antijoin(args), ins)
    })
}

/// Unfold eligible `BaseProj` inputs into an `Axis` call.
fn unfold_axis(
    mut args: AxisArguments,
    base_projs: &FxHashMap<StepNumber, BaseProj>,
) -> Option<(OperatorCall, Vec<StepNumber>)> {
    let mut changed = Presence::Absent;
    if let Some(proj) = base_projs.get(&args.from)
        && proj.identity == IdentityStatus::StrictIdentity
    {
        args.from = proj.base_step;
        changed = Presence::Present;
    }
    if let Some(proj) = base_projs.get(&args.domain)
        && proj
            .col_map
            .0
            .get(&ColumnName::from("id".to_owned()))
            .is_some_and(|mapped| mapped.as_ref() == "id")
    {
        args.domain = proj.base_step;
        changed = Presence::Present;
    }
    if let Some(proj) = base_projs.get(&args.relation)
        && proj
            .col_map
            .0
            .get(&ColumnName::from("parent".to_owned()))
            .is_some_and(|mapped| mapped.as_ref() == "parent")
        && proj
            .col_map
            .0
            .get(&ColumnName::from("child".to_owned()))
            .is_some_and(|mapped| mapped.as_ref() == "child")
        && proj
            .col_map
            .0
            .get(&ColumnName::from("ordinal".to_owned()))
            .is_none_or(|mapped| mapped.as_ref() == "ordinal")
    {
        args.relation = proj.base_step;
        changed = Presence::Present;
    }
    (changed == Presence::Present).then(|| {
        let ins = vec![args.from, args.relation, args.domain];
        (OperatorCall::Axis(args), ins)
    })
}

/// Unfold eligible `BaseProj` inputs into an `AsOf` call.
fn unfold_as_of(
    mut args: AsOfArguments,
    base_projs: &FxHashMap<StepNumber, BaseProj>,
) -> Option<(OperatorCall, Vec<StepNumber>)> {
    let mut changed = Presence::Absent;
    if let Some(proj) = base_projs.get(&args.left)
        && can_unfold_ordered_side(
            proj,
            &args.left_on,
            &args.left_order,
            &args.output,
            Side::Left,
        ) == Presence::Present
    {
        apply_ordered_side_rewrite(
            proj,
            &mut args.left_on,
            &mut args.left_order,
            &mut args.output,
            Side::Left,
        );
        args.left = proj.base_step;
        changed = Presence::Present;
    }
    if let Some(proj) = base_projs.get(&args.right)
        && can_unfold_ordered_side(
            proj,
            &args.right_on,
            &args.right_order,
            &args.output,
            Side::Right,
        ) == Presence::Present
    {
        apply_ordered_side_rewrite(
            proj,
            &mut args.right_on,
            &mut args.right_order,
            &mut args.output,
            Side::Right,
        );
        args.right = proj.base_step;
        changed = Presence::Present;
    }
    (changed == Presence::Present).then(|| {
        let ins = vec![args.left, args.right];
        (OperatorCall::AsOf(args), ins)
    })
}

/// Unfold eligible `BaseProj` inputs into an `OrderedMatch` call.
fn unfold_ordered_match(
    mut args: OrderedMatchArguments,
    base_projs: &FxHashMap<StepNumber, BaseProj>,
) -> Option<(OperatorCall, Vec<StepNumber>)> {
    let mut changed = Presence::Absent;
    if let Some(proj) = base_projs.get(&args.left)
        && can_unfold_ordered_side(
            proj,
            &args.left_on,
            &args.left_order,
            &args.output,
            Side::Left,
        ) == Presence::Present
    {
        apply_ordered_side_rewrite(
            proj,
            &mut args.left_on,
            &mut args.left_order,
            &mut args.output,
            Side::Left,
        );
        args.left = proj.base_step;
        changed = Presence::Present;
    }
    if let Some(proj) = base_projs.get(&args.right)
        && can_unfold_ordered_side(
            proj,
            &args.right_on,
            &args.right_order,
            &args.output,
            Side::Right,
        ) == Presence::Present
    {
        apply_ordered_side_rewrite(
            proj,
            &mut args.right_on,
            &mut args.right_order,
            &mut args.output,
            Side::Right,
        );
        args.right = proj.base_step;
        changed = Presence::Present;
    }
    (changed == Presence::Present).then(|| {
        let ins = vec![args.left, args.right];
        (OperatorCall::OrderedMatch(args), ins)
    })
}

/// Unfold eligible `BaseProj` input into a `Closure` call.
fn unfold_closure(
    mut args: EdgeArguments,
    base_projs: &FxHashMap<StepNumber, BaseProj>,
) -> Option<(OperatorCall, Vec<StepNumber>)> {
    let proj = base_projs.get(&args.edges)?;
    let endpoints_ok = proj
        .col_map
        .0
        .get(&args.source)
        .is_some_and(|mapped| mapped == &args.source)
        && proj
            .col_map
            .0
            .get(&args.destination)
            .is_some_and(|mapped| mapped == &args.destination);
    let keys_ok = match &args.keys {
        EdgeKeys::Unwritten => true,
        EdgeKeys::Written(cols) => all_identity_columns(cols, &proj.col_map) == Presence::Present,
    };
    if !endpoints_ok || !keys_ok {
        return None;
    }
    args.edges = proj.base_step;
    let ins = vec![args.edges];
    Some((OperatorCall::Closure(args), ins))
}

/// Unfold eligible `BaseProj` input into a `GroupCount` call.
fn unfold_group_count(
    mut args: GroupCountArguments,
    base_projs: &FxHashMap<StepNumber, BaseProj>,
) -> Option<(OperatorCall, Vec<StepNumber>)> {
    let proj = base_projs.get(&args.from)?;
    if all_identity_columns(&args.keys, &proj.col_map) == Presence::Absent {
        return None;
    }
    let new_distinct = match &args.distinct {
        CountedRows::Every => CountedRows::Every,
        CountedRows::Distinct(col) => CountedRows::Distinct(proj.col_map.0.get(col)?.clone()),
    };
    args.from = proj.base_step;
    args.distinct = new_distinct;
    let ins = vec![args.from];
    Some((OperatorCall::GroupCount(args), ins))
}

/// Resolve `step` to its underlying `Base` step only when it is a strict identity projection.
fn lookup_strict_identity(
    step: StepNumber,
    base_projs: &FxHashMap<StepNumber, BaseProj>,
) -> Option<StepNumber> {
    let proj = base_projs.get(&step)?;
    (proj.identity == IdentityStatus::StrictIdentity).then_some(proj.base_step)
}

/// Unfold eligible 1-to-1 `BaseProj` inputs into non-`Select` operators without altering output schemas.
pub(super) fn unfold_non_select(
    call: OperatorCall,
    base_projs: &FxHashMap<StepNumber, BaseProj>,
) -> Option<(OperatorCall, Vec<StepNumber>)> {
    match call {
        OperatorCall::Antijoin(args) => unfold_antijoin(args, base_projs),
        OperatorCall::Axis(args) => unfold_axis(args, base_projs),
        OperatorCall::AsOf(args) => unfold_as_of(args, base_projs),
        OperatorCall::OrderedMatch(args) => unfold_ordered_match(args, base_projs),
        OperatorCall::GroupCount(args) => unfold_group_count(args, base_projs),
        OperatorCall::Closure(args) => unfold_closure(args, base_projs),
        OperatorCall::Project(mut args) => {
            let proj = base_projs.get(&args.from)?;
            if all_identity_columns(&args.columns, &proj.col_map) == Presence::Absent {
                return None;
            }
            args.from = proj.base_step;
            let ins = vec![args.from];
            Some((OperatorCall::Project(args), ins))
        }
        OperatorCall::GroupDigest(mut args) => {
            let proj = base_projs.get(&args.from)?;
            if all_identity_columns(&args.keys, &proj.col_map) == Presence::Absent {
                return None;
            }
            args.distinct = proj.col_map.0.get(&args.distinct)?.clone();
            args.from = proj.base_step;
            let ins = vec![args.from];
            Some((OperatorCall::GroupDigest(args), ins))
        }
        OperatorCall::Extend(mut args) => {
            args.from = lookup_strict_identity(args.from, base_projs)?;
            let ins = vec![args.from];
            Some((OperatorCall::Extend(args), ins))
        }
        OperatorCall::SpanBounds(mut args) => {
            args.from = lookup_strict_identity(args.from, base_projs)?;
            let ins = vec![args.from];
            Some((OperatorCall::SpanBounds(args), ins))
        }
        OperatorCall::SpanBetween(mut args) => {
            args.from = lookup_strict_identity(args.from, base_projs)?;
            let ins = vec![args.from];
            Some((OperatorCall::SpanBetween(args), ins))
        }
        OperatorCall::Replace(mut args) => {
            args.from = lookup_strict_identity(args.from, base_projs)?;
            let ins = vec![args.from];
            Some((OperatorCall::Replace(args), ins))
        }
        OperatorCall::SourceMatches(mut args) => {
            args.from = lookup_strict_identity(args.from, base_projs)?;
            let ins = vec![args.from];
            Some((OperatorCall::SourceMatches(args), ins))
        }
        OperatorCall::Capture(mut args) => {
            args.from = lookup_strict_identity(args.from, base_projs)?;
            let ins = vec![args.from];
            Some((OperatorCall::Capture(args), ins))
        }
        OperatorCall::Base(_)
        | OperatorCall::Cycles(_)
        | OperatorCall::Difference(_)
        | OperatorCall::FitsRendered(_)
        | OperatorCall::Follow(_)
        | OperatorCall::GroupMax(_)
        | OperatorCall::GroupMin(_)
        | OperatorCall::GroupOrdinal(_)
        | OperatorCall::Intersection(_)
        | OperatorCall::Order(_)
        | OperatorCall::OrderedDfs(_)
        | OperatorCall::Prefixes(_)
        | OperatorCall::Rank(_)
        | OperatorCall::RenderSyntax(_)
        | OperatorCall::Rows(_)
        | OperatorCall::Select(_)
        | OperatorCall::SubtreeClass(_)
        | OperatorCall::Union(_)
        | OperatorCall::Words(_)
        | OperatorCall::Worklist(_) => None,
    }
}
