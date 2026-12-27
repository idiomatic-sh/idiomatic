//! PEP 484 stringized type-annotation sub-AST collection for `ruff_tree`.

mod parse;
mod stmts;

use super::super::constants::{
    MAX_ANNOTATION_DEPTH, SEMANTIC_AUX_SOFT_CAP, TYPE_CARRIER_SUBSCRIPTS, TYPING_ANNOTATED,
    TYPING_CAST, TYPING_LITERAL, TYPING_NAMED_TUPLE, TYPING_NEW_TYPE, TYPING_PARAM_SPEC,
    TYPING_TYPE_ALIAS, TYPING_TYPE_ALIAS_TYPE, TYPING_TYPE_VAR, TYPING_TYPED_DICT,
};
use super::super::types::{
    AnnotationIdx, AnnotationLookup, AnnotationOrigin, IdentSlice, PackedOrigin, ScopedSpan,
    SourceText, SpanKey, StringAnnotations,
};
use super::annotations_calls;
use ruff_python_ast::{Expr, ExprSubscript, Mod, Operator, Stmt, StmtAnnAssign};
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

/// Sort key for one top-level annotation root prior to finalizing [`StringAnnotations::main_roots`].
struct RootEntry {
    /// Byte offset where the annotation literal starts.
    start: u32,
    /// Byte offset where the annotation literal ends.
    end: u32,
    /// Index of the entry in [`StringAnnotations::entries`].
    idx: AnnotationIdx,
}

/// Sort key for one nested annotation child prior to bucketing [`StringAnnotations::sub_children`].
struct SubChildEntry {
    /// Parent entry index in [`StringAnnotations::entries`].
    parent: usize,
    /// Byte offset where the nested annotation literal starts.
    start: u32,
    /// Byte offset where the nested annotation literal ends.
    end: u32,
    /// Index of the child entry in [`StringAnnotations::entries`].
    idx: AnnotationIdx,
}

/// Cohesive mutable state shared across statement, value-expression, and annotation traversal.
pub(super) struct AnnotationCollector<'ast, 'src> {
    /// Source buffer of the module being collected.
    pub(super) source: SourceText<'src>,
    /// Iterative statement worklist for module body traversal.
    pub(super) stmt_stack: Vec<&'ast Stmt>,
    /// Reusable value-expression worklist for typing helper calls and stub type carriers.
    pub(super) expr_stack: Vec<&'ast Expr>,
    /// Accumulated table of parsed PEP 484 stringized annotations.
    pub(super) out: StringAnnotations,
}

impl<'ast, 'src> AnnotationCollector<'ast, 'src> {
    /// Construct a fresh collector over `source`.
    fn new(source: SourceText<'src>) -> Self {
        Self {
            source,
            stmt_stack: Vec::new(),
            expr_stack: Vec::new(),
            out: empty(),
        }
    }

