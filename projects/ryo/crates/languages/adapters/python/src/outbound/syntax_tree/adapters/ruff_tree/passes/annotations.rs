//! PEP 484 stringized type-annotation sub-AST collection for `ruff_tree`.

use super::super::constants::{
    MAX_ANNOTATION_DEPTH, TYPE_CARRIER_SUBSCRIPTS, TYPING_ANNOTATED, TYPING_LITERAL,
    TYPING_TYPE_ALIAS,
};
use super::super::types::{
    AnnotationIdx, AnnotationLookup, AnnotationOrigin, AnnotationSource, DecodedAnnotationText,
    IdentSlice, ParsedAnnotation, ScopedSpan, SourceMode, SourceText, SpanKey, StringAnnotations,
};
use super::annotations_calls;
use ruff_python_ast::{
    ExceptHandler, Expr, ExprStringLiteral, ExprSubscript, Mod, Operator, Parameters, Stmt,
    StmtAnnAssign, StmtClassDef, StmtFunctionDef, StringFlags as _, StringLiteral, TypeParam,
    TypeParams,
};
use ruff_text_size::Ranged as _;
use ryo_language::{ByteSpan, Offset};

/// Nesting depth counter while recursively parsing stringized annotations.
#[derive(Clone, Copy)]
pub(super) struct NestingDepth(pub(super) usize);

/// Whether the current annotation expression lives directly in the main source or in a decoded buffer.
#[derive(Clone, Copy)]
pub(super) enum OuterSpan {
    /// Direct main-file slice.
    Direct,
    /// Decoded sub-buffer whose nodes map back to this enclosing main-file span.
    Decoded(ByteSpan),
}

/// Trailing identifier extracted from a simple `Name` or `Attribute` expression.
#[derive(Clone, Copy)]
pub(super) enum TrailingName<'a> {
    /// Expression is neither a `Name` nor an `Attribute`.
    Absent,
    /// Trailing identifier text.
    Named(IdentSlice<'a>),
}

/// Unquoted inner slice of a single-part string literal inside its source buffer.
#[derive(Clone, Copy)]
enum RawInner<'a> {
    /// Slice bounds invalid or unavailable.
    Absent,
    /// Exact unquoted slice inside the source buffer.
    Slice(SourceText<'a>),
}

/// Look up the parsed annotation sub-AST for an `ExprStringLiteral` at `(origin, span)`.
pub(in super::super) fn lookup(
    annotations: &StringAnnotations,
    origin: AnnotationOrigin,
    span: SpanKey,
) -> AnnotationLookup {
    if annotations.by_span.is_empty() {
        return AnnotationLookup::Absent;
    }
    match annotations.by_span.get(&ScopedSpan { origin, span }) {
        Some(&idx) => AnnotationLookup::Found(idx),
        None => AnnotationLookup::Absent,
    }
}

/// Collect all valid PEP 484 stringized type-annotation sub-ASTs in `module`.
pub(in super::super) fn collect_string_annotations(
    module: &Mod,
    source: SourceText<'_>,
    mode: SourceMode,
) -> StringAnnotations {
    let mut out = StringAnnotations::default();
    if !source.0.contains('"') && !source.0.contains('\'') {
        return out;
    }
    match module {
        Mod::Module(body) => visit_stmts(&body.body, source, mode, &mut out),
        Mod::Expression(expr) => visit_value_expr(&expr.body, source, mode, &mut out),
    }
    out
}

/// Walk statements looking for annotation positions and typing helper calls.
fn visit_stmts(
    stmts: &[Stmt],
    source: SourceText<'_>,
    mode: SourceMode,
    out: &mut StringAnnotations,
) {
    for stmt in stmts {
        visit_stmt(stmt, source, mode, out);
    }
}

/// Visit a function definition for parameter/return annotations, decorators, and body.
fn visit_function_stmt(
    func: &StmtFunctionDef,
    source: SourceText<'_>,
    mode: SourceMode,
    out: &mut StringAnnotations,
) {
    if let Some(tp) = &func.type_params {
        visit_type_params(tp, source, out);
    }
    visit_params(&func.parameters, source, mode, out);
    if let Some(ret) = &func.returns {
        visit_ann_expr(
            ret,
            source,
            AnnotationOrigin::Main,
            OuterSpan::Direct,
            NestingDepth(0),
            out,
        );
    }
    for dec in &func.decorator_list {
        visit_value_expr(&dec.expression, source, mode, out);
    }
    visit_stmts(&func.body, source, mode, out);
}

