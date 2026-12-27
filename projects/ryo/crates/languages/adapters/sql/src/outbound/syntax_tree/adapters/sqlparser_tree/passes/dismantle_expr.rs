//! Exhaustive iterative `sqlparser::ast::Expr` and `JsonPath` dismantling helpers.

use super::dismantle::DismantleItem;
use sqlparser::ast::{
    AccessExpr, CaseWhen, DictionaryField, Expr as Ex, InTarget, JsonPath, JsonPathElem, MapEntry,
    Subscript,
};

/// Push nested key expressions from a `JsonPath` onto `worklist`.
pub(super) fn dismantle_json_path(path: JsonPath, worklist: &mut Vec<DismantleItem>) {
    for elem in path.path {
        match elem {
            JsonPathElem::Dot { .. } => {}
            JsonPathElem::Bracket { key } | JsonPathElem::ColonBracket { key } => {
                worklist.push(DismantleItem::Expr(Box::new(key)));
            }
        }
    }
}

/// Push one boxed expression onto `worklist`.
fn push_box(expr: Box<Ex>, worklist: &mut Vec<DismantleItem>) {
    worklist.push(DismantleItem::Expr(expr));
}

/// Push two boxed expressions onto `worklist`.
fn push_pair(first: Box<Ex>, second: Box<Ex>, worklist: &mut Vec<DismantleItem>) {
    worklist.push(DismantleItem::Expr(first));
    worklist.push(DismantleItem::Expr(second));
}

/// Push three boxed expressions onto `worklist`.
fn push_triple(first: Box<Ex>, second: Box<Ex>, third: Box<Ex>, worklist: &mut Vec<DismantleItem>) {
    worklist.push(DismantleItem::Expr(first));
    worklist.push(DismantleItem::Expr(second));
    worklist.push(DismantleItem::Expr(third));
}

/// Push all unboxed expressions in a `Vec<Expr>` onto `worklist`.
fn push_vec(exprs: Vec<Ex>, worklist: &mut Vec<DismantleItem>) {
    for item in exprs {
        worklist.push(DismantleItem::Expr(Box::new(item)));
    }
}

/// Push nested expressions from a `CompoundFieldAccess` chain onto `worklist`.
fn dismantle_field_access(
    root: Box<Ex>,
    access_chain: Vec<AccessExpr>,
    worklist: &mut Vec<DismantleItem>,
) {
    push_box(root, worklist);
    for access in access_chain {
        match access {
            AccessExpr::Dot(inner) => worklist.push(DismantleItem::Expr(Box::new(inner))),
            AccessExpr::Subscript(Subscript::Index { index }) => {
                worklist.push(DismantleItem::Expr(Box::new(index)));
            }
            AccessExpr::Subscript(Subscript::Slice {
                lower_bound,
                upper_bound,
                stride,
            }) => {
                if let Some(low) = lower_bound {
                    worklist.push(DismantleItem::Expr(Box::new(low)));
                }
                if let Some(high) = upper_bound {
                    worklist.push(DismantleItem::Expr(Box::new(high)));
                }
                if let Some(step) = stride {
                    worklist.push(DismantleItem::Expr(Box::new(step)));
                }
            }
        }
    }
}

/// Push `Expr::In` operand and target subtrees onto `worklist`.
fn dismantle_in(expr: Box<Ex>, target: InTarget, worklist: &mut Vec<DismantleItem>) {
    push_box(expr, worklist);
    match target {
        InTarget::List(list) => push_vec(list, worklist),
        InTarget::Subquery(subquery) => worklist.push(DismantleItem::Query(subquery)),
        InTarget::Unnest(inner) => push_box(inner, worklist),
        InTarget::Table { .. } => {}
    }
}

/// Push `Expr::Convert` operand and style expressions onto `worklist`.
fn dismantle_convert(expr: Box<Ex>, styles: Vec<Ex>, worklist: &mut Vec<DismantleItem>) {
    push_box(expr, worklist);
    push_vec(styles, worklist);
}

/// Push `Expr::JsonAccess` value and path expressions onto `worklist`.
fn dismantle_json(value: Box<Ex>, path: JsonPath, worklist: &mut Vec<DismantleItem>) {
    push_box(value, worklist);
    dismantle_json_path(path, worklist);
}

/// Push `Expr::Dictionary` field values onto `worklist`.
fn dismantle_dict(fields: Vec<DictionaryField>, worklist: &mut Vec<DismantleItem>) {
    for field in fields {
        push_box(field.value, worklist);
    }
}

/// Push `Expr::Map` key and value expressions onto `worklist`.
fn dismantle_map(entries: Vec<MapEntry>, worklist: &mut Vec<DismantleItem>) {
    for entry in entries {
        push_pair(entry.key, entry.value, worklist);
    }
}

/// Push `Expr::GroupingSets`, `Expr::Cube`, or `Expr::Rollup` expressions onto `worklist`.
fn dismantle_sets(sets: Vec<Vec<Ex>>, worklist: &mut Vec<DismantleItem>) {
    for group in sets {
        push_vec(group, worklist);
    }
}

