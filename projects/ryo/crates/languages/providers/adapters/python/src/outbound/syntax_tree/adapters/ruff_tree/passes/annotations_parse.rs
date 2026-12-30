//! Stringized annotation parsing, collector state, and sub-AST recording for `ruff_tree`.

use super::super::constants::{TYPING_ANNOTATED, TYPING_LITERAL};
use super::super::types::{
    AnnotationIdx, AnnotationOrigin, DecodedAnnotationText, IdentSlice, PackedOrigin, ScopedSpan,
    SourceText, SpanKey,
};
use super::dismantle::{AnnotationSource, ParsedAnnotation, StringAnnotations};
use ruff_python_ast::{Expr, ExprStringLiteral, ExprSubscript, Operator, Stmt, StringFlags as _};
use ruff_text_size::Ranged as _;
use rustc_hash::{FxBuildHasher, FxHashMap};
use ryo_language::{ByteSpan, Offset};

/// Whether the current annotation expression lives directly in the main source or in a decoded buffer.
#[derive(Clone, Copy)]
enum OuterSpan {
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

/// Dialect policy distinguishing `.py` modules (plain vs typing calls) from `.pyi` stubs.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum AnnotationDialect {
    /// `.py` module without typing helper call markers (skips value expressions).
    ModulePlain,
    /// `.py` module that may contain typing helper calls (`cast`, `TypeVar`, etc.).
    ModuleTypingCall,
    /// `.pyi` PEP 484 stub file.
    Stub,
}

/// Worklist item for unified iterative statement and value-expression annotation collection.
pub(super) enum AnnWalkItem<'ast> {
    /// Statement awaiting annotation extraction and child queueing.
    Stmt(&'ast Stmt),
    /// Value expression awaiting typing helper call or stub carrier inspection.
    ValueExpr(&'ast Expr),
}

/// Child expression to descend into when traversing a borrowed subscript in annotation position.
#[derive(Clone, Copy)]
enum SubscriptVisit<'a> {
    /// Skip the subscript slice (`Literal[...]` or empty `Annotated[]`).
    Skip,
    /// Descend into the extracted type-expression slice.
    Push(&'a Expr),
}

/// Index range into [`StringAnnotations::entries`] for one breadth-first nesting depth level.
#[derive(Clone, Copy)]
struct LevelRange {
    /// First entry index at this nesting depth (inclusive).
    start: AnnotationIdx,
    /// One-past-the-end entry index at this nesting depth (exclusive).
    end: AnnotationIdx,
}

/// Newly parsed annotation entry buffered while borrowing an enclosing sub-AST read-only.
struct PendingAnnotation {
    /// Deduplication key `(origin, span)` for `StringAnnotations::by_span`.
    key: ScopedSpan,
    /// Parsed sub-AST and source-mapping metadata.
    entry: ParsedAnnotation,
}

/// Borrowed worklist frame pairing a parent sub-AST origin with one expression awaiting traversal.
struct SubExprFrame<'a> {
    /// Owning sub-AST entry index in [`StringAnnotations::entries`].
    parent: AnnotationIdx,
    /// Borrowed expression node inside that sub-AST.
    expr: &'a Expr,
}

/// Reusable local worklist stack for flat iterative borrowed sub-AST traversal.
struct SubWorkStack<'a>(Vec<SubExprFrame<'a>>);