/// Visit a class definition for type parameters, decorators, bases, and body.
fn visit_class_stmt(
    cls: &StmtClassDef,
    source: SourceText<'_>,
    mode: SourceMode,
    out: &mut StringAnnotations,
) {
    if let Some(tp) = &cls.type_params {
        visit_type_params(tp, source, out);
    }
    for dec in &cls.decorator_list {
        visit_value_expr(&dec.expression, source, mode, out);
    }
    if let Some(args) = &cls.arguments {
        for arg in &args.args {
            visit_value_expr(arg, source, mode, out);
        }
        for kw in &args.keywords {
            visit_value_expr(&kw.value, source, mode, out);
        }
    }
    visit_stmts(&cls.body, source, mode, out);
}

/// Visit one statement for type-annotation slots and nested statements/calls.
fn visit_stmt(stmt: &Stmt, source: SourceText<'_>, mode: SourceMode, out: &mut StringAnnotations) {
    match stmt {
        Stmt::FunctionDef(func) => visit_function_stmt(func, source, mode, out),
        Stmt::ClassDef(cls) => visit_class_stmt(cls, source, mode, out),
        Stmt::AnnAssign(ann) => visit_ann_assign_stmt(ann, source, mode, out),
        Stmt::TypeAlias(alias) => {
            if let Some(tp) = &alias.type_params {
                visit_type_params(tp, source, out);
            }
            visit_ann_expr(
                &alias.value,
                source,
                AnnotationOrigin::Main,
                OuterSpan::Direct,
                NestingDepth(0),
                out,
            );
        }
        Stmt::Assign(assign) => visit_value_expr(&assign.value, source, mode, out),
        Stmt::AugAssign(assign) => visit_value_expr(&assign.value, source, mode, out),
        Stmt::Return(ret) => {
            if let Some(val) = &ret.value {
                visit_value_expr(val, source, mode, out);
            }
        }
        Stmt::Expr(expr) => visit_value_expr(&expr.value, source, mode, out),
        Stmt::If(stmt_if) => {
            visit_value_expr(&stmt_if.test, source, mode, out);
            visit_stmts(&stmt_if.body, source, mode, out);
            for clause in &stmt_if.elif_else_clauses {
                if let Some(test) = &clause.test {
                    visit_value_expr(test, source, mode, out);
                }
                visit_stmts(&clause.body, source, mode, out);
            }
        }
        Stmt::For(stmt_for) => {
            visit_value_expr(&stmt_for.iter, source, mode, out);
            visit_stmts(&stmt_for.body, source, mode, out);
            visit_stmts(&stmt_for.orelse, source, mode, out);
        }
        Stmt::While(stmt_while) => {
            visit_value_expr(&stmt_while.test, source, mode, out);
            visit_stmts(&stmt_while.body, source, mode, out);
            visit_stmts(&stmt_while.orelse, source, mode, out);
        }
        Stmt::With(stmt_with) => {
            for item in &stmt_with.items {
                visit_value_expr(&item.context_expr, source, mode, out);
            }
            visit_stmts(&stmt_with.body, source, mode, out);
        }
        Stmt::Try(stmt_try) => {
            visit_stmts(&stmt_try.body, source, mode, out);
            for handler in &stmt_try.handlers {
                let ExceptHandler::ExceptHandler(except_handler) = handler;
                visit_stmts(&except_handler.body, source, mode, out);
            }
            visit_stmts(&stmt_try.orelse, source, mode, out);
            visit_stmts(&stmt_try.finalbody, source, mode, out);
        }
        Stmt::Match(stmt_match) => {
            visit_value_expr(&stmt_match.subject, source, mode, out);
            for case in &stmt_match.cases {
                visit_stmts(&case.body, source, mode, out);
            }
        }
        Stmt::Assert(stmt_assert) => visit_value_expr(&stmt_assert.test, source, mode, out),
        Stmt::Raise(stmt_raise) => {
            if let Some(exc) = &stmt_raise.exc {
                visit_value_expr(exc, source, mode, out);
            }
        }
        Stmt::Delete(_)
        | Stmt::Import(_)
        | Stmt::ImportFrom(_)
        | Stmt::Global(_)
        | Stmt::Nonlocal(_)
        | Stmt::Pass(_)
        | Stmt::Break(_)
        | Stmt::Continue(_)
        | Stmt::IpyEscapeCommand(_) => {}
    }
}

