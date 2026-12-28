//! Lazy semantic/binding-target orchestration, scratch reuse, and preorder walker for `RuffTreeReader`.

use super::super::super::constants::{TARGET_RENDER_BUF_SOFT_CAP, TEXT_SCRATCH_SOFT_CAP};
use super::super::super::passes::semantic::OccSummary;
use super::super::super::passes::{
    annotations, binding_target, facts, semantic_arena, semantic_qual, token_masks, walk,
};
use super::super::super::schemas;
use super::super::super::types::{
    AnnotationLookup, AnnotationOrigin, AnnotationSource, FactBytesLookup, PackedOrigin,
    ParentNode, PyInterestTable, PyNode, ScopedSpan, SourceText, SpanKey, TokenKindMasks,
};
use super::super::TreePoint;
use super::RuffTreeReader;
use crate::domain::labels::types::Field;
use crate::domain::nodes::types::Node;
use crate::domain::syntax::types::{self as syntax_types, Kind};
use crate::domain::tokens::types::Token;
use ruff_python_ast::AnyNodeRef;
use ruff_python_ast::token::Token as RuffToken;
use ruff_text_size::Ranged as _;
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::syntax_tree::interface::{
    PreorderVisitorServicePort, PreorderWalkServicePort, SyntaxTreeServicePort as _,
};
use ryo_language::walk::concepts::syntax_tree::schema::{
    BindingNodeFilter, FactBytesMatch, SemanticEdge, SemanticSummaryMask, SyntaxToken,
};
use ryo_language::{ByteSpan, FieldCode, Flag, Instruments, Offset, SyntaxProperty};

impl<'ast, I> RuffTreeReader<'ast, I> {
    /// Byte span of `node` (full source for root `ModModule`, outer span for decoded sub-ASTs).
    pub(super) fn node_span(&self, node: PyNode<'ast>) -> ByteSpan {
        if let AnnotationOrigin::SubAst(idx) = node.origin
            && let Some(entry) = self.annotations.entries.get(idx.0)
            && let AnnotationSource::Decoded { outer_span, .. } = &entry.source
        {
            return *outer_span;
        }
        self.raw_node_span(node)
    }

    /// Raw byte span within `node`'s owning source buffer (main file or decoded annotation text).
    #[inline]
    pub(super) fn raw_node_span(&self, node: PyNode<'ast>) -> ByteSpan {
        match node.parent {
            ParentNode::Root => ByteSpan {
                start: Offset::from(0),
                end: self.source_len,
            },
            ParentNode::Node(_) => ByteSpan {
                start: Offset::from(node.ast.range().start().to_u32()),
                end: Offset::from(node.ast.range().end().to_u32()),
            },
        }
    }

    /// Collision-free source-side semantic key pairing origin, raw span, and native Ruff `NodeKind`.
    #[inline]
    pub(super) fn node_target(
        &self,
        node: PyNode<'ast>,
    ) -> super::super::super::passes::semantic_types::SemanticTarget {
        super::super::super::passes::semantic_types::SemanticTarget {
            span: ScopedSpan {
                origin: PackedOrigin::from_origin(node.origin),
                span: SpanKey::from(self.raw_node_span(node)),
            },
            kind: node.ast.kind(),
        }
    }

    /// Token slice owning `node` (main file or parsed stringized annotation).
    pub(super) fn node_tokens(&self, node: PyNode<'ast>) -> &[RuffToken] {
        match node.origin {
            AnnotationOrigin::Main => self.parsed.tokens(),
            AnnotationOrigin::SubAst(idx) => match self.annotations.entries.get(idx.0) {
                Some(entry) => entry.parsed.tokens(),
                None => &[],
            },
        }
    }

