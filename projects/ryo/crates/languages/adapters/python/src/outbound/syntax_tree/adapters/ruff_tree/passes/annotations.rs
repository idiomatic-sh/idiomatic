//! PEP 484 stringized type-annotation sub-AST collection for `ruff_tree`.

mod parse;
mod stmts;

use super::super::constants::{
    MAX_ANNOTATION_DEPTH, TYPE_CARRIER_SUBSCRIPTS, TYPING_ANNOTATED, TYPING_CAST, TYPING_LITERAL,
    TYPING_NAMED_TUPLE, TYPING_NEW_TYPE, TYPING_PARAM_SPEC, TYPING_TYPE_ALIAS,
    TYPING_TYPE_ALIAS_TYPE, TYPING_TYPE_VAR, TYPING_TYPED_DICT,
};
use super::super::types::{
    AnnotationIdx, AnnotationLookup, AnnotationOrigin, IdentSlice, PackedOrigin, ParsedAnnotation,
    ScopedSpan, SourceText, SpanKey, StringAnnotations,
};
use super::annotations_calls;
use ruff_python_ast::{Expr, ExprSubscript, Mod, Operator, StmtAnnAssign};
use rustc_hash::{FxBuildHasher, FxHashMap};
use ryo_language::ByteSpan;

/// Nesting depth counter while parsing nested stringized annotations.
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

/// Zero-sized dialect policy distinguishing `.py` modules (with/without typing helper calls) from `.pyi` stubs.
trait AnnotationDialect {
    /// Inspect one non-annotation value expression if this dialect tracks typing helpers or stub carriers.
    fn on_value_expr<'a>(
        val: &'a Expr,
        source: SourceText<'_>,
        expr_stack: &mut Vec<&'a Expr>,
        out: &mut StringAnnotations,
    );

    /// Handle the value expression of an annotated assignment (`x: T = val`).
    fn on_ann_assign_value<'a>(
        ann: &'a StmtAnnAssign,
        val: &'a Expr,
        source: SourceText<'_>,
        expr_stack: &mut Vec<&'a Expr>,
        out: &mut StringAnnotations,
    );

    /// Queue value-expression children of a subscript, parsing stub type-carrier slices as annotations.
    fn push_value_subscript<'a>(
        sub: &'a ExprSubscript,
        source: SourceText<'_>,
        out: &mut StringAnnotations,
        stack: &mut Vec<&'a Expr>,
    );
}

/// Dialect policy for `.py` modules containing no typing helper call markers (skips value expressions).
struct ModulePlainDialect;

/// Dialect policy for `.py` modules that may contain typing helper calls (`cast`, `TypeVar`, etc.).
struct ModuleTypingCallDialect;

/// Dialect policy for `.pyi` PEP 484 stub files.
struct StubDialect;

impl AnnotationDialect for ModulePlainDialect {
    #[inline]
    fn on_value_expr<'a>(
        _: &'a Expr,
        _: SourceText<'_>,
        _: &mut Vec<&'a Expr>,
        _: &mut StringAnnotations,
    ) {
    }

    #[inline]
    fn on_ann_assign_value<'a>(
        _: &'a StmtAnnAssign,
        _: &'a Expr,
        _: SourceText<'_>,
        _: &mut Vec<&'a Expr>,
        _: &mut StringAnnotations,
    ) {
    }

    #[inline]
    fn push_value_subscript<'a>(
        _: &'a ExprSubscript,
        _: SourceText<'_>,
        _: &mut StringAnnotations,
        _: &mut Vec<&'a Expr>,
    ) {
    }
}

impl AnnotationDialect for ModuleTypingCallDialect {
    #[inline]
    fn on_value_expr<'a>(
        val: &'a Expr,
        source: SourceText<'_>,
        expr_stack: &mut Vec<&'a Expr>,
        out: &mut StringAnnotations,
    ) {
        visit_value_expr::<Self>(val, source, expr_stack, out);
    }

    #[inline]
    fn on_ann_assign_value<'a>(
        _: &'a StmtAnnAssign,
        val: &'a Expr,
        source: SourceText<'_>,
        expr_stack: &mut Vec<&'a Expr>,
        out: &mut StringAnnotations,
    ) {
        visit_value_expr::<Self>(val, source, expr_stack, out);
    }

    #[inline]
    fn push_value_subscript<'a>(
        sub: &'a ExprSubscript,
        _: SourceText<'_>,
        _: &mut StringAnnotations,
        stack: &mut Vec<&'a Expr>,
    ) {
        stack.push(&sub.slice);
        stack.push(&sub.value);
    }
}