/// Visit an annotated assignment statement (and PEP 613 `TypeAlias` RHS in `.pyi` stubs).
fn visit_ann_assign_stmt(
    ann: &StmtAnnAssign,
    source: SourceText<'_>,
    mode: SourceMode,
    out: &mut StringAnnotations,
) {
    visit_ann_expr(
        &ann.annotation,
        source,
        AnnotationOrigin::Main,
        OuterSpan::Direct,
        NestingDepth(0),
        out,
    );
    if let Some(val) = &ann.value {
        if mode == SourceMode::Stub
            && matches!(trailing_name(&ann.annotation), TrailingName::Named(name) if name.0 == TYPING_TYPE_ALIAS)
        {
            visit_ann_expr(
                val,
                source,
                AnnotationOrigin::Main,
                OuterSpan::Direct,
                NestingDepth(0),
                out,
            );
        }
        visit_value_expr(val, source, mode, out);
    }
}

/// Visit PEP 695 type-parameter bounds and defaults.
fn visit_type_params(tp: &TypeParams, source: SourceText<'_>, out: &mut StringAnnotations) {
    for param in &tp.type_params {
        match param {
            TypeParam::TypeVar(tv) => {
                if let Some(bound) = &tv.bound {
                    visit_ann_expr(
                        bound,
                        source,
                        AnnotationOrigin::Main,
                        OuterSpan::Direct,
                        NestingDepth(0),
                        out,
                    );
                }
                if let Some(default) = &tv.default {
                    visit_ann_expr(
                        default,
                        source,
                        AnnotationOrigin::Main,
                        OuterSpan::Direct,
                        NestingDepth(0),
                        out,
                    );
                }
            }
            TypeParam::TypeVarTuple(tvt) => {
                if let Some(default) = &tvt.default {
                    visit_ann_expr(
                        default,
                        source,
                        AnnotationOrigin::Main,
                        OuterSpan::Direct,
                        NestingDepth(0),
                        out,
                    );
                }
            }
            TypeParam::ParamSpec(ps) => {
                if let Some(default) = &ps.default {
                    visit_ann_expr(
                        default,
                        source,
                        AnnotationOrigin::Main,
                        OuterSpan::Direct,
                        NestingDepth(0),
                        out,
                    );
                }
            }
        }
    }
}

/// Visit parameter annotations and default value expressions.
fn visit_params(
    params: &Parameters,
    source: SourceText<'_>,
    mode: SourceMode,
    out: &mut StringAnnotations,
) {
    for param in params
        .posonlyargs
        .iter()
        .chain(&params.args)
        .chain(&params.kwonlyargs)
    {
        if let Some(ann) = &param.parameter.annotation {
            visit_ann_expr(
                ann,
                source,
                AnnotationOrigin::Main,
                OuterSpan::Direct,
                NestingDepth(0),
                out,
            );
        }
        if let Some(def) = &param.default {
            visit_value_expr(def, source, mode, out);
        }
    }
    if let Some(va) = &params.vararg
        && let Some(ann) = &va.annotation
    {
        visit_ann_expr(
            ann,
            source,
            AnnotationOrigin::Main,
            OuterSpan::Direct,
            NestingDepth(0),
            out,
        );
    }
    if let Some(ka) = &params.kwarg
        && let Some(ann) = &ka.annotation
    {
        visit_ann_expr(
            ann,
            source,
            AnnotationOrigin::Main,
            OuterSpan::Direct,
            NestingDepth(0),
            out,
        );
    }
}

