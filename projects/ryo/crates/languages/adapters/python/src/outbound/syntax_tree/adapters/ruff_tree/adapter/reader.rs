//! Read-only `SyntaxTreeServicePort` and preorder walk view over `ruff_python_parser::Parsed<Mod>`.

use super::super::constants::TARGET_RENDER_BUF_SOFT_CAP;
use super::super::passes::annotations;
use super::super::passes::binding_target::{self, BindingTargetTable};
use super::super::passes::semantic::PySemantic;
use super::super::passes::semantic_types::{SemanticAnchor, SemanticScratch, SemanticTarget};
use super::super::passes::{
    children, facts, field_child, locate, symtable_check, token_masks, tokens, walk,
};
use super::super::schemas;
use super::super::types::{
    AnnotationLookup, AnnotationOrigin, AnnotationSource, FactBytesLookup, ManifestDiagnostic,
    PackedOrigin, ParentNode, PyInterestTable, PyNode, RuffTreeInput, ScopedSpan, SourceText,
    SpanKey, StringAnnotations, StringContext, TokenKindMasks, TokenScratch,
};
use super::TreePoint;
use crate::domain::labels::types::Field;
use crate::domain::node::interface::NodeServicePort;
use crate::domain::syntax::types::{self as syntax_types, Kind};
use crate::domain::tokens::types::Token;
use core::cell::{Cell, OnceCell, RefCell};
use ruff_python_ast::token::Token as RuffToken;
use ruff_python_ast::{AnyNodeRef, Mod, PythonVersion};
use ruff_python_parser::Parsed;
use ruff_text_size::Ranged as _;
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::syntax_stream::schema::{FlowRegion, RawComment, SyntaxValue};
use ryo_language::walk::concepts::syntax_tree::interface::{
    PreorderVisitorServicePort, PreorderWalkServicePort, SyntaxTreeServicePort,
};
use ryo_language::walk::concepts::syntax_tree::schema::{
    AbsentNodeMask, AnnotationKind, FieldChild, NodeFacts, NodeLookup, NodeOperator, SemanticEdge,
    SiblingEdges, SyntaxToken, TokenKindMasks as TreeTokenKindMasks, TokenSelection,
};
use ryo_language::{ByteSpan, FieldCode, Flag, Instruments, KindBits, Offset, SyntaxProperty};

/// Read-only pure language-fact view over one borrowed `ruff_python_parser::Parsed<Mod>`.
pub(super) struct RuffTreeReader<'ast, I> {
    /// Borrowed parsed module and pre-lexed token slice.
    pub(super) parsed: &'ast Parsed<Mod>,
    /// Borrowed table of parsed PEP 484 stringized annotation sub-ASTs.
    annotations: &'ast StringAnnotations,
    /// Validated UTF-8 (or byte-length-preserving repaired) source text.
    source: SourceText<'ast>,
    /// Source byte length for root span.
    source_len: Offset,
    /// Ruff Python dialect (`PySourceType::Python` or `PySourceType::Stub`).
    source_type: ruff_python_ast::PySourceType,
    /// Configured Python target version for semantic builtin resolution.
    target_version: PythonVersion,
    /// Validation error span when this file is an invalid `pyproject.toml` manifest.
    manifest_error: ManifestDiagnostic,
    /// Precomputed root field code (`Field::None`).
    root_field_code: FieldCode,
    /// Exclusive measurement kit.
    instruments: &'ast I,
    /// Lazy exact bitsets of lexical token kinds present and consecutive-significant adjacent.
    token_kinds: OnceCell<TokenKindMasks>,
    /// Lazily materialized file comments in byte order.
    comments: OnceCell<Box<[RawComment]>>,
    /// Raised once `semantic` has been populated for this file.
    semantic_built: Cell<Flag>,
    /// Borrowed worker-local unified Python semantic tables (reused across files).
    semantic: RefCell<&'ast mut PySemantic>,
    /// Borrowed worker-local transient semantic-driver scratch (reused across files).
    semantic_scratch: RefCell<&'ast mut SemanticScratch>,
    /// Borrowed worker-local token CSR scratch buffers (reused across files).
    pub(super) token_scratch: RefCell<&'ast mut TokenScratch>,
    /// Per-file memoized target cache for `semantic_edge` span descent.
    locate_cache: RefCell<locate::LocateCache<'ast>>,
    /// Lazily materialized `SyntaxProperty::BindingTarget` table (only built when queried).
    binding_targets: OnceCell<BindingTargetTable>,
    /// Borrowed worker-local scratch for rendering `BindingTarget` bytes on demand without K*L allocs.
    target_render_buf: RefCell<&'ast mut Vec<u8>>,
}

