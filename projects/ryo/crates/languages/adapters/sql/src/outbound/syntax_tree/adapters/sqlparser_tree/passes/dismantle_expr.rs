//! Exhaustive iterative `sqlparser::ast::Expr` and `JsonPath` dismantling helpers.

use super::dismantle::DismantleItem;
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

/// Borrowed worklist wrapper for iterative `Expr` dismantling helpers.
struct ExprDismantler<'a>(&'a mut Vec<DismantleItem>);

impl ExprDismantler<'_> {
    /// Push one boxed expression onto `self.0`.
    fn push_box(&mut self, expr: Box<Ex>) {
        self.0.push(DismantleItem::Expr(expr));
    }

    /// Push two boxed expressions onto `self.0`.
    fn push_pair(&mut self, first: Box<Ex>, second: Box<Ex>) {
        self.0.push(DismantleItem::Expr(first));
        self.0.push(DismantleItem::Expr(second));
    }

    /// Push three boxed expressions onto `self.0`.
    fn push_triple(&mut self, first: Box<Ex>, second: Box<Ex>, third: Box<Ex>) {
        self.0.push(DismantleItem::Expr(first));
        self.0.push(DismantleItem::Expr(second));
        self.0.push(DismantleItem::Expr(third));
    }

    /// Push all unboxed expressions in a `Vec<Expr>` onto `self.0`.
    fn push_vec(&mut self, exprs: Vec<Ex>) {
        for item in exprs {
            self.0.push(DismantleItem::Expr(Box::new(item)));
        }
    }

    /// Push nested expressions from a `CompoundFieldAccess` chain onto `self.0`.
    fn dismantle_field_access(&mut self, root: Box<Ex>, access_chain: Vec<AccessExpr>) {
        self.push_box(root);
        for access in access_chain {
            match access {
                AccessExpr::Dot(inner) => self.0.push(DismantleItem::Expr(Box::new(inner))),
                AccessExpr::Subscript(Subscript::Index { index }) => {
                    self.0.push(DismantleItem::Expr(Box::new(index)));
                }
                AccessExpr::Subscript(Subscript::Slice {
                    lower_bound,
                    upper_bound,
                    stride,
                }) => {
                    if let Some(low) = lower_bound {
                        self.0.push(DismantleItem::Expr(Box::new(low)));
                    }
                    if let Some(high) = upper_bound {
                        self.0.push(DismantleItem::Expr(Box::new(high)));
                    }
                    if let Some(step) = stride {
                        self.0.push(DismantleItem::Expr(Box::new(step)));
                    }
                }
            }
        }
    }

    /// Push `Expr::In` operand and target subtrees onto `self.0`.
    fn dismantle_in(&mut self, expr: Box<Ex>, target: InTarget) {
        self.push_box(expr);
        match target {
            InTarget::List(list) => self.push_vec(list),
            InTarget::Subquery(subquery) => self.0.push(DismantleItem::Query(subquery)),
            InTarget::Unnest(inner) => self.push_box(inner),
            InTarget::Table { .. } => {}
        }
    }

    /// Push `Expr::Convert` operand and style expressions onto `self.0`.
    fn dismantle_convert(&mut self, expr: Box<Ex>, styles: Vec<Ex>) {
        self.push_box(expr);
        self.push_vec(styles);
    }

    /// Push `Expr::JsonAccess` value and path expressions onto `self.0`.
    fn dismantle_json(&mut self, value: Box<Ex>, path: JsonPath) {
        self.push_box(value);
        dismantle_json_path(path, self.0);
    }

    /// Push `Expr::Dictionary` field values onto `self.0`.
    fn dismantle_dict(&mut self, fields: Vec<DictionaryField>) {
        for field in fields {
            self.push_box(field.value);
        }
    }

    /// Push `Expr::Map` key and value expressions onto `self.0`.
    fn dismantle_map(&mut self, entries: Vec<MapEntry>) {
        for entry in entries {
            self.push_pair(entry.key, entry.value);
        }
    }

    /// Push `Expr::GroupingSets`, `Expr::Cube`, or `Expr::Rollup` expressions onto `self.0`.
    fn dismantle_sets(&mut self, sets: Vec<Vec<Ex>>) {
        for group in sets {
            self.push_vec(group);
        }
    }

    /// Push structured multi-field expression variants (`Like`, `Substring`, `Trim`, `Overlay`, `Case`).
    fn dismantle_structured(&mut self, expr: Ex) {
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
            self.push_pair(target, pattern);
            if let Some(esc) = escape_char {
                self.push_box(esc);
            }
        } else if let Ex::Substring {
            expr: target,
            substring_from,
            substring_for,
            ..
        } = expr
        {
            self.push_box(target);
            if let Some(from) = substring_from {
                self.push_box(from);
            }
            if let Some(for_len) = substring_for {
                self.push_box(for_len);
            }
        } else if let Ex::Trim {
            trim_what,
            expr: target,
            trim_characters,
            ..
        } = expr
        {
            self.push_box(target);
            if let Some(what) = trim_what {
                self.push_box(what);
            }
            if let Some(chars) = trim_characters {
                self.push_vec(chars);
            }
        } else if let Ex::Overlay {
            expr: target,
            overlay_what,
            overlay_from,
            overlay_for,
        } = expr
        {
            self.push_triple(target, overlay_what, overlay_from);
            if let Some(for_len) = overlay_for {
                self.push_box(for_len);
            }
        } else if let Ex::Case {
            operand,
            conditions,
            else_result,
            ..
        } = expr
        {
            if let Some(op) = operand {
                self.push_box(op);
            }
            for CaseWhen { condition, result } in conditions {
                self.0.push(DismantleItem::Expr(Box::new(condition)));
                self.0.push(DismantleItem::Expr(Box::new(result)));
            }
            if let Some(el) = else_result {
                self.push_box(el);
            }
        } else {
            // Routed exclusively from the matching arms in `dismantle_expr`.
        }
    }
}