impl AnnotationDialect for StubDialect {
    #[inline]
    fn on_value_expr<'a>(
        val: &'a Expr,
        source: SourceText<'_>,
        expr_stack: &mut Vec<&'a Expr>,
        out: &mut StringAnnotations,
    ) {
        visit_value_expr::<Self>(val, source, expr_stack, out);
    }

    fn on_ann_assign_value<'a>(
        ann: &'a StmtAnnAssign,
        val: &'a Expr,
        source: SourceText<'_>,
        expr_stack: &mut Vec<&'a Expr>,
        out: &mut StringAnnotations,
    ) {
        if matches!(trailing_name(&ann.annotation), TrailingName::Named(name) if name.0 == TYPING_TYPE_ALIAS)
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
        visit_value_expr::<Self>(val, source, expr_stack, out);
    }

    fn push_value_subscript<'a>(
        sub: &'a ExprSubscript,
        source: SourceText<'_>,
        out: &mut StringAnnotations,
        stack: &mut Vec<&'a Expr>,
    ) {
        if let TrailingName::Named(head) = trailing_name(&sub.value) {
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
                    stack.extend(tup.elts.iter().skip(1).rev());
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
                stack.push(&sub.value);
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
                stack.push(&sub.value);
                return;
            }
        }
        stack.push(&sub.slice);
        stack.push(&sub.value);
    }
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
    match annotations.by_span.get(&ScopedSpan {
        origin: PackedOrigin::from_origin(origin),
        span,
    }) {
        Some(&idx) => AnnotationLookup::Found(idx),
        None => AnnotationLookup::Absent,
    }
}

/// Sort one list of `AnnotationIdx` by `(parent_span.start, parent_span.end)`.
fn sort_annotation_indices(list: &mut [AnnotationIdx], entries: &[ParsedAnnotation]) {
    if list.len() > 1 {
        list.sort_unstable_by_key(|&idx| {
            entries.get(idx.0).map_or((0_u32, 0_u32), |entry| {
                (
                    u32::from(entry.parent_span.start),
                    u32::from(entry.parent_span.end),
                )
            })
        });
    }
}

/// Collect all valid PEP 484 stringized type-annotation sub-ASTs in a `.py` module.
pub(in super::super) fn collect_module_annotations(
    module: &Mod,
    source: SourceText<'_>,
) -> StringAnnotations {
    if !source.0.contains('"') && !source.0.contains('\'') {
        return empty();
    }
    if source.0.contains(TYPING_CAST)
        || source.0.contains(TYPING_TYPE_VAR)
        || source.0.contains(TYPING_TYPE_ALIAS_TYPE)
        || source.0.contains(TYPING_NEW_TYPE)
        || source.0.contains(TYPING_NAMED_TUPLE)
        || source.0.contains(TYPING_TYPED_DICT)
        || source.0.contains(TYPING_PARAM_SPEC)
    {
        collect_with_dialect::<ModuleTypingCallDialect>(module, source)
    } else {
        collect_with_dialect::<ModulePlainDialect>(module, source)
    }
}

/// Collect all valid PEP 484 stringized type-annotation sub-ASTs in a `.pyi` stub file.
pub(in super::super) fn collect_stub_annotations(
    module: &Mod,
    source: SourceText<'_>,
) -> StringAnnotations {
    if !source.0.contains('"') && !source.0.contains('\'') {
        return empty();
    }
    collect_with_dialect::<StubDialect>(module, source)
}

/// Allocate an empty per-file table of parsed PEP 484 stringized annotation sub-ASTs.
pub(in super::super) fn empty() -> StringAnnotations {
    StringAnnotations {
        entries: Vec::new(),
        by_span: FxHashMap::with_hasher(FxBuildHasher),
        main_roots: Vec::new(),
        sub_children: Vec::new(),
    }
}