    /// Source text buffer owning `node` (main file or decoded stringized annotation).
    pub(super) fn node_source(&self, node: PyNode<'ast>) -> SourceText<'_> {
        match node.origin {
            AnnotationOrigin::Main => self.source,
            AnnotationOrigin::SubAst(idx) => match self.annotations.entries.get(idx.0) {
                Some(entry) => match &entry.source {
                    AnnotationSource::Direct => self.source,
                    AnnotationSource::Decoded { text, .. } => SourceText(text.0.as_ref()),
                },
                None => self.source,
            },
        }
    }

    /// Append a parsed PEP 484 stringized annotation root child if `node` is a recorded literal.
    pub(super) fn push_annotation_child(&self, node: PyNode<'ast>, out: &mut Vec<PyNode<'ast>>) {
        if let AnyNodeRef::ExprStringLiteral(lit) = node.ast
            && let AnnotationLookup::Found(idx) =
                annotations::lookup(self.annotations, node.origin, SpanKey::from(lit.range()))
            && let Some(entry) = self.annotations.entries.get(idx.0)
        {
            let ast = AnyNodeRef::from(entry.parsed.expr());
            out.push(PyNode {
                ast,
                parent: ParentNode::Node(node.ast),
                kind: schemas::node_kind_bits(ast, node.strings),
                field: Field::Value,
                field_code: FieldCode::from(Field::Value),
                strings: node.strings,
                origin: AnnotationOrigin::SubAst(idx),
            });
        }
    }

    /// Compute or borrow the lazy lexical token presence, adjacency, and absent-node masks.
    #[inline]
    pub(super) fn masks(&self) -> &TokenKindMasks {
        self.token_kinds.get_or_init(|| {
            token_masks::build_token_kind_masks(
                self.manifest_error,
                self.source,
                self.parsed.tokens(),
                self.annotations,
            )
        })
    }

    /// Whether `ast` can possibly resolve to a non-empty `SyntaxProperty::QualifiedName` in this file.
    ///
    /// Returns `Flag::Lowered` without building `PySemantic` when `ast` is not a `Load`-context
    /// `ExprName`/`ExprAttribute` chain, or when the file has zero `import` tokens and the chain
    /// root is neither a version-appropriate builtin/magic global nor a class dunder (`__module__`/`__qualname__`).
    #[inline]
    pub(super) fn can_have_qualified_name(&self, ast: AnyNodeRef<'_>) -> Flag {
        let semantic_qual::LoadHead::Name(head) = semantic_qual::load_chain_head(ast) else {
            return Flag::Lowered;
        };
        if self.semantic_built.get() == Flag::Raised {
            return Flag::Raised;
        }
        let import_bits = const { syntax_types::kind_bits(Kind::Node(Node::Import)) };
        if self.masks().absent_nodes[import_bits] == Flag::Lowered {
            return Flag::Raised;
        }
        if matches!(head.0, "__module__" | "__qualname__")
            || semantic_arena::is_builtin_name(head, self.target_version, self.source_type)
                == Flag::Raised
        {
            Flag::Raised
        } else {
            Flag::Lowered
        }
    }

    /// Ensure the reusable `PySemantic` tables are populated for this file.
    #[inline]
    pub(super) fn ensure_semantic(&self) -> Result<(), WalkError>
    where
        I: Instruments,
    {
        if self.semantic_built.get() == Flag::Lowered {
            self.build_semantic_cold()?;
        }
        Ok(())
    }

    /// Cold path building `PySemantic` in place inside the worker-local `RuffTreeStorage`.
    #[cold]
    fn build_semantic_cold(&self) -> Result<(), WalkError>
    where
        I: Instruments,
    {
        let built = self.instruments.measure(TreePoint::Semantic.into(), || {
            let mut sem = self.semantic.borrow_mut();
            let mut scratch = self.semantic_scratch.borrow_mut();
            sem.build_into(
                self.parsed.syntax(),
                self.source_type,
                self.target_version,
                self.annotations,
                &mut scratch,
            )
        });
        built?;
        self.semantic_built.set(Flag::Raised);
        Ok(())
    }

    /// Ensure the reusable `BindingTargetTable` is populated for this file (requires built semantics).
    #[inline]
    pub(super) fn ensure_binding_targets(&self)
    where
        I: Instruments,
    {
        if self.binding_targets_built.get() == Flag::Lowered {
            self.build_binding_targets_cold();
        }
    }

    /// Cold path populating the worker-local `BindingTargetTable` under `TreePoint::Semantic`.
    #[cold]
    fn build_binding_targets_cold(&self)
    where
        I: Instruments,
    {
        self.instruments.measure(TreePoint::Semantic.into(), || {
            let sem = self.semantic.borrow();
            let mut scratch = self.binding_target_scratch.borrow_mut();
            let mut targets = self.binding_targets.borrow_mut();
            binding_target::build_lazy_targets_into(
                self.parsed.syntax(),
                self.annotations,
                &sem,
                &mut scratch,
                &mut targets,
            );
        });
        self.binding_targets_built.set(Flag::Raised);
    }

    /// Take the reusable worker-local UTF-8 scratch buffer (avoiding `RefCell` borrow across callbacks).
    #[inline]
    fn take_text_scratch(&self) -> String {
        core::mem::take(*self.text_scratch.borrow_mut())
    }

    /// Return `scratch` to the worker-local slot with bounded retained capacity.
    #[inline]
    fn restore_text_scratch(&self, mut scratch: String) {
        scratch.clear();
        if scratch.capacity() > TEXT_SCRATCH_SOFT_CAP {
            scratch.shrink_to(TEXT_SCRATCH_SOFT_CAP);
        }
        **self.text_scratch.borrow_mut() = scratch;
    }

    /// Render `SyntaxProperty::BindingTarget` into the worker-local buffer and pass it to `inspect`.
    pub(super) fn with_binding_target_bytes<R>(
        &self,
        node: PyNode<'ast>,
        mut inspect: impl FnMut(&[u8]) -> R,
    ) -> Result<FactBytesMatch<R>, WalkError>
    where
        I: Instruments,
    {
        self.ensure_semantic()?;
        self.ensure_binding_targets();
        let mut buf = core::mem::take(*self.target_render_buf.borrow_mut());
        buf.clear();
        let rendered = {
            let sem = self.semantic.borrow();
            let targets = self.binding_targets.borrow();
            sem.render_binding_target_into(self.node_target(node), &targets, &mut buf)
        };
        let outcome = match rendered {
            Ok(Flag::Raised) => Ok(FactBytesMatch::Found(inspect(&buf))),
            Ok(Flag::Lowered) => Ok(FactBytesMatch::Absent),
            Err(err) => Err(err),
        };
        buf.clear();
        if buf.capacity() > TARGET_RENDER_BUF_SOFT_CAP {
            buf.shrink_to(TARGET_RENDER_BUF_SOFT_CAP);
        }
        **self.target_render_buf.borrow_mut() = buf;
        outcome
    }

    /// Filter comments and remap decoded spans on tokens emitted from a stringized annotation sub-AST.
    pub(super) fn finalize_sub_ast_tokens(
        &self,
        origin: AnnotationOrigin,
        out_start: usize,
        out: &mut Vec<SyntaxToken>,
    ) {
        let AnnotationOrigin::SubAst(idx) = origin else {
            return;
        };
        let comment_kind = syntax_types::kind_bits(Kind::Token(Token::Comment));
        let mut kept_idx = 0_usize;
        out.retain(|tok| {
            let keep = kept_idx < out_start || tok.kind != comment_kind;
            kept_idx += 1;
            keep
        });
        if let Some(entry) = self.annotations.entries.get(idx.0)
            && let AnnotationSource::Decoded { outer_span, .. } = &entry.source
            && let Some(added) = out.get_mut(out_start..)
        {
            for tok in added {
                tok.span = *outer_span;
            }
        }
    }

    /// Evaluate a scratch-formatted local fact into `inspect` without holding a `RefCell` borrow.
    pub(super) fn with_scratch_fact_bytes<R>(
        &self,
        node: PyNode<'ast>,
        property: SyntaxProperty,
        mut inspect: impl FnMut(&[u8]) -> R,
    ) -> FactBytesMatch<R> {
        let mut scratch = self.take_text_scratch();
        let found =
            facts::write_scratch_fact(node.ast, self.node_source(node), property, &mut scratch);
        let outcome = if found == Flag::Raised {
            FactBytesMatch::Found(inspect(scratch.as_bytes()))
        } else {
            FactBytesMatch::Absent
        };
        self.restore_text_scratch(scratch);
        outcome
    }

    /// Borrowed `RuffTreeReader` lookup projection helper for `FactBytesLookup` -> `FactBytesMatch`.
    #[inline]
    pub(super) fn map_bytes_lookup<R>(lookup: FactBytesLookup<R>) -> FactBytesMatch<R> {
        match lookup {
            FactBytesLookup::Found(value) => FactBytesMatch::Found(value),
            FactBytesLookup::Absent => FactBytesMatch::Absent,
        }
    }

    /// Resolve a semantic edge anchor after ensuring lazy semantic tables are built.
    #[inline]
    pub(super) fn resolve_anchor(
        &self,
        node: PyNode<'ast>,
        edge: SemanticEdge,
    ) -> super::super::super::passes::semantic_types::SemanticAnchor
    where
        I: Instruments,
    {
        self.ensure_semantic_infallible();
        self.semantic
            .borrow()
            .semantic_anchor(self.node_target(node), edge)
    }

    /// Ensure semantic tables are built on infallible queries, failing loudly on internal invariant violation.
    #[inline]
    pub(super) fn ensure_semantic_infallible(&self)
    where
        I: Instruments,
    {
        if self.semantic_built.get() == Flag::Lowered {
            let built = self.build_semantic_cold();
            let valid = matches!(built, Ok(()));
            assert!(valid, "semantic arena handle invariant violated");
        }
    }

    /// Populate `out` with binding nodes matching `filter` in deterministic preorder order
    /// without building unused filter buckets.
    pub(super) fn collect_binding_nodes(
        &self,
        filter: BindingNodeFilter,
        out: &mut Vec<PyNode<'ast>>,
    ) where
        I: Instruments,
    {
        out.clear();
        self.ensure_semantic_infallible();
        let sem = self.semantic.borrow();
        if sem.has_occurrences() == Flag::Lowered {
            return;
        }
        let required_bit = match filter {
            BindingNodeFilter::ZeroRead => SemanticSummaryMask::HAS_ZERO_READ_BINDING,
            BindingNodeFilter::ZeroValueRead => SemanticSummaryMask::HAS_ZERO_VALUE_READ_BINDING,
            BindingNodeFilter::SingleRead => SemanticSummaryMask::HAS_SINGLE_READ_BINDING,
            BindingNodeFilter::Unbound => SemanticSummaryMask::HAS_UNBOUND_NAME,
            BindingNodeFilter::AlternativeDeclarations => SemanticSummaryMask::HAS_ALT_DECL_BINDING,
            BindingNodeFilter::Shadowed => SemanticSummaryMask::HAS_SHADOWED_BINDING,
            BindingNodeFilter::WriteWithoutRead => SemanticSummaryMask::HAS_WRITE_WITHOUT_READ,
            BindingNodeFilter::AllBindings => SemanticSummaryMask::EMPTY,
        };
        if required_bit != SemanticSummaryMask::EMPTY
            && sem.summary.contains(required_bit) == Flag::Lowered
        {
            return;
        }
        let prune_main = if self.annotations.entries.is_empty() {
            Flag::Raised
        } else {
            Flag::Lowered
        };
        let main_spans = if prune_main == Flag::Raised {
            let spans = sem.collect_filtered_occurrence_spans(required_bit);
            if spans.is_empty() {
                return;
            }
            spans
        } else {
            Vec::new()
        };
        let mut stack = Vec::with_capacity(64_usize);
        let mut children = Vec::with_capacity(16_usize);
        stack.push(self.root());
        while let Some(node) = stack.pop() {
            if prune_main == Flag::Raised {
                let span = self.raw_node_span(node);
                let first = main_spans.partition_point(|cand| cand.start < span.start);
                if main_spans
                    .get(first)
                    .is_none_or(|cand| cand.start >= span.end)
                {
                    continue;
                }
            }
            let target = self.node_target(node);
            if let OccSummary::Present(mask) = sem.classify_target(target)
                && (required_bit == SemanticSummaryMask::EMPTY
                    || mask.contains(required_bit) == Flag::Raised)
            {
                out.push(node);
            }
            children.clear();
            self.children(node, &mut children);
            for child in children.iter().rev().copied() {
                stack.push(child);
            }
        }
    }
}

/// Bound preorder traversal session pairing a `RuffTreeReader` with one engine visitor.
pub(crate) struct RuffPreorderWalkService<'a, T, V> {
    /// Borrowed Ruff syntax tree view.
    tree: &'a T,
    /// Engine-owned preorder callback.
    visitor: &'a mut V,
}

impl<'a, T, V> From<(&'a T, &'a mut V)> for RuffPreorderWalkService<'a, T, V> {
    fn from((tree, visitor): (&'a T, &'a mut V)) -> Self {
        Self { tree, visitor }
    }
}

impl<'ast, I, V> PreorderWalkServicePort for RuffPreorderWalkService<'_, RuffTreeReader<'ast, I>, V>
where
    I: Instruments,
    V: PreorderVisitorServicePort<PyNode<'ast>>,
{
    fn run(self) -> Result<(), WalkError> {
        let active_table = PyInterestTable::from_fn(|kind_bits| self.visitor.interest(kind_bits));
        let structural_table =
            PyInterestTable::from_fn(|kind_bits| self.visitor.structural_interest(kind_bits));
        walk::walk_preorder(
            self.tree.root(),
            self.tree.source_len,
            self.tree.annotations,
            &active_table,
            &structural_table,
            self.visitor,
        )
    }
}