impl<'ast, I, G: NodeServicePort> From<RuffTreeInput<'ast, I, G>> for RuffTreeReader<'ast, I> {
    fn from(input: RuffTreeInput<'ast, I, G>) -> Self {
        let root_field_code = input.nodes.field_code(Field::None);
        Self {
            parsed: input.parsed,
            annotations: input.annotations,
            source: input.source,
            source_len: input.source_len,
            source_type: input.source_type,
            target_version: input.target_version,
            manifest_error: input.manifest_error,
            root_field_code,
            instruments: input.instruments,
            token_kinds: OnceCell::new(),
            comments: OnceCell::new(),
            semantic_built: Cell::new(Flag::Lowered),
            semantic: RefCell::new(&mut input.storage.semantic),
            semantic_scratch: RefCell::new(&mut input.storage.semantic_scratch),
            token_scratch: RefCell::new(&mut input.storage.token_scratch),
            locate_cache: RefCell::new(locate::LocateCache::empty()),
            binding_targets: OnceCell::new(),
            target_render_buf: RefCell::new(&mut input.storage.target_render_buf),
        }
    }
}

impl<'ast, I> RuffTreeReader<'ast, I> {
    /// Byte span of `node` (full source for root `ModModule`, outer span for decoded sub-ASTs).
    fn node_span(&self, node: PyNode<'ast>) -> ByteSpan {
        if let AnnotationOrigin::SubAst(idx) = node.origin
            && let Some(entry) = self.annotations.entries.get(idx.0)
            && let AnnotationSource::Decoded { outer_span, .. } = &entry.source
        {
            return *outer_span;
        }
        match node.parent {
            ParentNode::Root => ByteSpan {
                start: Offset::from(0),
                end: self.source_len,
            },
            ParentNode::Node(_) => {
                let range = node.ast.range();
                ByteSpan {
                    start: Offset::from(range.start().to_u32()),
                    end: Offset::from(range.end().to_u32()),
                }
            }
        }
    }

    /// Raw byte span within `node`'s owning source buffer (main file or decoded annotation text).
    #[inline]
    fn raw_node_span(&self, node: PyNode<'ast>) -> ByteSpan {
        match node.parent {
            ParentNode::Root => ByteSpan {
                start: Offset::from(0),
                end: self.source_len,
            },
            ParentNode::Node(_) => {
                let range = node.ast.range();
                ByteSpan {
                    start: Offset::from(range.start().to_u32()),
                    end: Offset::from(range.end().to_u32()),
                }
            }
        }
    }

    /// Collision-free source-side semantic key pairing origin, raw span, and native Ruff `NodeKind`.
    #[inline]
    fn node_target(&self, node: PyNode<'ast>) -> SemanticTarget {
        SemanticTarget {
            span: ScopedSpan {
                origin: PackedOrigin::from_origin(node.origin),
                span: SpanKey::from(self.raw_node_span(node)),
            },
            kind: node.ast.kind(),
        }
    }

    /// Token slice owning `node` (main file or parsed stringized annotation).
    fn node_tokens(&self, node: PyNode<'ast>) -> &[RuffToken] {
        match node.origin {
            AnnotationOrigin::Main => self.parsed.tokens(),
            AnnotationOrigin::SubAst(idx) => self
                .annotations
                .entries
                .get(idx.0)
                .map_or(&[], |entry| entry.parsed.tokens()),
        }
    }