/// Extract trailing identifier name of a simple `Name` or `Attribute` expression.
pub(super) fn trailing_name(expr: &Expr) -> TrailingName<'_> {
    match expr {
        Expr::Name(name) => TrailingName::Named(IdentSlice(name.id.as_str())),
        Expr::Attribute(attr) => TrailingName::Named(IdentSlice(attr.attr.as_str())),
        Expr::BoolOp(_)
        | Expr::Named(_)
        | Expr::BinOp(_)
        | Expr::UnaryOp(_)
        | Expr::Lambda(_)
        | Expr::If(_)
        | Expr::Dict(_)
        | Expr::Set(_)
        | Expr::ListComp(_)
        | Expr::SetComp(_)
        | Expr::DictComp(_)
        | Expr::Generator(_)
        | Expr::Await(_)
        | Expr::Yield(_)
        | Expr::YieldFrom(_)
        | Expr::Compare(_)
        | Expr::Call(_)
        | Expr::FString(_)
        | Expr::TString(_)
        | Expr::StringLiteral(_)
        | Expr::BytesLiteral(_)
        | Expr::NumberLiteral(_)
        | Expr::BooleanLiteral(_)
        | Expr::NoneLiteral(_)
        | Expr::EllipsisLiteral(_)
        | Expr::Subscript(_)
        | Expr::Starred(_)
        | Expr::List(_)
        | Expr::Tuple(_)
        | Expr::Slice(_)
        | Expr::IpyEscapeCommand(_) => TrailingName::Absent,
    }
}

/// Walk value expressions to find typing forward-reference calls and stub type-carrier subscripts.
fn visit_value_expr(
    expr: &Expr,
    source: SourceText<'_>,
    mode: SourceMode,
    out: &mut StringAnnotations,
) {
    match expr {
        Expr::Call(call) => {
            annotations_calls::visit_typing_call(call, source, out);
            visit_value_expr(&call.func, source, mode, out);
            for arg in &call.arguments.args {
                visit_value_expr(arg, source, mode, out);
            }
            for kw in &call.arguments.keywords {
                visit_value_expr(&kw.value, source, mode, out);
            }
        }
        Expr::Named(named) => visit_value_expr(&named.value, source, mode, out),
        Expr::BinOp(bin) => {
            visit_value_expr(&bin.left, source, mode, out);
            visit_value_expr(&bin.right, source, mode, out);
        }
        Expr::UnaryOp(unary) => visit_value_expr(&unary.operand, source, mode, out),
        Expr::BoolOp(bool_op) => {
            for val in &bool_op.values {
                visit_value_expr(val, source, mode, out);
            }
        }
        Expr::If(if_expr) => {
            visit_value_expr(&if_expr.test, source, mode, out);
            visit_value_expr(&if_expr.body, source, mode, out);
            visit_value_expr(&if_expr.orelse, source, mode, out);
        }
        Expr::Lambda(lam) => visit_value_expr(&lam.body, source, mode, out),
        Expr::Tuple(tup) => {
            for elt in &tup.elts {
                visit_value_expr(elt, source, mode, out);
            }
        }
        Expr::List(list) => {
            for elt in &list.elts {
                visit_value_expr(elt, source, mode, out);
            }
        }
        Expr::Set(set_expr) => {
            for elt in &set_expr.elts {
                visit_value_expr(elt, source, mode, out);
            }
        }
        Expr::Dict(dict) => {
            for item in &dict.items {
                if let Some(key) = &item.key {
                    visit_value_expr(key, source, mode, out);
                }
                visit_value_expr(&item.value, source, mode, out);
            }
        }
        Expr::Await(await_expr) => visit_value_expr(&await_expr.value, source, mode, out),
        Expr::Yield(yield_expr) => {
            if let Some(val) = &yield_expr.value {
                visit_value_expr(val, source, mode, out);
            }
        }
        Expr::YieldFrom(yield_from) => visit_value_expr(&yield_from.value, source, mode, out),
        Expr::Attribute(attr) => visit_value_expr(&attr.value, source, mode, out),
        Expr::Subscript(sub) => visit_value_subscript(sub, source, mode, out),
        Expr::Starred(starred) => visit_value_expr(&starred.value, source, mode, out),
        Expr::Compare(cmp) => {
            for op in &cmp.operands {
                visit_value_expr(op, source, mode, out);
            }
        }
        Expr::ListComp(comp) => visit_value_expr(&comp.elt, source, mode, out),
        Expr::SetComp(comp) => visit_value_expr(&comp.elt, source, mode, out),
        Expr::Generator(comp) => visit_value_expr(&comp.elt, source, mode, out),
        Expr::DictComp(comp) => {
            if let Some(key) = &comp.key {
                visit_value_expr(key, source, mode, out);
            }
            visit_value_expr(&comp.value, source, mode, out);
        }
        Expr::Name(_)
        | Expr::FString(_)
        | Expr::TString(_)
        | Expr::StringLiteral(_)
        | Expr::BytesLiteral(_)
        | Expr::NumberLiteral(_)
        | Expr::BooleanLiteral(_)
        | Expr::NoneLiteral(_)
        | Expr::EllipsisLiteral(_)
        | Expr::Slice(_)
        | Expr::IpyEscapeCommand(_) => {}
    }
}