/// Exhaustively push all nested AST children of an `Expr` onto `wl`.
pub(super) fn dismantle_expr(expr: Ex, wl: &mut Vec<DismantleItem>) {
    let mut dismantler = ExprDismantler(wl);
    match expr {
        Ex::Identifier(_)
        | Ex::CompoundIdentifier(_)
        | Ex::Value(_)
        | Ex::MatchAgainst { .. }
        | Ex::Wildcard(_)
        | Ex::QualifiedWildcard(_, _) => {}
        Ex::TypedString(ts) => dismantler
            .0
            .push(DismantleItem::DataType(Box::new(ts.data_type))),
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
        | Ex::Prior(inner) => dismantler.push_box(inner),
        Ex::IsJson { expr, .. }
        | Ex::IsNormalized { expr, .. }
        | Ex::UnaryOp { expr, .. }
        | Ex::Extract { expr, .. }
        | Ex::Ceil { expr, .. }
        | Ex::Floor { expr, .. }
        | Ex::Collate { expr, .. }
        | Ex::Named { expr, .. } => dismantler.push_box(expr),
        Ex::Cast {
            expr, data_type, ..
        } => {
            dismantler.push_box(expr);
            dismantler
                .0
                .push(DismantleItem::DataType(Box::new(data_type)));
        }
        Ex::Prefixed { value, .. } => dismantler.push_box(value),
        Ex::Interval(iv) => dismantler.push_box(iv.value),
        Ex::Lambda(lam) => dismantler.push_box(lam.body),
        Ex::IsDistinctFrom(left, right)
        | Ex::IsNotDistinctFrom(left, right)
        | Ex::BinaryOp { left, right, .. }
        | Ex::AnyOp { left, right, .. }
        | Ex::AllOp { left, right, .. } => dismantler.push_pair(left, right),
        Ex::RLike { expr, pattern, .. } => dismantler.push_pair(expr, pattern),
        Ex::AtTimeZone {
            timestamp,
            time_zone,
        } => dismantler.push_pair(timestamp, time_zone),
        Ex::Position { expr, r#in } => dismantler.push_pair(expr, r#in),
        Ex::MemberOf(mem) => dismantler.push_pair(mem.value, mem.array),
        Ex::In { expr, target, .. } => dismantler.dismantle_in(expr, target),
        Ex::Between {
            expr, low, high, ..
        } => dismantler.push_triple(expr, low, high),
        Ex::Like { .. }
        | Ex::ILike { .. }
        | Ex::SimilarTo { .. }
        | Ex::Substring { .. }
        | Ex::Trim { .. }
        | Ex::Overlay { .. }
        | Ex::Case { .. } => dismantler.dismantle_structured(expr),
        Ex::Convert {
            expr,
            data_type,
            styles,
            ..
        } => {
            if let Some(dt) = data_type {
                dismantler.0.push(DismantleItem::DataType(Box::new(dt)));
            }
            dismantler.dismantle_convert(expr, styles);
        }
        Ex::CompoundFieldAccess { root, access_chain } => {
            dismantler.dismantle_field_access(root, access_chain);
        }
        Ex::JsonAccess { value, path } => dismantler.dismantle_json(value, path),
        Ex::Function(func) => dismantler.0.push(DismantleItem::Function(Box::new(func))),
        Ex::Exists { subquery, .. } | Ex::Subquery(subquery) => {
            dismantler.0.push(DismantleItem::Query(subquery));
        }
        Ex::GroupingSets(sets) | Ex::Cube(sets) | Ex::Rollup(sets) => {
            dismantler.dismantle_sets(sets);
        }
        Ex::Tuple(exprs) => dismantler.push_vec(exprs),
        Ex::Struct { values, fields } => {
            dismantler.push_vec(values);
            for field in fields {
                dismantle_type::dismantle_struct_field(field, dismantler.0);
            }
        }
        Ex::Array(arr) => dismantler.push_vec(arr.elem),
        Ex::Dictionary(fields) => dismantler.dismantle_dict(fields),
        Ex::Map(map) => dismantler.dismantle_map(map.entries),
    }
}