    /// Source text buffer owning `node` (main file or decoded stringized annotation).
    fn node_source(&self, node: PyNode<'ast>) -> SourceText<'_> {
        match node.origin {
            AnnotationOrigin::Main => self.source,
            AnnotationOrigin::SubAst(idx) => {
                self.annotations
                    .entries
                    .get(idx.0)
                    .map_or(self.source, |entry| match &entry.source {
                        AnnotationSource::Direct => self.source,
                        AnnotationSource::Decoded { text, .. } => SourceText(text.0.as_ref()),
                    })
            }
        }
    }

    /// Append a parsed PEP 484 stringized annotation root child if `node` is a recorded literal.
    fn push_annotation_child(&self, node: PyNode<'ast>, out: &mut Vec<PyNode<'ast>>) {
        if let AnyNodeRef::ExprStringLiteral(lit) = node.ast
            && let AnnotationLookup::Found(idx) =
                annotations::lookup(self.annotations, node.origin, SpanKey::from(lit.range()))
            && let Some(entry) = self.annotations.entries.get(idx.0)
        {
            out.push(PyNode {
                ast: AnyNodeRef::from(entry.parsed.expr()),
                parent: ParentNode::Node(node.ast),
                field: Field::Value,
                field_code: FieldCode::from(Field::Value),
                strings: node.strings,
                origin: AnnotationOrigin::SubAst(idx),
            });
        }
    }

    /// Ensure the reusable `PySemantic` tables are populated for this file.
    #[inline]
    fn ensure_semantic(&self) -> Result<(), WalkError>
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
            PySemantic::build_into(
                self.parsed.syntax(),
                self.source_type,
                self.target_version,
                self.annotations,
                &mut scratch,
                &mut sem,
            )
        });
        built?;
        self.semantic_built.set(Flag::Raised);
        Ok(())
    }

    /// Ensure semantic tables are built on infallible edge queries, failing loudly on internal invariant violation.
    #[inline]
    fn ensure_semantic_infallible(&self)
    where
        I: Instruments,
    {
        let built = self.ensure_semantic();
        let valid = matches!(built, Ok(()));
        assert!(valid, "semantic arena handle invariant violated");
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
        let table = PyInterestTable::from_fn(|kind_bits| self.visitor.interest(kind_bits));
        walk::walk_preorder(
            self.tree.root(),
            self.tree.source_len,
            self.tree.annotations,
            &table,
            self.visitor,
        )
    }
}