    /// Iteratively walk value expressions to find typing forward-reference calls and stub type-carrier subscripts.
    fn visit_value_expr<D>(&mut self, root: &'ast Expr)
    where
        D: AnnotationDialect,
    {
        self.expr_stack.clear();
        if self.expr_stack.capacity() > SEMANTIC_AUX_SOFT_CAP {
            self.expr_stack.shrink_to(SEMANTIC_AUX_SOFT_CAP);
        }
        self.expr_stack.push(root);
        while let Some(expr) = self.expr_stack.pop() {
            match expr {
                Expr::Call(call) => {
                    annotations_calls::visit_typing_call(call, self.source, &mut self.out);
                    self.expr_stack
                        .extend(call.arguments.keywords.iter().rev().map(|kw| &kw.value));
                    self.expr_stack.extend(call.arguments.args.iter().rev());
                    self.expr_stack.push(&call.func);
                }
                Expr::Named(named) => self.expr_stack.push(&named.value),
                Expr::BinOp(bin) => {
                    self.expr_stack.push(&bin.right);
                    self.expr_stack.push(&bin.left);
                }
                Expr::UnaryOp(unary) => self.expr_stack.push(&unary.operand),
                Expr::BoolOp(bool_op) => self.expr_stack.extend(bool_op.values.iter().rev()),
                Expr::If(if_expr) => {
                    self.expr_stack.push(&if_expr.orelse);
                    self.expr_stack.push(&if_expr.body);
                    self.expr_stack.push(&if_expr.test);
                }
                Expr::Lambda(lam) => self.expr_stack.push(&lam.body),
                Expr::Tuple(tup) => self.expr_stack.extend(tup.elts.iter().rev()),
                Expr::List(list) => self.expr_stack.extend(list.elts.iter().rev()),
                Expr::Set(set_expr) => self.expr_stack.extend(set_expr.elts.iter().rev()),
                Expr::Dict(dict) => {
                    self.expr_stack.extend(
                        dict.items.iter().rev().flat_map(|item| {
                            core::iter::once(&item.value).chain(item.key.as_ref())
                        }),
                    );
                }
                Expr::Await(await_expr) => self.expr_stack.push(&await_expr.value),
                Expr::Yield(yield_expr) => {
                    if let Some(val) = &yield_expr.value {
                        self.expr_stack.push(val);
                    }
                }
                Expr::YieldFrom(yield_from) => self.expr_stack.push(&yield_from.value),
                Expr::Attribute(attr) => self.expr_stack.push(&attr.value),
                Expr::Subscript(sub) => D::push_value_subscript(sub, self),
                Expr::Starred(starred) => self.expr_stack.push(&starred.value),
                Expr::Compare(cmp) => self.expr_stack.extend(cmp.operands.iter().rev()),
                Expr::ListComp(comp) => self.expr_stack.push(&comp.elt),
                Expr::SetComp(comp) => self.expr_stack.push(&comp.elt),
                Expr::Generator(comp) => self.expr_stack.push(&comp.elt),
                Expr::DictComp(comp) => {
                    self.expr_stack.push(&comp.value);
                    if let Some(key) = &comp.key {
                        self.expr_stack.push(key);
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

    /// Sort top-level roots and bucket nested children in source order once after collection completes.
    fn finalize(mut self) -> StringAnnotations {
        let entry_count = self.out.entries.len();
        if entry_count == 0 {
            return self.out;
        }
        let mut main_entries: Vec<RootEntry> = Vec::with_capacity(entry_count);
        let mut sub_entries: Vec<SubChildEntry> = Vec::with_capacity(entry_count);
        for (idx, entry) in self.out.entries.iter().enumerate() {
            let ann_idx = AnnotationIdx(idx);
            let start = u32::from(entry.parent_span.start);
            let end = u32::from(entry.parent_span.end);
            match entry.parent_origin {
                AnnotationOrigin::Main => main_entries.push(RootEntry {
                    start,
                    end,
                    idx: ann_idx,
                }),
                AnnotationOrigin::SubAst(parent) => sub_entries.push(SubChildEntry {
                    parent: parent.0,
                    start,
                    end,
                    idx: ann_idx,
                }),
            }
        }
        if main_entries.len() > 1 {
            main_entries.sort_unstable_by_key(|entry| (entry.start, entry.end));
        }
        self.out.main_roots = Vec::with_capacity(main_entries.len());
        for entry in main_entries {
            self.out.main_roots.push(entry.idx);
        }
        if sub_entries.len() > 1 {
            sub_entries.sort_unstable_by_key(|entry| (entry.parent, entry.start, entry.end));
        }
        self.out.sub_children = vec![Vec::new(); entry_count];
        for entry in sub_entries {
            if let Some(children) = self.out.sub_children.get_mut(entry.parent) {
                children.push(entry.idx);
            }
        }
        self.out
    }
}

/// Zero-sized dialect policy distinguishing `.py` modules (with/without typing helper calls) from `.pyi` stubs.
pub(super) trait AnnotationDialect {
    /// Inspect one non-annotation value expression if this dialect tracks typing helpers or stub carriers.
    fn on_value_expr<'ast>(val: &'ast Expr, collector: &mut AnnotationCollector<'ast, '_>);

    /// Handle the value expression of an annotated assignment (`x: T = val`).
    fn on_ann_assign_value<'ast>(
        ann: &'ast StmtAnnAssign,
        val: &'ast Expr,
        collector: &mut AnnotationCollector<'ast, '_>,
    );

    /// Queue value-expression children of a subscript, parsing stub type-carrier slices as annotations.
    fn push_value_subscript<'ast>(
        sub: &'ast ExprSubscript,
        collector: &mut AnnotationCollector<'ast, '_>,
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
    fn on_value_expr<'ast>(_: &'ast Expr, _: &mut AnnotationCollector<'ast, '_>) {}

    #[inline]
    fn on_ann_assign_value<'ast>(
        _: &'ast StmtAnnAssign,
        _: &'ast Expr,
        _: &mut AnnotationCollector<'ast, '_>,
    ) {
    }

    #[inline]
    fn push_value_subscript<'ast>(_: &'ast ExprSubscript, _: &mut AnnotationCollector<'ast, '_>) {}
}

impl AnnotationDialect for ModuleTypingCallDialect {
    #[inline]
    fn on_value_expr<'ast>(val: &'ast Expr, collector: &mut AnnotationCollector<'ast, '_>) {
        collector.visit_value_expr::<Self>(val);
    }