/// Shared dialect-parameterized collector for PEP 484 stringized annotations.
fn collect_with_dialect<D>(module: &Mod, source: SourceText<'_>) -> StringAnnotations
where
    D: AnnotationDialect,
{
    let mut out = empty();
    let mut expr_stack = Vec::new();
    match module {
        Mod::Module(body) => {
            stmts::visit_stmts::<D>(&body.body, source, &mut expr_stack, &mut out);
        }
        Mod::Expression(expr) => {
            D::on_value_expr(&expr.body, source, &mut expr_stack, &mut out);
        }
    }
    let entries = &out.entries;
    sort_annotation_indices(&mut out.main_roots, entries);
    for children in &mut out.sub_children {
        sort_annotation_indices(children, entries);
    }
    out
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

/// Iteratively walk value expressions to find typing forward-reference calls and stub type-carrier subscripts.
fn visit_value_expr<'a, D>(
    root: &'a Expr,
    source: SourceText<'_>,
    stack: &mut Vec<&'a Expr>,
    out: &mut StringAnnotations,
) where
    D: AnnotationDialect,
{
    stack.clear();
    stack.push(root);
    while let Some(expr) = stack.pop() {
        match expr {
            Expr::Call(call) => {
                annotations_calls::visit_typing_call(call, source, out);
                stack.extend(call.arguments.keywords.iter().rev().map(|kw| &kw.value));
                stack.extend(call.arguments.args.iter().rev());
                stack.push(&call.func);
            }
            Expr::Named(named) => stack.push(&named.value),
            Expr::BinOp(bin) => {
                stack.push(&bin.right);
                stack.push(&bin.left);
            }
            Expr::UnaryOp(unary) => stack.push(&unary.operand),
            Expr::BoolOp(bool_op) => stack.extend(bool_op.values.iter().rev()),
            Expr::If(if_expr) => {
                stack.push(&if_expr.orelse);
                stack.push(&if_expr.body);
                stack.push(&if_expr.test);
            }
            Expr::Lambda(lam) => stack.push(&lam.body),
            Expr::Tuple(tup) => stack.extend(tup.elts.iter().rev()),
            Expr::List(list) => stack.extend(list.elts.iter().rev()),
            Expr::Set(set_expr) => stack.extend(set_expr.elts.iter().rev()),
            Expr::Dict(dict) => {
                stack.extend(
                    dict.items
                        .iter()
                        .rev()
                        .flat_map(|item| core::iter::once(&item.value).chain(item.key.as_ref())),
                );
            }
            Expr::Await(await_expr) => stack.push(&await_expr.value),
            Expr::Yield(yield_expr) => {
                if let Some(val) = &yield_expr.value {
                    stack.push(val);
                }
            }
            Expr::YieldFrom(yield_from) => stack.push(&yield_from.value),
            Expr::Attribute(attr) => stack.push(&attr.value),
            Expr::Subscript(sub) => D::push_value_subscript(sub, source, out, stack),
            Expr::Starred(starred) => stack.push(&starred.value),
            Expr::Compare(cmp) => stack.extend(cmp.operands.iter().rev()),
            Expr::ListComp(comp) => stack.push(&comp.elt),
            Expr::SetComp(comp) => stack.push(&comp.elt),
            Expr::Generator(comp) => stack.push(&comp.elt),
            Expr::DictComp(comp) => {
                stack.push(&comp.value);
                if let Some(key) = &comp.key {
                    stack.push(key);
                }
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
}

/// Iteratively visit an expression inside a type-annotation position, parsing PEP 484 stringized literals.
pub(super) fn visit_ann_expr(
    root: &Expr,
    source: SourceText<'_>,
    origin: AnnotationOrigin,
    outer: OuterSpan,
    depth: NestingDepth,
    out: &mut StringAnnotations,
) {
    if matches!(
        root,
        Expr::Name(_)
            | Expr::Attribute(_)
            | Expr::NoneLiteral(_)
            | Expr::BooleanLiteral(_)
            | Expr::NumberLiteral(_)
            | Expr::EllipsisLiteral(_)
    ) {
        return;
    }
    if let Expr::StringLiteral(lit) = root {
        if depth.0 < MAX_ANNOTATION_DEPTH {
            parse::parse_and_record(lit, source, origin, outer, depth, out);
        }
        return;
    }
    let mut stack = vec![root];
    while let Some(expr) = stack.pop() {
        match expr {
            Expr::StringLiteral(lit) => {
                if depth.0 < MAX_ANNOTATION_DEPTH {
                    parse::parse_and_record(lit, source, origin, outer, depth, out);
                }
            }
            Expr::Subscript(sub) => {
                if let TrailingName::Named(head) = trailing_name(&sub.value) {
                    if head.0 == TYPING_LITERAL {
                        continue;
                    }
                    if head.0 == TYPING_ANNOTATED {
                        if let Expr::Tuple(tup) = sub.slice.as_ref() {
                            if let Some(first) = tup.elts.first() {
                                stack.push(first);
                            }
                        } else {
                            stack.push(&sub.slice);
                        }
                        continue;
                    }
                }
                stack.push(&sub.slice);
            }
            Expr::BinOp(bin) if bin.op == Operator::BitOr => {
                stack.push(&bin.right);
                stack.push(&bin.left);
            }
            Expr::Tuple(tup) => stack.extend(tup.elts.iter().rev()),
            Expr::List(list) => stack.extend(list.elts.iter().rev()),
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
}