impl<'ast, I> SyntaxTreeServicePort for RuffTreeReader<'ast, I>
where
    I: Instruments,
{
    type Node = PyNode<'ast>;
    type Preorder<'a, V: PreorderVisitorServicePort<Self::Node> + 'a>
        = RuffPreorderWalkService<'a, Self, V>
    where
        Self: 'a;

    fn root(&self) -> Self::Node {
        let root_ast = match self.parsed.syntax() {
            Mod::Module(module) => AnyNodeRef::ModModule(module),
            Mod::Expression(expr) => AnyNodeRef::ModExpression(expr),
        };
        PyNode {
            ast: root_ast,
            parent: ParentNode::Root,
            field: Field::None,
            field_code: self.root_field_code,
            strings: StringContext::Formatted,
            origin: AnnotationOrigin::Main,
        }
    }

    #[inline]
    fn node(&self, node: Self::Node) -> NodeFacts {
        let kind = schemas::node_kind(node.ast, node.strings);
        NodeFacts {
            kind: syntax_types::kind_bits(kind),
            field: node.field_code,
            tag: schemas::operator_tag(node.ast),
            span: self.node_span(node),
        }
    }

    #[inline]
    fn node_kind(&self, node: Self::Node) -> KindBits {
        syntax_types::kind_bits(schemas::node_kind(node.ast, node.strings))
    }

    #[inline]
    fn with_fact_bytes<R>(
        &self,
        node: Self::Node,
        property: SyntaxProperty,
        mut inspect: impl FnMut(&[u8]) -> R,
    ) -> Result<ryo_language::walk::concepts::syntax_tree::schema::FactBytesMatch<R>, WalkError>
    {
        use ryo_language::walk::concepts::syntax_tree::schema::FactBytesMatch;
        if property == SyntaxProperty::StaticName {
            return Ok(match facts::with_static_name_bytes(node.ast, inspect) {
                FactBytesLookup::Found(value) => FactBytesMatch::Found(value),
                FactBytesLookup::Absent => FactBytesMatch::Absent,
            });
        }
        if property == SyntaxProperty::QualifiedName {
            if !matches!(
                node.ast,
                AnyNodeRef::ExprName(_) | AnyNodeRef::ExprAttribute(_)
            ) {
                return Ok(FactBytesMatch::Absent);
            }
            self.ensure_semantic()?;
            return Ok(
                match self.semantic.borrow().with_qualified_name_bytes(
                    node.ast,
                    node.origin,
                    inspect,
                ) {
                    FactBytesLookup::Found(value) => FactBytesMatch::Found(value),
                    FactBytesLookup::Absent => FactBytesMatch::Absent,
                },
            );
        }
        if property == SyntaxProperty::BindingKind {
            self.ensure_semantic()?;
            return Ok(
                match self
                    .semantic
                    .borrow()
                    .with_binding_kind_bytes(self.node_target(node), inspect)
                {
                    FactBytesLookup::Found(value) => FactBytesMatch::Found(value),
                    FactBytesLookup::Absent => FactBytesMatch::Absent,
                },
            );
        }
        if property == SyntaxProperty::BindingTarget {
            self.ensure_semantic()?;
            let targets = self.binding_targets.get_or_init(|| {
                let sem = self.semantic.borrow();
                binding_target::build_lazy_targets(self.parsed.syntax(), self.annotations, &sem)
            });
            let mut buf = core::mem::take(*self.target_render_buf.borrow_mut());
            buf.clear();
            let rendered = self.semantic.borrow().render_binding_target_into(
                self.node_target(node),
                targets,
                &mut buf,
            );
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
            return outcome;
        }
        match self.fact(node, property)? {
            SyntaxValue::Text(text) => Ok(FactBytesMatch::Found(inspect(text.as_bytes()))),
            SyntaxValue::Absent
            | SyntaxValue::Number(_)
            | SyntaxValue::PatternStatus(_)
            | SyntaxValue::BindingState(_)
            | SyntaxValue::BindingAccess(_)
            | SyntaxValue::Expression(_)
            | SyntaxValue::FloatOrder { .. }
            | SyntaxValue::Items(_) => Ok(FactBytesMatch::Absent),
        }
    }

    #[inline]
    fn is_leaf(&self, node: Self::Node) -> Flag {
        schemas::is_leaf(node.ast)
    }

    #[inline]
    fn sibling_edges(&self, node: Self::Node) -> SiblingEdges {
        let PyNode { .. } = node;
        SiblingEdges::Both
    }

    #[inline]
    fn operator(&self, node: Self::Node) -> NodeOperator {
        schemas::node_operator(node.ast, self.node_tokens(node))
    }

    #[inline]
    fn children(&self, node: Self::Node, out: &mut Vec<Self::Node>) {
        children::push_children(node, out);
        self.push_annotation_child(node, out);
    }

    #[inline]
    fn field_children(&self, node: Self::Node, field: FieldCode, out: &mut Vec<Self::Node>) {
        children::push_field_children(node, field, out);
        if field == FieldCode::from(Field::Value) {
            self.push_annotation_child(node, out);
        }
    }

    #[inline]
    fn field_child(&self, node: Self::Node, field: FieldCode) -> FieldChild<Self::Node> {
        if field == FieldCode::from(Field::Value)
            && let AnyNodeRef::ExprStringLiteral(lit) = node.ast
            && matches!(
                annotations::lookup(self.annotations, node.origin, SpanKey::from(lit.range())),
                AnnotationLookup::Found(_)
            )
        {
            return FieldChild::Multiple;
        }
        match field_child::single_field_child(node, field) {
            FieldChild::Single(mut child) => {
                child.origin = node.origin;
                FieldChild::Single(child)
            }
            FieldChild::Absent => FieldChild::Absent,
            FieldChild::Multiple => FieldChild::Multiple,
        }
    }

    fn tokens(&self, node: Self::Node, selection: TokenSelection, out: &mut Vec<SyntaxToken>) {
        if matches!(node.parent, ParentNode::Root)
            && let ManifestDiagnostic::Invalid(span) = self.manifest_error
        {
            tokens::push_manifest_error_token(span, selection, out);
            return;
        }
        let raw_span = self.raw_node_span(node);
        let tok_slice = self.node_tokens(node);
        let out_start = out.len();
        let mut scratch = self.token_scratch.borrow_mut();
        tokens::push_node_tokens(node, tok_slice, raw_span, selection, &mut scratch, out);
        if let AnnotationOrigin::SubAst(idx) = node.origin {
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
    }

    fn file_tokens(&self, selection: TokenSelection, out: &mut Vec<SyntaxToken>) {
        if let ManifestDiagnostic::Invalid(span) = self.manifest_error {
            tokens::push_manifest_error_token(span, selection, out);
            return;
        }
        tokens::push_file_tokens(
            self.parsed.tokens(),
            self.source_len,
            self.annotations,
            selection,
            out,
        );
    }

    fn span_tokens(
        &self,
        node: Self::Node,
        _: ByteSpan,
        selection: TokenSelection,
        out: &mut Vec<SyntaxToken>,
    ) {
        if let ManifestDiagnostic::Invalid(err_span) = self.manifest_error {
            let node_span = self.node_span(node);
            if u32::from(err_span.start) >= u32::from(node_span.start)
                && u32::from(err_span.end) <= u32::from(node_span.end)
            {
                tokens::push_manifest_error_token(err_span, selection, out);
            }
            return;
        }
        let raw_span = self.raw_node_span(node);
        let tok_slice = self.node_tokens(node);
        let out_start = out.len();
        let mut scratch = self.token_scratch.borrow_mut();
        tokens::push_span_tokens(
            node,
            tok_slice,
            raw_span,
            self.annotations,
            selection,
            &mut scratch,
            out,
        );
        if let AnnotationOrigin::SubAst(idx) = node.origin {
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
    }

    fn fact(&self, node: Self::Node, property: SyntaxProperty) -> Result<SyntaxValue, WalkError> {
        if property == SyntaxProperty::QualifiedName {
            if !matches!(
                node.ast,
                AnyNodeRef::ExprName(_) | AnyNodeRef::ExprAttribute(_)
            ) {
                return Ok(SyntaxValue::Absent);
            }
            self.ensure_semantic()?;
            return Ok(self.semantic.borrow().qualified_name(node.ast, node.origin));
        }
        if property == SyntaxProperty::BindingTarget {
            self.ensure_semantic()?;
            let targets = self.binding_targets.get_or_init(|| {
                let sem = self.semantic.borrow();
                binding_target::build_lazy_targets(self.parsed.syntax(), self.annotations, &sem)
            });
            return self
                .semantic
                .borrow()
                .query_binding_target(self.node_target(node), targets);
        }
        if matches!(
            property,
            SyntaxProperty::BindingId
                | SyntaxProperty::BindingKind
                | SyntaxProperty::BindingState
                | SyntaxProperty::BindingAccess
                | SyntaxProperty::BindingReads
                | SyntaxProperty::BindingValueReads
                | SyntaxProperty::BindingDepth
                | SyntaxProperty::BindingWrites
                | SyntaxProperty::BindingDeclaration
                | SyntaxProperty::ScopeId
        ) {
            self.ensure_semantic()?;
            return Ok(self
                .semantic
                .borrow()
                .query(self.node_target(node), property));
        }
        facts::node_fact(node.ast, self.node_source(node), property)
    }

    fn token_fact(
        &self,
        owner: Self::Node,
        token: SyntaxToken,
        property: SyntaxProperty,
    ) -> Result<SyntaxValue, WalkError> {
        if facts::is_supported_property(property) == Flag::Lowered {
            return Err(WalkError::Unsupported);
        }
        if self.node_span(owner) == token.span {
            return self.fact(owner, property);
        }
        Ok(SyntaxValue::Absent)
    }

    fn semantic_diagnostics(&self, out: &mut Vec<ByteSpan>) {
        if self.parsed.errors().is_empty() {
            symtable_check::collect(self.parsed.syntax(), out);
        }
    }

    #[inline]
    fn absent_node_mask(&self) -> AbsentNodeMask {
        AbsentNodeMask::Supported(
            self.token_kinds
                .get_or_init(|| {
                    token_masks::build_token_kind_masks(
                        self.manifest_error,
                        self.source,
                        self.parsed.tokens(),
                        self.annotations,
                    )
                })
                .absent_nodes,
        )
    }

    #[inline]
    fn token_kind_masks(&self) -> TreeTokenKindMasks {
        let masks = self.token_kinds.get_or_init(|| {
            token_masks::build_token_kind_masks(
                self.manifest_error,
                self.source,
                self.parsed.tokens(),
                self.annotations,
            )
        });
        TreeTokenKindMasks::supported(masks.present, masks.adjacent)
    }

    fn has_token_kind(&self, kind: KindBits) -> Flag {
        let masks = self.token_kinds.get_or_init(|| {
            token_masks::build_token_kind_masks(
                self.manifest_error,
                self.source,
                self.parsed.tokens(),
                self.annotations,
            )
        });
        masks.present[kind]
    }

    fn comments(&self) -> &[RawComment] {
        self.comments.get_or_init(|| {
            self.instruments.measure(TreePoint::Comments.into(), || {
                schemas::collect_comments(self.parsed.tokens(), self.source.0)
            })
        })
    }

    fn logical_line_end(&self, offset: Offset) -> Offset {
        tokens::logical_line_end(self.parsed.tokens(), self.source, offset)
    }

    fn annotation_kind(&self) -> AnnotationKind {
        AnnotationKind::Absent
    }

    fn flow_region(&self, entry: Self::Node) -> Result<FlowRegion, WalkError> {
        match entry.parent {
            ParentNode::Root | ParentNode::Node(_) => Err(WalkError::Unsupported),
        }
    }

    fn semantic_edge(&self, node: Self::Node, edge: SemanticEdge) -> NodeLookup<Self::Node> {
        self.ensure_semantic_infallible();
        let SemanticAnchor::Found(target) = self
            .semantic
            .borrow()
            .semantic_anchor(self.node_target(node), edge)
        else {
            return NodeLookup::Absent;
        };
        let mut cache = self.locate_cache.borrow_mut();
        locate::locate_node(
            self.root(),
            self.source_len,
            self.annotations,
            target,
            &mut cache,
        )
    }

    fn semantic_edge_with_ancestors(
        &self,
        node: Self::Node,
        edge: SemanticEdge,
        ancestors: &mut Vec<Self::Node>,
    ) -> NodeLookup<Self::Node> {
        self.ensure_semantic_infallible();
        let SemanticAnchor::Found(target) = self
            .semantic
            .borrow()
            .semantic_anchor(self.node_target(node), edge)
        else {
            return NodeLookup::Absent;
        };
        let mut cache = self.locate_cache.borrow_mut();
        locate::locate_node_with_ancestors(
            self.root(),
            self.source_len,
            self.annotations,
            target,
            ancestors,
            &mut cache,
        )
    }

    #[inline]
    fn has_semantic_edge(&self, node: Self::Node, edge: SemanticEdge) -> Flag {
        self.ensure_semantic_infallible();
        match self
            .semantic
            .borrow()
            .semantic_anchor(self.node_target(node), edge)
        {
            SemanticAnchor::Found(_) => Flag::Raised,
            SemanticAnchor::Absent => Flag::Lowered,
        }
    }
}