    #[inline]
    fn on_ann_assign_value<'ast>(
        _: &'ast StmtAnnAssign,
        val: &'ast Expr,
        collector: &mut AnnotationCollector<'ast, '_>,
    ) {
        collector.visit_value_expr::<Self>(val);
    }

    #[inline]
    fn push_value_subscript<'ast>(
        sub: &'ast ExprSubscript,
        collector: &mut AnnotationCollector<'ast, '_>,
    ) {
        collector.expr_stack.push(&sub.slice);
        collector.expr_stack.push(&sub.value);
    }
}

impl AnnotationDialect for StubDialect {
    #[inline]
    fn on_value_expr<'ast>(val: &'ast Expr, collector: &mut AnnotationCollector<'ast, '_>) {
        collector.visit_value_expr::<Self>(val);
    }

    fn on_ann_assign_value<'ast>(
        ann: &'ast StmtAnnAssign,
        val: &'ast Expr,
        collector: &mut AnnotationCollector<'ast, '_>,
    ) {
        if matches!(trailing_name(&ann.annotation), TrailingName::Named(name) if name.0 == TYPING_TYPE_ALIAS)
        {
            visit_ann_expr(
                val,
                collector.source,
                AnnotationOrigin::Main,
                OuterSpan::Direct,
                NestingDepth(0),
                &mut collector.out,
            );
        }
        collector.visit_value_expr::<Self>(val);
    }

    fn push_value_subscript<'ast>(
        sub: &'ast ExprSubscript,
        collector: &mut AnnotationCollector<'ast, '_>,
    ) {
        if let TrailingName::Named(head) = trailing_name(&sub.value) {
            if head.0 == TYPING_ANNOTATED {
                if let Expr::Tuple(tup) = sub.slice.as_ref() {
                    if let Some(first) = tup.elts.first() {
                        visit_ann_expr(
                            first,
                            collector.source,
                            AnnotationOrigin::Main,
                            OuterSpan::Direct,
                            NestingDepth(0),
                            &mut collector.out,
                        );
                    }
                    collector.expr_stack.extend(tup.elts.iter().skip(1).rev());
                } else {
                    visit_ann_expr(
                        &sub.slice,
                        collector.source,
                        AnnotationOrigin::Main,
                        OuterSpan::Direct,
                        NestingDepth(0),
                        &mut collector.out,
                    );
                }
                collector.expr_stack.push(&sub.value);
                return;
            }
            if head.0 != TYPING_LITERAL && TYPE_CARRIER_SUBSCRIPTS.contains(&head.0) {
                visit_ann_expr(
                    &sub.slice,
                    collector.source,
                    AnnotationOrigin::Main,
                    OuterSpan::Direct,
                    NestingDepth(0),
                    &mut collector.out,
                );
                collector.expr_stack.push(&sub.value);
                return;
            }
        }
        collector.expr_stack.push(&sub.slice);
        collector.expr_stack.push(&sub.value);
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
    let mut collector = AnnotationCollector::new(source);
    match module {
        Mod::Module(body) => {
            collector.visit_stmts::<D>(&body.body);
        }
        Mod::Expression(expr) => {
            D::on_value_expr(&expr.body, &mut collector);
        }
    }
    collector.finalize()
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
