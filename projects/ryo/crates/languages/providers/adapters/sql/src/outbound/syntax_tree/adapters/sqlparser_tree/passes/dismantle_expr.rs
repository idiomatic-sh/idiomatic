//! Exhaustive iterative `sqlparser::ast::Expr` and `JsonPath` dismantling helpers.

use super::dismantle_item::DismantleItem;
use super::dismantle_type;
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

/// Push one boxed expression onto `wl`.
pub(super) fn push_box(expr: Box<Ex>, wl: &mut Vec<DismantleItem>) {
    wl.push(DismantleItem::Expr(expr));
}

/// Push two boxed expressions onto `wl`.
pub(super) fn push_pair(first: Box<Ex>, second: Box<Ex>, wl: &mut Vec<DismantleItem>) {
    wl.push(DismantleItem::Expr(first));
    wl.push(DismantleItem::Expr(second));
}

/// Push three boxed expressions onto `wl`.
pub(super) fn push_triple(
    first: Box<Ex>,
    second: Box<Ex>,
    third: Box<Ex>,
    wl: &mut Vec<DismantleItem>,
) {
    wl.push(DismantleItem::Expr(first));
    wl.push(DismantleItem::Expr(second));
    wl.push(DismantleItem::Expr(third));
}

/// Push all unboxed expressions in a `Vec<Expr>` onto `wl`.
pub(super) fn push_vec(exprs: Vec<Ex>, wl: &mut Vec<DismantleItem>) {
    for item in exprs {
        wl.push(DismantleItem::Expr(Box::new(item)));
    }
}

/// Push nested expressions from a `CompoundFieldAccess` chain onto `wl`.
pub(super) fn dismantle_field_access(
    root: Box<Ex>,
    access_chain: Vec<AccessExpr>,
    wl: &mut Vec<DismantleItem>,
) {
    push_box(root, wl);
    for access in access_chain {
        match access {
            AccessExpr::Dot(inner) => wl.push(DismantleItem::Expr(Box::new(inner))),
            AccessExpr::Subscript(Subscript::Index { index }) => {
                wl.push(DismantleItem::Expr(Box::new(index)));
            }
            AccessExpr::Subscript(Subscript::Slice {
                lower_bound,
                upper_bound,
                stride,
            }) => {
                if let Some(low) = lower_bound {
                    wl.push(DismantleItem::Expr(Box::new(low)));
                }
                if let Some(high) = upper_bound {
                    wl.push(DismantleItem::Expr(Box::new(high)));
                }
                if let Some(step) = stride {
                    wl.push(DismantleItem::Expr(Box::new(step)));
                }
            }
        }
    }
}

/// Push `Expr::In` operand and target subtrees onto `wl`.
pub(super) fn dismantle_in(expr: Box<Ex>, target: InTarget, wl: &mut Vec<DismantleItem>) {
    push_box(expr, wl);
    match target {
        InTarget::List(list) => push_vec(list, wl),
        InTarget::Subquery(subquery) => wl.push(DismantleItem::Query(subquery)),
        InTarget::Unnest(inner) => push_box(inner, wl),
        InTarget::Table { .. } => {}
    }
}

/// Push `Expr::Dictionary` field values onto `wl`.
pub(super) fn dismantle_dict(fields: Vec<DictionaryField>, wl: &mut Vec<DismantleItem>) {
    for field in fields {
        push_box(field.value, wl);
    }
}

/// Push `Expr::Map` key and value expressions onto `wl`.
pub(super) fn dismantle_map(entries: Vec<MapEntry>, wl: &mut Vec<DismantleItem>) {
    for entry in entries {
        push_pair(entry.key, entry.value, wl);
    }
}

/// Push `Expr::GroupingSets`, `Expr::Cube`, or `Expr::Rollup` expressions onto `wl`.
pub(super) fn dismantle_sets(sets: Vec<Vec<Ex>>, wl: &mut Vec<DismantleItem>) {
    for group in sets {
        push_vec(group, wl);
    }
}

/// Push structured multi-field expression variants (`Like`, `Substring`, `Trim`, `Overlay`, `Case`).
pub(super) fn dismantle_structured(expr: Ex, wl: &mut Vec<DismantleItem>) {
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
        | Ex::MatchAgainst { .. }
        | Ex::Wildcard(_)
        | Ex::QualifiedWildcard(_, _) => {}
        Ex::TypedString(ts) => wl.push(DismantleItem::DataType(Box::new(ts.data_type))),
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
        | Ex::Extract { expr, .. }
        | Ex::Ceil { expr, .. }
        | Ex::Floor { expr, .. }
        | Ex::Collate { expr, .. }
        | Ex::Named { expr, .. } => push_box(expr, wl),
        Ex::Cast {
            expr, data_type, ..
        } => {
            push_box(expr, wl);
            wl.push(DismantleItem::DataType(Box::new(data_type)));
        }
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
        Ex::Convert {
            expr,
            data_type,
            styles,
            ..
        } => {
            if let Some(dt) = data_type {
                wl.push(DismantleItem::DataType(Box::new(dt)));
            }
            push_box(expr, wl);
            push_vec(styles, wl);
        }
        Ex::CompoundFieldAccess { root, access_chain } => {
            dismantle_field_access(root, access_chain, wl);
        }
        Ex::JsonAccess { value, path } => {
            push_box(value, wl);
            dismantle_json_path(path, wl);
        }
        Ex::Function(func) => wl.push(DismantleItem::Function(Box::new(func))),
        Ex::Exists { subquery, .. } | Ex::Subquery(subquery) => {
            wl.push(DismantleItem::Query(subquery));
        }
        Ex::GroupingSets(sets) | Ex::Cube(sets) | Ex::Rollup(sets) => dismantle_sets(sets, wl),
        Ex::Tuple(exprs) => push_vec(exprs, wl),
        Ex::Struct { values, fields } => {
            push_vec(values, wl);
            for field in fields {
                dismantle_type::dismantle_struct_field(field, wl);
            }
        }
        Ex::Array(arr) => push_vec(arr.elem, wl),
        Ex::Dictionary(fields) => dismantle_dict(fields, wl),
        Ex::Map(map) => dismantle_map(map.entries, wl),
    }
}