/// Push structured multi-field expression variants (`Like`, `Substring`, `Trim`, `Overlay`, `Case`).
fn dismantle_structured(expr: Ex, wl: &mut Vec<DismantleItem>) {
    if let Ex::Like {
        expr: target,
        pattern,
        escape_char,
        ..
    }
    | Ex::ILike {
        expr: target,
        pattern,
        escape_char,
        ..
    }
    | Ex::SimilarTo {
        expr: target,
        pattern,
        escape_char,
        ..
    } = expr
    {
        push_pair(target, pattern, wl);
        if let Some(esc) = escape_char {
            push_box(esc, wl);
        }
    } else if let Ex::Substring {
        expr: target,
        substring_from,
        substring_for,
        ..
    } = expr
    {
        push_box(target, wl);
        if let Some(from) = substring_from {
            push_box(from, wl);
        }
        if let Some(for_len) = substring_for {
            push_box(for_len, wl);
        }
    } else if let Ex::Trim {
        trim_what,
        expr: target,
        trim_characters,
        ..
    } = expr
    {
        push_box(target, wl);
        if let Some(what) = trim_what {
            push_box(what, wl);
        }
        if let Some(chars) = trim_characters {
            push_vec(chars, wl);
        }
    } else if let Ex::Overlay {
        expr: target,
        overlay_what,
        overlay_from,
        overlay_for,
    } = expr
    {
        push_triple(target, overlay_what, overlay_from, wl);
        if let Some(for_len) = overlay_for {
            push_box(for_len, wl);
        }
    } else if let Ex::Case {
        operand,
        conditions,
        else_result,
        ..
    } = expr
    {
        if let Some(op) = operand {
            push_box(op, wl);
        }
        for CaseWhen { condition, result } in conditions {
            wl.push(DismantleItem::Expr(Box::new(condition)));
            wl.push(DismantleItem::Expr(Box::new(result)));
        }
        if let Some(el) = else_result {
            push_box(el, wl);
        }
    } else {
        // Routed exclusively from the matching arms in `dismantle_expr`.
    }
}

/// Exhaustively push all nested AST children of an `Expr` onto `wl`.
pub(super) fn dismantle_expr(expr: Ex, wl: &mut Vec<DismantleItem>) {
    match expr {
        Ex::Identifier(_)
        | Ex::CompoundIdentifier(_)
        | Ex::Value(_)
        | Ex::TypedString(_)
        | Ex::MatchAgainst { .. }
        | Ex::Wildcard(_)
        | Ex::QualifiedWildcard(_, _) => {}
        Ex::IsFalse(inner)
        | Ex::IsNotFalse(inner)
        | Ex::IsTrue(inner)
        | Ex::IsNotTrue(inner)
        | Ex::IsNull(inner)
        | Ex::IsNotNull(inner)
        | Ex::IsUnknown(inner)
        | Ex::IsNotUnknown(inner)
        | Ex::Nested(inner)
        | Ex::OuterJoin(inner)
        | Ex::Prior(inner) => push_box(inner, wl),
        Ex::IsJson { expr, .. }
        | Ex::IsNormalized { expr, .. }
        | Ex::UnaryOp { expr, .. }
        | Ex::Cast { expr, .. }
        | Ex::Extract { expr, .. }
        | Ex::Ceil { expr, .. }
        | Ex::Floor { expr, .. }
        | Ex::Collate { expr, .. }
        | Ex::Named { expr, .. } => push_box(expr, wl),
        Ex::Prefixed { value, .. } => push_box(value, wl),
        Ex::Interval(iv) => push_box(iv.value, wl),
        Ex::Lambda(lam) => push_box(lam.body, wl),
        Ex::IsDistinctFrom(left, right)
        | Ex::IsNotDistinctFrom(left, right)
        | Ex::BinaryOp { left, right, .. }
        | Ex::AnyOp { left, right, .. }
        | Ex::AllOp { left, right, .. } => push_pair(left, right, wl),
        Ex::RLike { expr, pattern, .. } => push_pair(expr, pattern, wl),
        Ex::AtTimeZone {
            timestamp,
            time_zone,
        } => push_pair(timestamp, time_zone, wl),
        Ex::Position { expr, r#in } => push_pair(expr, r#in, wl),
        Ex::MemberOf(mem) => push_pair(mem.value, mem.array, wl),
        Ex::In { expr, target, .. } => dismantle_in(expr, target, wl),
        Ex::Between {
            expr, low, high, ..
        } => push_triple(expr, low, high, wl),
        Ex::Like { .. }
        | Ex::ILike { .. }
        | Ex::SimilarTo { .. }
        | Ex::Substring { .. }
        | Ex::Trim { .. }
        | Ex::Overlay { .. }
        | Ex::Case { .. } => dismantle_structured(expr, wl),
        Ex::Convert { expr, styles, .. } => dismantle_convert(expr, styles, wl),
        Ex::CompoundFieldAccess { root, access_chain } => {
            dismantle_field_access(root, access_chain, wl);
        }
        Ex::JsonAccess { value, path } => dismantle_json(value, path, wl),
        Ex::Function(func) => wl.push(DismantleItem::Function(Box::new(func))),
        Ex::Exists { subquery, .. } | Ex::Subquery(subquery) => {
            wl.push(DismantleItem::Query(subquery));
        }
        Ex::GroupingSets(sets) | Ex::Cube(sets) | Ex::Rollup(sets) => dismantle_sets(sets, wl),
        Ex::Tuple(exprs) => push_vec(exprs, wl),
        Ex::Struct { values, .. } => push_vec(values, wl),
        Ex::Array(arr) => push_vec(arr.elem, wl),
        Ex::Dictionary(fields) => dismantle_dict(fields, wl),
        Ex::Map(map) => dismantle_map(map.entries, wl),
    }
}