/// Inspect a subscript inside a value expression or class base for PEP 484/585/593 type carriers.
fn visit_value_subscript(
    sub: &ExprSubscript,
    source: SourceText<'_>,
    mode: SourceMode,
    out: &mut StringAnnotations,
) {
    visit_value_expr(&sub.value, source, mode, out);
    if mode == SourceMode::Stub
        && let TrailingName::Named(head) = trailing_name(&sub.value)
    {
        if head.0 == TYPING_ANNOTATED {
            if let Expr::Tuple(tup) = sub.slice.as_ref() {
                if let Some(first) = tup.elts.first() {
                    visit_ann_expr(
                        first,
                        source,
                        AnnotationOrigin::Main,
                        OuterSpan::Direct,
                        NestingDepth(0),
                        out,
                    );
                }
                for meta in tup.elts.iter().skip(1) {
                    visit_value_expr(meta, source, mode, out);
                }
            } else {
                visit_ann_expr(
                    &sub.slice,
                    source,
                    AnnotationOrigin::Main,
                    OuterSpan::Direct,
                    NestingDepth(0),
                    out,
                );
            }
            return;
        }
        if head.0 != TYPING_LITERAL && TYPE_CARRIER_SUBSCRIPTS.contains(&head.0) {
            visit_ann_expr(
                &sub.slice,
                source,
                AnnotationOrigin::Main,
                OuterSpan::Direct,
                NestingDepth(0),
                out,
            );
            return;
        }
    }
    visit_value_expr(&sub.slice, source, mode, out);
}

/// Visit an expression inside a type-annotation position, parsing any PEP 484 stringized literals.
pub(super) fn visit_ann_expr(
    expr: &Expr,
    source: SourceText<'_>,
    origin: AnnotationOrigin,
    outer: OuterSpan,
    depth: NestingDepth,
    out: &mut StringAnnotations,
) {
    match expr {
        Expr::StringLiteral(lit) => {
            if depth.0 < MAX_ANNOTATION_DEPTH {
                parse_and_record(lit, source, origin, outer, depth, out);
            }
        }
        Expr::Subscript(sub) => {
            if let TrailingName::Named(head) = trailing_name(&sub.value) {
                if head.0 == TYPING_LITERAL {
                    return;
                }
                if head.0 == TYPING_ANNOTATED {
                    if let Expr::Tuple(tup) = sub.slice.as_ref() {
                        if let Some(first) = tup.elts.first() {
                            visit_ann_expr(first, source, origin, outer, depth, out);
                        }
                    } else {
                        visit_ann_expr(&sub.slice, source, origin, outer, depth, out);
                    }
                    return;
                }
            }
            visit_ann_expr(&sub.slice, source, origin, outer, depth, out);
        }
        Expr::BinOp(bin) if bin.op == Operator::BitOr => {
            visit_ann_expr(&bin.left, source, origin, outer, depth, out);
            visit_ann_expr(&bin.right, source, origin, outer, depth, out);
        }
        Expr::Tuple(tup) => {
            for elt in &tup.elts {
                visit_ann_expr(elt, source, origin, outer, depth, out);
            }
        }
        Expr::List(list) => {
            for elt in &list.elts {
                visit_ann_expr(elt, source, origin, outer, depth, out);
            }
        }
        Expr::BinOp(_)
        | Expr::BoolOp(_)
        | Expr::Named(_)
        | Expr::UnaryOp(_)
        | Expr::Lambda(_)
        | Expr::If(_)
        | Expr::Dict(_)
        | Expr::Set(_)
        | Expr::ListComp(_)
        | Expr::SetComp(_)
        | Expr::DictComp(_)
        | Expr::Generator(_)
        | Expr::Await(_)
        | Expr::Yield(_)
        | Expr::YieldFrom(_)
        | Expr::Compare(_)
        | Expr::Call(_)
        | Expr::FString(_)
        | Expr::TString(_)
        | Expr::BytesLiteral(_)
        | Expr::NumberLiteral(_)
        | Expr::BooleanLiteral(_)
        | Expr::NoneLiteral(_)
        | Expr::EllipsisLiteral(_)
        | Expr::Attribute(_)
        | Expr::Starred(_)
        | Expr::Name(_)
        | Expr::Slice(_)
        | Expr::IpyEscapeCommand(_) => {}
    }
}

