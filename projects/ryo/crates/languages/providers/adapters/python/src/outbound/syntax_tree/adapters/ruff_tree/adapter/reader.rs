//! Read-only `SyntaxTreeServicePort` and preorder walk view over `ruff_python_parser::Parsed<Mod>`.

mod helpers;

use self::helpers::RuffPreorderWalkService;
use super::super::passes::annotations;
use super::super::passes::binding_target::{BindingTargetScratch, BindingTargetTable};
use super::super::passes::semantic::PySemantic;
use super::super::passes::semantic_types::{SemanticAnchor, SemanticScratch};
use super::super::passes::{children, facts, field_child, locate, symtable_check, tokens};
use super::super::schemas;
use super::super::types::{
    AnnotationLookup, AnnotationOrigin, ManifestDiagnostic, ParentNode, PyNode, RuffTreeInput,
    SourceText, SpanKey, StringAnnotations, StringContext, TokenKindMasks, TokenScratch,
};
use super::TreePoint;
use crate::domain::labels::types::Field;
use crate::domain::node::interface::NodeServicePort;
use crate::domain::nodes::types::Node;
use crate::domain::syntax::types::{self as syntax_types, Kind};
use core::cell::{Cell, OnceCell, RefCell};
use ruff_python_ast::{AnyNodeRef, Mod, PythonVersion};
use ruff_python_parser::Parsed;
use ruff_text_size::Ranged as _;
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::syntax_stream::schema::{FlowRegion, RawComment, SyntaxValue};
use ryo_language::walk::concepts::syntax_tree::interface::{
    PreorderVisitorServicePort, SyntaxTreeServicePort,
};
use ryo_language::walk::concepts::syntax_tree::schema::{
    AbsentNodeMask, BindingNodeFilter, FactBytesMatch, FieldChild, FileSemanticSummary, NodeFacts,
    NodeLookup, NodeOperator, ScopedDirective, SemanticEdge, SiblingEdges, SyntaxToken,
    TokenKindMasks as TreeTokenKindMasks, TokenSelection,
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
    /// Per-file memoized target cache for `semantic_edge` span descent borrowing worker scratch.
    locate_cache: RefCell<locate::LocateCache<'ast>>,
    /// Raised once `binding_targets` has been populated for this file.
    binding_targets_built: Cell<Flag>,
    /// Borrowed worker-local finalized `BindingTarget` table (reused across files).
    binding_targets: RefCell<&'ast mut BindingTargetTable>,
    /// Borrowed worker-local transient `BindingTarget` build scratch (reused across files).
    binding_target_scratch: RefCell<&'ast mut BindingTargetScratch>,
    /// Borrowed worker-local scratch for rendering `BindingTarget` bytes on demand without K*L allocs.
    target_render_buf: RefCell<&'ast mut Vec<u8>>,
    /// Borrowed worker-local UTF-8 scratch for `ExpressionKey`, `ConstantKey`, and `StringDecoded`.
    text_scratch: RefCell<&'ast mut String>,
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
            locate_cache: RefCell::new(locate::LocateCache::new(&mut input.storage.locate_scratch)),
            binding_targets_built: Cell::new(Flag::Lowered),
            binding_targets: RefCell::new(&mut input.storage.binding_targets),
            binding_target_scratch: RefCell::new(&mut input.storage.binding_target_scratch),
            target_render_buf: RefCell::new(&mut input.storage.target_render_buf),
            text_scratch: RefCell::new(&mut input.storage.text_scratch),
        }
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
        let (root_ast, kind) = match self.parsed.syntax() {
            Mod::Module(module) => (
                AnyNodeRef::ModModule(module),
                const { syntax_types::kind_bits(Kind::Node(Node::Module)) },
            ),
            Mod::Expression(expr) => (
                AnyNodeRef::ModExpression(expr),
                const { syntax_types::kind_bits(Kind::Node(Node::Expression)) },
            ),
        };
        PyNode {
            ast: root_ast,
            parent: ParentNode::Root,
            kind,
            field: Field::None,
            field_code: self.root_field_code,
            strings: StringContext::Formatted,
            origin: AnnotationOrigin::Main,
        }
    }

    #[inline]
    fn node(&self, node: Self::Node) -> NodeFacts {
        NodeFacts {
            kind: node.kind,
            field: node.field_code,
            tag: schemas::operator_tag(node.ast),
            span: self.node_span(node),
        }
    }

    #[inline]
    fn node_kind(&self, node: Self::Node) -> KindBits {
        node.kind
    }

    #[inline]
    fn with_fact_bytes<R>(
        &self,
        node: Self::Node,
        property: SyntaxProperty,
        mut inspect: impl FnMut(&[u8]) -> R,
    ) -> Result<FactBytesMatch<R>, WalkError> {
        if matches!(
            property,
            SyntaxProperty::StaticName
                | SyntaxProperty::StringDecoded
                | SyntaxProperty::NumericDigits
                | SyntaxProperty::ExpressionKey
                | SyntaxProperty::ConstantKey
        ) {
            return Ok(
                match facts::with_local_fact_bytes(
                    node.ast,
                    self.node_source(node),
                    property,
                    &mut inspect,
                ) {
                    facts::LocalFactBytes::Found(value) => FactBytesMatch::Found(value),
                    facts::LocalFactBytes::Absent => FactBytesMatch::Absent,
                    facts::LocalFactBytes::NeedsScratch => {
                        self.with_scratch_fact_bytes(node, property, inspect)
                    }
                },
            );
        }
        if property == SyntaxProperty::QualifiedName {
            if self.can_have_qualified_name(node.ast) == Flag::Lowered {
                return Ok(FactBytesMatch::Absent);
            }
            self.ensure_semantic()?;
            return Ok(Self::map_bytes_lookup(
                self.semantic
                    .borrow()
                    .with_qualified_name_bytes(node.ast, node.origin, inspect),
            ));
        }
        if property == SyntaxProperty::BindingKind {
            self.ensure_semantic()?;
            return Ok(Self::map_bytes_lookup(
                self.semantic
                    .borrow()
                    .with_binding_kind_bytes(self.node_target(node), inspect),
            ));
        }
        if property == SyntaxProperty::BindingTarget {
            return self.with_binding_target_bytes(node, inspect);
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
        tokens::TokenEmitSink {
            scratch: &mut scratch,
            out,
        }
        .push_node_tokens(node, tok_slice, raw_span, selection);
        self.finalize_sub_ast_tokens(node.origin, out_start, out);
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
        tokens::TokenEmitSink {
            scratch: &mut scratch,
            out,
        }
        .push_span_tokens(node, tok_slice, raw_span, self.annotations, selection);
        self.finalize_sub_ast_tokens(node.origin, out_start, out);
    }

    fn fact(&self, node: Self::Node, property: SyntaxProperty) -> Result<SyntaxValue, WalkError> {
        if property == SyntaxProperty::QualifiedName {
            if self.can_have_qualified_name(node.ast) == Flag::Lowered {
                return Ok(SyntaxValue::Absent);
            }
            self.ensure_semantic()?;
            return Ok(self.semantic.borrow().qualified_name(node.ast, node.origin));
        }
        if property == SyntaxProperty::BindingTarget {
            self.ensure_semantic()?;
            self.ensure_binding_targets();
            let sem = self.semantic.borrow();
            let targets = self.binding_targets.borrow();
            return sem.query_binding_target(self.node_target(node), &targets);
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
        if matches!(
            property,
            SyntaxProperty::ExpressionKey | SyntaxProperty::ConstantKey
        ) {
            return Ok(
                match self.with_scratch_fact_bytes(node, property, |bytes| {
                    core::str::from_utf8(bytes)
                        .map_or(SyntaxValue::Absent, |text| SyntaxValue::Text(text.into()))
                }) {
                    FactBytesMatch::Found(val) => val,
                    FactBytesMatch::Absent => SyntaxValue::Absent,
                },
            );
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
        AbsentNodeMask::Supported(self.masks().absent_nodes)
    }

    #[inline]
    fn token_kind_masks(&self) -> TreeTokenKindMasks {
        let masks = self.masks();
        TreeTokenKindMasks::supported(masks.present, masks.adjacent)
    }

    fn has_token_kind(&self, kind: KindBits) -> Flag {
        self.masks().present[kind]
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

    fn scoped_directives(&self, out: &mut Vec<ScopedDirective>) {
        out.clear();
    }

    fn semantic_summary(&self) -> FileSemanticSummary {
        self.ensure_semantic_infallible();
        FileSemanticSummary::Supported(self.semantic.borrow().summary)
    }

    fn binding_nodes(&self, filter: BindingNodeFilter, out: &mut Vec<Self::Node>) {
        self.collect_binding_nodes(filter, out);
    }

    fn flow_region(&self, entry: Self::Node) -> Result<FlowRegion, WalkError> {
        match entry.parent {
            ParentNode::Root | ParentNode::Node(_) => Err(WalkError::Unsupported),
        }
    }

    fn semantic_edge(&self, node: Self::Node, edge: SemanticEdge) -> NodeLookup<Self::Node> {
        let SemanticAnchor::Found(target) = self.resolve_anchor(node, edge) else {
            return NodeLookup::Absent;
        };
        self.locate_cache.borrow_mut().locate_node(
            self.root(),
            self.source_len,
            self.annotations,
            target,
        )
    }

    fn semantic_edge_with_ancestors(
        &self,
        node: Self::Node,
        edge: SemanticEdge,
        ancestors: &mut Vec<Self::Node>,
    ) -> NodeLookup<Self::Node> {
        let SemanticAnchor::Found(target) = self.resolve_anchor(node, edge) else {
            return NodeLookup::Absent;
        };
        self.locate_cache.borrow_mut().locate_node_with_ancestors(
            self.root(),
            self.source_len,
            self.annotations,
            target,
            ancestors,
        )
    }

    #[inline]
    fn has_semantic_edge(&self, node: Self::Node, edge: SemanticEdge) -> Flag {
        match self.resolve_anchor(node, edge) {
            SemanticAnchor::Found(_) => Flag::Raised,
            SemanticAnchor::Absent => Flag::Lowered,
        }
    }
}
