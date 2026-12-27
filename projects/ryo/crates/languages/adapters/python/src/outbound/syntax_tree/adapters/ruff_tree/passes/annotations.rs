//! PEP 484 stringized type-annotation sub-AST collection for `ruff_tree`.

mod parse;

use super::super::constants::{
    MAX_ANNOTATION_DEPTH, TYPE_CARRIER_SUBSCRIPTS, TYPING_ANNOTATED, TYPING_LITERAL,
    TYPING_TYPE_ALIAS,
};
use super::super::types::{
    AnnotationIdx, AnnotationLookup, AnnotationOrigin, IdentSlice, ParsedAnnotation, ScopedSpan,
    SourceText, SpanKey, StringAnnotations,
};
use super::annotations_calls;
use ruff_python_ast::{
    ExceptHandler, Expr, ExprSubscript, Mod, Operator, Parameters, Stmt, StmtAnnAssign,
    StmtClassDef, StmtFunctionDef, TypeParam, TypeParams,
};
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

/// Zero-sized dialect policy distinguishing `.py` modules from `.pyi` PEP 484 stub files.
trait AnnotationDialect {
    /// Handle the value expression of an annotated assignment (`x: T = val`).
    fn on_ann_assign_value(
        ann: &StmtAnnAssign,
        val: &Expr,
        source: SourceText<'_>,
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

/// Dialect policy for regular `.py` Python modules.
struct ModuleDialect;

/// Dialect policy for `.pyi` PEP 484 stub files.
struct StubDialect;

impl AnnotationDialect for ModuleDialect {
    fn on_ann_assign_value(
        _: &StmtAnnAssign,
        val: &Expr,
        source: SourceText<'_>,
        out: &mut StringAnnotations,
    ) {
        visit_value_expr::<Self>(val, source, out);
    }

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
    fn on_ann_assign_value(
        ann: &StmtAnnAssign,
        val: &Expr,
        source: SourceText<'_>,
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
        visit_value_expr::<Self>(val, source, out);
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
    match annotations.by_span.get(&ScopedSpan { origin, span }) {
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
    collect_with_dialect::<ModuleDialect>(module, source)
}

/// Collect all valid PEP 484 stringized type-annotation sub-ASTs in a `.pyi` stub file.
pub(in super::super) fn collect_stub_annotations(
    module: &Mod,
    source: SourceText<'_>,
) -> StringAnnotations {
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
    if !source.0.contains('"') && !source.0.contains('\'') {
        return out;
    }
    match module {
        Mod::Module(body) => visit_stmts::<D>(&body.body, source, &mut out),
        Mod::Expression(expr) => visit_value_expr::<D>(&expr.body, source, &mut out),
    }
    let entries = &out.entries;
    sort_annotation_indices(&mut out.main_roots, entries);
    for children in &mut out.sub_children {
        sort_annotation_indices(children, entries);
    }
    out
}

/// Iteratively walk statements looking for annotation positions and typing helper calls.
fn visit_stmts<D>(stmts: &[Stmt], source: SourceText<'_>, out: &mut StringAnnotations)
where
    D: AnnotationDialect,
{
    let mut stack: Vec<&Stmt> = Vec::with_capacity(stmts.len());
    stack.extend(stmts.iter().rev());
    while let Some(stmt) = stack.pop() {
        visit_stmt::<D>(stmt, source, out, &mut stack);
    }
}

/// Visit a function definition for parameter/return annotations, decorators, and queued body statements.
fn visit_function_stmt<'a, D>(
    func: &'a StmtFunctionDef,
    source: SourceText<'_>,
    out: &mut StringAnnotations,
    stmt_stack: &mut Vec<&'a Stmt>,
) where
    D: AnnotationDialect,
{
    if let Some(tp) = &func.type_params {
        visit_type_params(tp, source, out);
    }
    visit_params::<D>(&func.parameters, source, out);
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
        visit_value_expr::<D>(&dec.expression, source, out);
    }
    stmt_stack.extend(func.body.iter().rev());
}

/// Visit a class definition for type parameters, decorators, bases, and queued body statements.
fn visit_class_stmt<'a, D>(
    cls: &'a StmtClassDef,
    source: SourceText<'_>,
    out: &mut StringAnnotations,
    stmt_stack: &mut Vec<&'a Stmt>,
) where
    D: AnnotationDialect,
{
    if let Some(tp) = &cls.type_params {
        visit_type_params(tp, source, out);
    }
    for dec in &cls.decorator_list {
        visit_value_expr::<D>(&dec.expression, source, out);
    }
    if let Some(args) = &cls.arguments {
        for arg in &args.args {
            visit_value_expr::<D>(arg, source, out);
        }
        for kw in &args.keywords {
            visit_value_expr::<D>(&kw.value, source, out);
        }
    }
    stmt_stack.extend(cls.body.iter().rev());
}

/// Visit one statement for type-annotation slots and push nested body statements onto `stmt_stack`.
fn visit_stmt<'a, D>(
    stmt: &'a Stmt,
    source: SourceText<'_>,
    out: &mut StringAnnotations,
    stmt_stack: &mut Vec<&'a Stmt>,
) where
    D: AnnotationDialect,
{
    match stmt {
        Stmt::FunctionDef(func) => visit_function_stmt::<D>(func, source, out, stmt_stack),
        Stmt::ClassDef(cls) => visit_class_stmt::<D>(cls, source, out, stmt_stack),
        Stmt::AnnAssign(ann) => {
            visit_ann_expr(
                &ann.annotation,
                source,
                AnnotationOrigin::Main,
                OuterSpan::Direct,
                NestingDepth(0),
                out,
            );
            if let Some(val) = &ann.value {
                D::on_ann_assign_value(ann, val, source, out);
            }
        }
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
        Stmt::Assign(assign) => visit_value_expr::<D>(&assign.value, source, out),
        Stmt::AugAssign(assign) => visit_value_expr::<D>(&assign.value, source, out),
        Stmt::Return(ret) => {
            if let Some(val) = &ret.value {
                visit_value_expr::<D>(val, source, out);
            }
        }
        Stmt::Expr(expr) => visit_value_expr::<D>(&expr.value, source, out),
        Stmt::If(stmt_if) => {
            visit_value_expr::<D>(&stmt_if.test, source, out);
            for clause in stmt_if.elif_else_clauses.iter().rev() {
                stmt_stack.extend(clause.body.iter().rev());
                if let Some(test) = &clause.test {
                    visit_value_expr::<D>(test, source, out);
                }
            }
            stmt_stack.extend(stmt_if.body.iter().rev());
        }
        Stmt::For(stmt_for) => {
            visit_value_expr::<D>(&stmt_for.iter, source, out);
            stmt_stack.extend(stmt_for.orelse.iter().rev());
            stmt_stack.extend(stmt_for.body.iter().rev());
        }
        Stmt::While(stmt_while) => {
            visit_value_expr::<D>(&stmt_while.test, source, out);
            stmt_stack.extend(stmt_while.orelse.iter().rev());
            stmt_stack.extend(stmt_while.body.iter().rev());
        }
        Stmt::With(stmt_with) => {
            for item in &stmt_with.items {
                visit_value_expr::<D>(&item.context_expr, source, out);
            }
            stmt_stack.extend(stmt_with.body.iter().rev());
        }
        Stmt::Try(stmt_try) => {
            stmt_stack.extend(stmt_try.finalbody.iter().rev());
            stmt_stack.extend(stmt_try.orelse.iter().rev());
            for handler in stmt_try.handlers.iter().rev() {
                let ExceptHandler::ExceptHandler(except_handler) = handler;
                stmt_stack.extend(except_handler.body.iter().rev());
            }
            stmt_stack.extend(stmt_try.body.iter().rev());
        }
        Stmt::Match(stmt_match) => {
            visit_value_expr::<D>(&stmt_match.subject, source, out);
            for case in stmt_match.cases.iter().rev() {
                stmt_stack.extend(case.body.iter().rev());
            }
        }
        Stmt::Assert(stmt_assert) => visit_value_expr::<D>(&stmt_assert.test, source, out),
        Stmt::Raise(stmt_raise) => {
            if let Some(exc) = &stmt_raise.exc {
                visit_value_expr::<D>(exc, source, out);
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
fn visit_params<D>(params: &Parameters, source: SourceText<'_>, out: &mut StringAnnotations)
where
    D: AnnotationDialect,
{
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
            visit_value_expr::<D>(def, source, out);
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

/// Iteratively walk value expressions to find typing forward-reference calls and stub type-carrier subscripts.
fn visit_value_expr<D>(root: &Expr, source: SourceText<'_>, out: &mut StringAnnotations)
where
    D: AnnotationDialect,
{
    let mut stack = vec![root];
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
            Expr::Subscript(sub) => D::push_value_subscript(sub, source, out, &mut stack),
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