/// Parse one PEP 484 stringized annotation literal and record its sub-AST into `out`.
fn parse_and_record(
    lit: &ExprStringLiteral,
    source: SourceText<'_>,
    origin: AnnotationOrigin,
    outer: OuterSpan,
    depth: NestingDepth,
    out: &mut StringAnnotations,
) {
    let key = ScopedSpan {
        origin,
        span: SpanKey::from(lit.range()),
    };
    if out.by_span.contains_key(&key) {
        return;
    }
    let outer_span = match outer {
        OuterSpan::Decoded(span) => span,
        OuterSpan::Direct => ByteSpan {
            start: Offset::from(lit.start().to_u32()),
            end: Offset::from(lit.end().to_u32()),
        },
    };
    let entry = if matches!(outer, OuterSpan::Direct)
        && !lit.value.is_implicit_concatenated()
        && let Some(part) = lit.value.iter().next()
        && let RawInner::Slice(raw_inner) = raw_string_inner(source, part)
        && raw_inner.0 == lit.value.to_str()
    {
        let Ok(parsed) = ruff_python_parser::parse_string_annotation(source.0, part) else {
            return;
        };
        if !parsed.errors().is_empty() {
            return;
        }
        ParsedAnnotation {
            parsed,
            source: AnnotationSource::Direct,
        }
    } else {
        let decoded = DecodedAnnotationText(lit.value.to_str().into());
        let Ok(parsed) = ruff_python_parser::parse_expression(decoded.0.as_ref()) else {
            return;
        };
        if !parsed.errors().is_empty() {
            return;
        }
        ParsedAnnotation {
            parsed,
            source: AnnotationSource::Decoded {
                text: decoded,
                outer_span,
            },
        }
    };
    let idx = AnnotationIdx(out.entries.len());
    out.entries.push(entry);
    if let Some(prev) = out.by_span.insert(key, idx) {
        debug_assert!(
            prev.0 < out.entries.len(),
            "replaced annotation index must stay in bounds",
        );
    }
    let sub_origin = AnnotationOrigin::SubAst(idx);
    let Some(recorded) = out.entries.get(idx.0) else {
        return;
    };
    let sub_expr = recorded.parsed.expr().clone();
    match &recorded.source {
        AnnotationSource::Direct => {
            visit_ann_expr(
                &sub_expr,
                source,
                sub_origin,
                OuterSpan::Direct,
                NestingDepth(depth.0 + 1),
                out,
            );
        }
        AnnotationSource::Decoded {
            text,
            outer_span: decoded_span,
        } => {
            let owned = text.clone();
            let span = *decoded_span;
            visit_ann_expr(
                &sub_expr,
                SourceText(owned.0.as_ref()),
                sub_origin,
                OuterSpan::Decoded(span),
                NestingDepth(depth.0 + 1),
                out,
            );
        }
    }
}

/// Slice the unquoted raw bytes of a single-part string literal inside `source`.
fn raw_string_inner<'a>(source: SourceText<'a>, part: &StringLiteral) -> RawInner<'a> {
    let Some(start) = part
        .start()
        .to_usize()
        .checked_add(part.flags.opener_len().to_usize())
    else {
        return RawInner::Absent;
    };
    let Some(end) = part
        .end()
        .to_usize()
        .checked_sub(part.flags.closer_len().to_usize())
    else {
        return RawInner::Absent;
    };
    match source.0.get(start..end) {
        Some(slice) => RawInner::Slice(SourceText(slice)),
        None => RawInner::Absent,
    }
}