impl<'a> SubWorkStack<'a> {
    /// Push non-literal children of one sub-AST expression frame onto `self.0`.
    fn push_children(&mut self, frame: SubExprFrame<'a>) {
        let parent = frame.parent;
        match frame.expr {
            Expr::Subscript(sub) => {
                let target = match trailing_name(&sub.value) {
                    TrailingName::Named(head) if head.0 == TYPING_LITERAL => SubscriptVisit::Skip,
                    TrailingName::Named(head) if head.0 == TYPING_ANNOTATED => {
                        if let Expr::Tuple(tup) = sub.slice.as_ref() {
                            match tup.elts.first() {
                                Some(first) => SubscriptVisit::Push(first),
                                None => SubscriptVisit::Skip,
                            }
                        } else {
                            SubscriptVisit::Push(&sub.slice)
                        }
                    }
                    TrailingName::Absent | TrailingName::Named(_) => {
                        SubscriptVisit::Push(&sub.slice)
                    }
                };
                if let SubscriptVisit::Push(child) = target {
                    self.0.push(SubExprFrame {
                        parent,
                        expr: child,
                    });
                }
            }
            Expr::BinOp(bin) if bin.op == Operator::BitOr => {
                self.0.push(SubExprFrame {
                    parent,
                    expr: &bin.right,
                });
                self.0.push(SubExprFrame {
                    parent,
                    expr: &bin.left,
                });
            }
            Expr::Tuple(tup) => {
                self.0.extend(
                    tup.elts
                        .iter()
                        .rev()
                        .map(|expr| SubExprFrame { parent, expr }),
                );
            }
            Expr::List(list) => {
                self.0.extend(
                    list.elts
                        .iter()
                        .rev()
                        .map(|expr| SubExprFrame { parent, expr }),
                );
            }
            Expr::StringLiteral(_)
            | Expr::BinOp(_)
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

/// Reusable local worklist stack for flat iterative borrowed annotation traversal.
struct AnnWorkStack<'a>(Vec<&'a Expr>);

impl<'a> AnnWorkStack<'a> {
    /// Push non-literal children of a borrowed annotation expression onto the stack.
    fn push_children(&mut self, expr: &'a Expr) {
        match expr {
            Expr::Subscript(sub) => {
                if let SubscriptVisit::Push(target) = ann_subscript_target(sub) {
                    self.0.push(target);
                }
            }
            Expr::BinOp(bin) if bin.op == Operator::BitOr => {
                self.0.push(&bin.right);
                self.0.push(&bin.left);
            }
            Expr::Tuple(tup) => {
                self.0.extend(tup.elts.iter().rev());
            }
            Expr::List(list) => {
                self.0.extend(list.elts.iter().rev());
            }
            Expr::StringLiteral(_)
            | Expr::BinOp(_)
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

/// Sort key for one top-level annotation root prior to finalizing [`StringAnnotations::main_roots`].
struct RootEntry {
    /// Byte offset where the annotation literal starts.
    start: Offset,
    /// Byte offset where the annotation literal ends.
    end: Offset,
    /// Index of the entry in [`StringAnnotations::entries`].
    idx: AnnotationIdx,
}

/// Sort key for one nested annotation child prior to bucketing [`StringAnnotations::sub_children`].
struct SubChildEntry {
    /// Parent entry index in [`StringAnnotations::entries`].
    parent: AnnotationIdx,
    /// Byte offset where the nested annotation literal starts.
    start: Offset,
    /// Byte offset where the nested annotation literal ends.
    end: Offset,
    /// Index of the child entry in [`StringAnnotations::entries`].
    idx: AnnotationIdx,
}

/// Cohesive mutable state shared across statement, value-expression, and annotation traversal.
pub(super) struct AnnotationCollector<'ast, 'src> {
    /// Active source dialect controlling value-expression and stub-carrier traversal.
    pub(super) dialect: AnnotationDialect,
    /// Source buffer of the module being collected.
    pub(super) source: SourceText<'src>,
    /// Unified iterative worklist for statement and value-expression traversal.
    pub(super) walk_stack: Vec<AnnWalkItem<'ast>>,
    /// Reusable staging buffer for nested annotations parsed while borrowing a parent entry.
    pending_subs: Vec<PendingAnnotation>,
    /// Accumulated table of parsed PEP 484 stringized annotations.
    pub(super) out: StringAnnotations,
}

impl<'ast, 'src> AnnotationCollector<'ast, 'src> {
    /// Construct a collector for a `.py` module without typing helper call markers.
    pub(super) fn for_module_plain(source: SourceText<'src>) -> Self {
        Self {
            dialect: AnnotationDialect::ModulePlain,
            source,
            walk_stack: Vec::new(),
            pending_subs: Vec::new(),
            out: empty(),
        }
    }

    /// Construct a collector for a `.py` module that may contain typing helper calls.
    pub(super) fn for_module_typing(source: SourceText<'src>) -> Self {
        Self {
            dialect: AnnotationDialect::ModuleTypingCall,
            source,
            walk_stack: Vec::new(),
            pending_subs: Vec::new(),
            out: empty(),
        }
    }

    /// Construct a collector for a `.pyi` PEP 484 stub file.
    pub(super) fn for_stub(source: SourceText<'src>) -> Self {
        Self {
            dialect: AnnotationDialect::Stub,
            source,
            walk_stack: Vec::new(),
            pending_subs: Vec::new(),
            out: empty(),
        }
    }

    /// Queue one non-annotation value expression onto `self.walk_stack` when the dialect inspects values.
    #[inline]
    pub(super) fn queue_value_expr(&mut self, val: &'ast Expr) {
        if self.dialect != AnnotationDialect::ModulePlain {
            self.walk_stack.push(AnnWalkItem::ValueExpr(val));
        }
    }

    /// Iteratively visit a main-file type-annotation expression and up to 3 nested stringized levels.
    pub(super) fn visit_main_ann(&mut self, root: &Expr) {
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
        let level1_start = AnnotationIdx(self.out.entries.len());
        let mut stack = AnnWorkStack(vec![root]);
        while let Some(expr) = stack.0.pop() {
            if let Expr::StringLiteral(lit) = expr {
                self.record_main_literal(lit);
            } else {
                stack.push_children(expr);
            }
        }
        let level1 = LevelRange {
            start: level1_start,
            end: AnnotationIdx(self.out.entries.len()),
        };
        let level2 = self.expand_depth_level(level1);
        let level3 = self.expand_depth_level(level2);
        let LevelRange { .. } = self.expand_depth_level(level3);
    }

    /// Parse and store one main-file stringized annotation literal into `self.out`.
    fn record_main_literal(&mut self, lit: &ExprStringLiteral) {
        let key = ScopedSpan {
            origin: PackedOrigin::from(AnnotationOrigin::Main),
            span: SpanKey::from(lit.range()),
        };
        if self.out.by_span.contains_key(&key) {
            return;
        }
        let ParsedLiteral::Parsed(entry) =
            parse_annotation_literal(lit, AnnotationOrigin::Main, self.source, OuterSpan::Direct)
        else {
            return;
        };
        let idx = AnnotationIdx(self.out.entries.len());
        self.out.entries.push(entry);
        if let Some(prev) = self.out.by_span.insert(key, idx) {
            debug_assert!(
                prev.0 < self.out.entries.len(),
                "replaced annotation index must stay in bounds",
            );
        }
    }

    /// Expand one entire breadth-first nesting level read-only in a single flat worklist pass.
    fn expand_depth_level(&mut self, level: LevelRange) -> LevelRange {
        let next_start = AnnotationIdx(self.out.entries.len());
        if level.start.0 >= level.end.0 {
            return LevelRange {
                start: next_start,
                end: next_start,
            };
        }
        self.pending_subs.clear();
        if self.pending_subs.capacity() > 64_usize {
            self.pending_subs.shrink_to(64_usize);
        }
        if let Some(slice) = self.out.entries.get(level.start.0..level.end.0) {
            let mut stack = SubWorkStack(
                slice
                    .iter()
                    .enumerate()
                    .map(|(offset, entry)| SubExprFrame {
                        parent: AnnotationIdx(level.start.0 + offset),
                        expr: entry.parsed.expr(),
                    })
                    .collect(),
            );
            while let Some(frame) = stack.0.pop() {
                if let Expr::StringLiteral(lit) = frame.expr {
                    let origin = AnnotationOrigin::SubAst(frame.parent);
                    let key = ScopedSpan {
                        origin: PackedOrigin::from(origin),
                        span: SpanKey::from(lit.range()),
                    };
                    if !self.out.by_span.contains_key(&key)
                        && let Some(parent_entry) = self.out.entries.get(frame.parent.0)
                    {
                        let (source, outer) = match &parent_entry.source {
                            AnnotationSource::Direct => (self.source, OuterSpan::Direct),
                            AnnotationSource::Decoded { text, outer_span } => {
                                (SourceText(text.0.as_ref()), OuterSpan::Decoded(*outer_span))
                            }
                        };
                        if let ParsedLiteral::Parsed(entry) =
                            parse_annotation_literal(lit, origin, source, outer)
                        {
                            self.pending_subs.push(PendingAnnotation { key, entry });
                        }
                    }
                } else {
                    stack.push_children(frame);
                }
            }
        }
        for pending in self.pending_subs.drain(..) {
            if self.out.by_span.contains_key(&pending.key) {
                continue;
            }
            let idx = AnnotationIdx(self.out.entries.len());
            self.out.entries.push(pending.entry);
            if let Some(prev) = self.out.by_span.insert(pending.key, idx) {
                debug_assert!(
                    prev.0 < self.out.entries.len(),
                    "replaced annotation index must stay in bounds",
                );
            }
        }
        LevelRange {
            start: next_start,
            end: AnnotationIdx(self.out.entries.len()),
        }
    }

    /// Sort top-level roots and bucket nested children in source order once after collection completes.
    pub(super) fn finalize(mut self) -> StringAnnotations {
        let entry_count = self.out.entries.len();
        if entry_count == 0 {
            return self.out;
        }
        let mut main_entries: Vec<RootEntry> = Vec::with_capacity(entry_count);
        let mut sub_entries: Vec<SubChildEntry> = Vec::with_capacity(entry_count);
        for (idx, entry) in self.out.entries.iter().enumerate() {
            let ann_idx = AnnotationIdx(idx);
            let start = entry.parent_span.start;
            let end = entry.parent_span.end;
            match entry.parent_origin {
                AnnotationOrigin::Main => main_entries.push(RootEntry {
                    start,
                    end,
                    idx: ann_idx,
                }),
                AnnotationOrigin::SubAst(parent) => sub_entries.push(SubChildEntry {
                    parent,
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
            if let Some(children) = self.out.sub_children.get_mut(entry.parent.0) {
                children.push(entry.idx);
            }
        }
        self.out
    }
}

/// Allocate an empty per-file table of parsed PEP 484 stringized annotation sub-ASTs.
pub(super) fn empty() -> StringAnnotations {
    StringAnnotations {
        entries: Vec::new(),
        by_span: FxHashMap::with_hasher(FxBuildHasher),
        main_roots: Vec::new(),
        sub_children: Vec::new(),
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

/// Resolve the child expression to visit for a borrowed subscript inside a type-annotation position.
fn ann_subscript_target(sub: &ExprSubscript) -> SubscriptVisit<'_> {
    let TrailingName::Named(head) = trailing_name(&sub.value) else {
        return SubscriptVisit::Push(&sub.slice);
    };
    if head.0 == TYPING_LITERAL {
        return SubscriptVisit::Skip;
    }
    if head.0 == TYPING_ANNOTATED {
        if let Expr::Tuple(tup) = sub.slice.as_ref() {
            return match tup.elts.first() {
                Some(first) => SubscriptVisit::Push(first),
                None => SubscriptVisit::Skip,
            };
        }
        return SubscriptVisit::Push(&sub.slice);
    }
    SubscriptVisit::Push(&sub.slice)
}

/// Outcome of parsing one stringized annotation literal into a [`ParsedAnnotation`].
enum ParsedLiteral {
    /// Literal failed to parse cleanly as a Python expression.
    Invalid,
    /// Successfully parsed sub-AST entry.
    Parsed(ParsedAnnotation),
}

/// Parse one PEP 484 stringized annotation literal without cloning any AST nodes.
fn parse_annotation_literal(
    lit: &ExprStringLiteral,
    origin: AnnotationOrigin,
    source: SourceText<'_>,
    outer: OuterSpan,
) -> ParsedLiteral {
    let outer_span = match outer {
        OuterSpan::Decoded(span) => span,
        OuterSpan::Direct => ByteSpan {
            start: Offset::from(lit.start().to_u32()),
            end: Offset::from(lit.end().to_u32()),
        },
    };
    let parent_span = ByteSpan {
        start: Offset::from(lit.start().to_u32()),
        end: Offset::from(lit.end().to_u32()),
    };
    if matches!(outer, OuterSpan::Direct)
        && !lit.value.is_implicit_concatenated()
        && let Some(part) = lit.value.iter().next()
        && let Some(start) = part
            .start()
            .to_usize()
            .checked_add(part.flags.opener_len().to_usize())
        && let Some(end) = part
            .end()
            .to_usize()
            .checked_sub(part.flags.closer_len().to_usize())
        && let Some(raw_inner) = source.0.get(start..end)
        && raw_inner == lit.value.to_str()
    {
        let Ok(parsed) = ruff_python_parser::parse_string_annotation(source.0, part) else {
            return ParsedLiteral::Invalid;
        };
        if !parsed.errors().is_empty() {
            return ParsedLiteral::Invalid;
        }
        return ParsedLiteral::Parsed(ParsedAnnotation {
            parsed,
            source: AnnotationSource::Direct,
            parent_origin: origin,
            parent_span,
        });
    }
    let decoded = DecodedAnnotationText(lit.value.to_str().into());
    let Ok(parsed) = ruff_python_parser::parse_expression(decoded.0.as_ref()) else {
        return ParsedLiteral::Invalid;
    };
    if !parsed.errors().is_empty() {
        return ParsedLiteral::Invalid;
    }
    ParsedLiteral::Parsed(ParsedAnnotation {
        parsed,
        source: AnnotationSource::Decoded {
            text: decoded,
            outer_span,
        },
        parent_origin: origin,
        parent_span,
    })
}
