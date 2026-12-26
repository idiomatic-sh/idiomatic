//! Zero-copy `SyntaxTreeServicePort` implementation over `ruff_python_parser::Parsed<Mod>`.

use super::constants::{EMPTY_SOURCE, STUB_EXTENSION};
use super::passes::annotations;
use super::passes::semantic::PySemantic;
use super::passes::semantic_types::SemanticAnchor;
use super::passes::{children, facts, field_child, locate, symtable_check, tokens};
use super::schemas;
use super::types::{
    AnnotationLookup, AnnotationOrigin, AnnotationSource, ManifestDiagnostic, ManifestFileKind,
    ParentNode, ParseMode, PyNode, RuffTreeInput, RuffTreeStorage, RuffViewSpec, ScopedSpan,
    SourceMode, SourceText, SpanKey, StringAnnotations, StringContext, TokenScratch,
};
use crate::domain::labels::types::Field;
use crate::domain::node::interface::NodeServicePort;
use crate::domain::syntax::types::{self as syntax_types, Kind};
use crate::domain::tokens::types::Token;
use crate::outbound::syntax_tree::interface::SyntaxTreeOutboundPort;
use crate::settings::Settings;
use core::cell::{OnceCell, RefCell};
use ruff_python_ast::token::Token as RuffToken;
use ruff_python_ast::{AnyNodeRef, Mod, PythonVersion};
use ruff_python_parser::Parsed;
use ruff_text_size::Ranged as _;
use ryo_language::author::types::ByteSlice;
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::syntax_stream::schema::{FlowRegion, RawComment, SyntaxValue};
use ryo_language::walk::concepts::syntax_tree::interface::{
    PreorderVisitorServicePort, PreorderWalkServicePort, SyntaxTreeServicePort,
};
use ryo_language::walk::concepts::syntax_tree::schema::{
    AnnotationKind, FieldChild, FlowDemand, KindMask, NodeFacts, NodeInterest, NodeLookup,
    NodeOperator, SemanticEdge, SiblingEdges, SyntaxToken, TokenSelection, WalkDecision,
};
use ryo_language::walk::concepts::syntax_tree_provider::interface::SyntaxTreeSessionServicePort;
use ryo_language::walk::concepts::tree_consumer::interface::{
    TreeConsumerServicePort, TreeWalkServicePort as _,
};
use ryo_language::{
    ByteSpan, FieldCode, Flag, Instruments, KindBits, NameText, Offset, PointName,
    SyntaxAcceptance, SyntaxProperty, TokenDemand,
};
use std::borrow::Cow;

/// Exclusive measurement points owned by `ruff_tree`.
enum TreePoint {
    /// Allocate worker-local scratch.
    Storage,
    /// Parse module via `ruff_python_parser::parse_unchecked`.
    Parse,
    /// Lazily materialize file comments on demand.
    Comments,
    /// Lazily build unified `ruff_python_semantic::SemanticModel` tables for the file.
    Semantic,
}

impl From<TreePoint> for PointName {
    fn from(point: TreePoint) -> Self {
        match point {
            TreePoint::Storage => concat!(module_path!(), stringify!(.), stringify!(storage)).into(),
            TreePoint::Parse => concat!(module_path!(), stringify!(.), stringify!(parse)).into(),
            TreePoint::Comments => {
                concat!(module_path!(), stringify!(.), stringify!(comments)).into()
            }
            TreePoint::Semantic => {
                concat!(module_path!(), stringify!(.), stringify!(semantic)).into()
            }
        }
    }
}

/// Internal view-binding contract mapping `RuffTreeSessionService` to its borrowed tree view.
trait SyntaxTreeViewServicePort<'a> {
    /// Borrowed read-only syntax tree implementation for one parsed file.
    type View<'ast>: SyntaxTreeServicePort
    where
        'a: 'ast;

    /// Bind one parsed module into the session's associated `SyntaxTreeServicePort`.
    fn view<'ast>(&self, spec: RuffViewSpec<'ast>) -> Self::View<'ast>
    where
        'a: 'ast;
}

/// Zero-shadow-tree Python syntax-tree adapter.
#[derive(Clone, Debug)]
pub(super) struct SyntaxTreeRuffTreeAdapter<I, G> {
    /// Target Python version and parser settings.
    settings: Settings,
    /// Exclusive measurement kit injected at link time.
    instruments: I,
    /// Field-code encoder injected by the provider.
    nodes: G,
}

impl<I: Instruments, G> SyntaxTreeRuffTreeAdapter<I, G> {
    /// Bind the adapter to Python settings, instruments, and field-code service.
    pub(super) const fn new(settings: Settings, instruments: I, nodes: G) -> Self {
        Self {
            settings,
            instruments,
            nodes,
        }
    }
}

impl<I, G> SyntaxTreeOutboundPort for SyntaxTreeRuffTreeAdapter<I, G>
where
    I: Instruments,
    G: NodeServicePort + Send + Sync + 'static,
{
    type Storage = RuffTreeStorage;
    type Session<'a, C: TreeConsumerServicePort + 'a>
        = RuffTreeSessionService<'a, I, G, C>
    where
        Self: 'a;

    fn storage(&self) -> Self::Storage {
        self.instruments
            .measure(TreePoint::Storage.into(), RuffTreeStorage::default)
    }
}

/// Bound per-worker session lending one borrowed `RuffTreeReader` per Python file.
pub(super) struct RuffTreeSessionService<'a, I, G, C> {
    /// Owning adapter with settings, instruments, and field-code service.
    adapter: &'a SyntaxTreeRuffTreeAdapter<I, G>,
    /// Downstream engine consumer.
    consumer: &'a mut C,
    /// Worker-local reusable scratch retained across files.
    storage: &'a mut RuffTreeStorage,
}

impl<'a, I, G, C>
    From<(
        &'a SyntaxTreeRuffTreeAdapter<I, G>,
        &'a mut C,
        &'a mut RuffTreeStorage,
    )> for RuffTreeSessionService<'a, I, G, C>
{
    fn from(
        (adapter, consumer, storage): (
            &'a SyntaxTreeRuffTreeAdapter<I, G>,
            &'a mut C,
            &'a mut RuffTreeStorage,
        ),
    ) -> Self {
        Self {
            adapter,
            consumer,
            storage,
        }
    }
}

impl<'a, I, G, C> SyntaxTreeViewServicePort<'a> for RuffTreeSessionService<'a, I, G, C>
where
    I: Instruments,
    G: NodeServicePort,
{
    type View<'ast>
        = RuffTreeReader<'ast, I, G>
    where
        'a: 'ast;

    fn view<'ast>(&self, spec: RuffViewSpec<'ast>) -> Self::View<'ast>
    where
        'a: 'ast,
    {
        Self::View::from(RuffTreeInput {
            parsed: spec.parsed,
            annotations: spec.annotations,
            source: spec.source,
            source_len: spec.source_len,
            source_mode: spec.source_mode,
            target_version: spec.target_version,
            manifest_error: spec.manifest_error,
            parse_mode: spec.parse_mode,
            demand: spec.demand,
            flow: spec.flow,
            nodes: &self.adapter.nodes,
            instruments: &self.adapter.instruments,
        })
    }
}

/// Read-only pure language-fact view over one borrowed `ruff_python_parser::Parsed<Mod>`.
pub(super) struct RuffTreeReader<'ast, I, G> {
    /// Borrowed parsed module and pre-lexed token slice.
    pub(super) parsed: &'ast Parsed<Mod>,
    /// Borrowed table of parsed PEP 484 stringized annotation sub-ASTs.
    annotations: &'ast StringAnnotations,
    /// Validated UTF-8 (or byte-length-preserving repaired) source text.
    source: SourceText<'ast>,
    /// Source byte length for root span.
    source_len: Offset,
    /// Whether this file is a `.pyi` PEP 484 stub or a `.py` module.
    source_mode: SourceMode,
    /// Configured Python target version for semantic builtin resolution.
    target_version: PythonVersion,
    /// Validation error span when this file is an invalid `pyproject.toml` manifest.
    manifest_error: ManifestDiagnostic,
    /// Whether the parsed tree is complete or lexical-only after parse errors.
    parse_mode: ParseMode,
    /// Whether lexical tokens were requested for this file.
    demand: TokenDemand,
    /// Active flow demand for this file.
    flow: FlowDemand,
    /// Field-code encoder.
    pub(super) nodes: &'ast G,
    /// Exclusive measurement kit.
    instruments: &'ast I,
    /// Lazy exact bitset of lexical token kinds present in `parsed.tokens()`.
    token_kinds: OnceCell<KindMask>,
    /// Lazily materialized file comments in byte order.
    comments: OnceCell<Box<[RawComment]>>,
    /// Lazily built unified `ruff_python_semantic` scope, binding, and qualified-name tables.
    semantic: OnceCell<PySemantic>,
    /// Reusable per-file scratch buffers for direct token queries.
    pub(super) token_scratch: RefCell<TokenScratch<'ast>>,
}

impl<'ast, I, G> From<RuffTreeInput<'ast, I, G>> for RuffTreeReader<'ast, I, G> {
    fn from(input: RuffTreeInput<'ast, I, G>) -> Self {
        Self {
            parsed: input.parsed,
            annotations: input.annotations,
            source: input.source,
            source_len: input.source_len,
            source_mode: input.source_mode,
            target_version: input.target_version,
            manifest_error: input.manifest_error,
            parse_mode: input.parse_mode,
            demand: input.demand,
            flow: input.flow,
            nodes: input.nodes,
            instruments: input.instruments,
            token_kinds: OnceCell::new(),
            comments: OnceCell::new(),
            semantic: OnceCell::new(),
            token_scratch: RefCell::new(TokenScratch::default()),
        }
    }
}

impl<'ast, I, G> RuffTreeReader<'ast, I, G> {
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
            ParentNode::Node(_) => ByteSpan {
                start: Offset::from(node.ast.start().to_u32()),
                end: Offset::from(node.ast.end().to_u32()),
            },
        }
    }

    /// Raw byte span within `node`'s owning source buffer (main file or decoded annotation text).
    fn raw_node_span(&self, node: PyNode<'ast>) -> ByteSpan {
        match node.parent {
            ParentNode::Root => ByteSpan {
                start: Offset::from(0),
                end: self.source_len,
            },
            ParentNode::Node(_) => ByteSpan {
                start: Offset::from(node.ast.start().to_u32()),
                end: Offset::from(node.ast.end().to_u32()),
            },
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
            AnnotationOrigin::SubAst(idx) => self.annotations.entries.get(idx.0).map_or(
                self.source,
                |entry| match &entry.source {
                    AnnotationSource::Direct => self.source,
                    AnnotationSource::Decoded { text, .. } => SourceText(text.0.as_ref()),
                },
            ),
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

    /// Lazily build or return the unified `PySemantic` tables for this file.
    fn semantic_table(&self) -> &PySemantic
    where
        I: Instruments,
    {
        self.semantic.get_or_init(|| {
            self.instruments.measure(TreePoint::Semantic.into(), || {
                PySemantic::build(
                    self.parsed.syntax(),
                    self.source_mode,
                    self.target_version,
                    self.annotations,
                )
            })
        })
    }
}

/// Preorder traversal frame for `RuffPreorderWalkService`.
enum RuffWalkFrame<'ast> {
    /// Enter or visit `PyNode`.
    Enter(PyNode<'ast>),
    /// Leave `PyNode` after all descendants finish.
    Leave(PyNode<'ast>),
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

impl<'ast, I, G, V> PreorderWalkServicePort
    for RuffPreorderWalkService<'_, RuffTreeReader<'ast, I, G>, V>
where
    I: Instruments,
    G: NodeServicePort,
    V: PreorderVisitorServicePort<PyNode<'ast>>,
{
    fn run(self) -> Result<(), WalkError> {
        if self.tree.parse_mode == ParseMode::LexicalOnly {
            return Ok(());
        }
        let mut stack = Vec::with_capacity(64);
        let mut kids = Vec::with_capacity(16);
        stack.push(RuffWalkFrame::Enter(self.tree.root()));
        while let Some(frame) = stack.pop() {
            match frame {
                RuffWalkFrame::Leave(node) => self.visitor.leave(node),
                RuffWalkFrame::Enter(node) => {
                    let facts = self.tree.node(node);
                    let leaf = self.tree.is_leaf(node);
                    let descend = match self.visitor.interest(facts.kind) {
                        NodeInterest::SkipSubtree => Flag::Lowered,
                        NodeInterest::DescendOnly => {
                            if leaf == Flag::Lowered {
                                Flag::Raised
                            } else {
                                Flag::Lowered
                            }
                        }
                        NodeInterest::AncestorsOnly if leaf == Flag::Raised => Flag::Lowered,
                        NodeInterest::Visit if leaf == Flag::Raised => {
                            self.visitor.visit_leaf(node, facts)?;
                            Flag::Lowered
                        }
                        NodeInterest::AncestorsOnly | NodeInterest::Visit => {
                            if self.visitor.enter(node, facts)? == WalkDecision::Descend {
                                stack.push(RuffWalkFrame::Leave(node));
                                Flag::Raised
                            } else {
                                Flag::Lowered
                            }
                        }
                    };
                    if descend == Flag::Raised {
                        kids.clear();
                        self.tree.children(node, &mut kids);
                        for &child in kids.iter().rev() {
                            stack.push(RuffWalkFrame::Enter(child));
                        }
                    }
                }
            }
        }
        Ok(())
    }
}

impl<'ast, I, G> SyntaxTreeServicePort for RuffTreeReader<'ast, I, G>
where
    I: Instruments,
    G: NodeServicePort,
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
            field_code: self.nodes.field_code(Field::None),
            strings: StringContext::Formatted,
            origin: AnnotationOrigin::Main,
        }
    }

    fn node(&self, node: Self::Node) -> NodeFacts {
        if self.parse_mode == ParseMode::LexicalOnly {
            return tokens::lexical_root_facts(self.source_len);
        }
        let kind = schemas::node_kind(node.ast, node.strings);
        NodeFacts {
            kind: syntax_types::kind_bits(kind),
            field: node.field_code,
            tag: schemas::operator_tag(node.ast),
            span: self.node_span(node),
        }
    }

    fn is_leaf(&self, node: Self::Node) -> Flag {
        schemas::is_leaf(node.ast)
    }

    fn sibling_edges(&self, node: Self::Node) -> SiblingEdges {
        let PyNode { .. } = node;
        SiblingEdges::Both
    }

    fn operator(&self, node: Self::Node) -> NodeOperator {
        schemas::node_operator(node.ast, self.node_tokens(node))
    }

    fn children(&self, node: Self::Node, out: &mut Vec<Self::Node>) {
        let start = out.len();
        children::push_children(node, out);
        if node.origin != AnnotationOrigin::Main
            && let Some(added) = out.get_mut(start..)
        {
            for child in added {
                child.origin = node.origin;
            }
        }
        self.push_annotation_child(node, out);
    }

    fn field_children(&self, node: Self::Node, field: FieldCode, out: &mut Vec<Self::Node>) {
        let start = out.len();
        children::push_field_children(node, field, out);
        if node.origin != AnnotationOrigin::Main
            && let Some(added) = out.get_mut(start..)
        {
            for child in added {
                child.origin = node.origin;
            }
        }
        if field == FieldCode::from(Field::Value) {
            self.push_annotation_child(node, out);
        }
    }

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
        if self.demand == TokenDemand::NodesOnly {
            return;
        }
        if self.parse_mode == ParseMode::LexicalOnly {
            tokens::push_raw_tokens(self.parsed.tokens(), selection, out);
            return;
        }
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
        let TokenScratch { walk, child_spans } = &mut *scratch;
        tokens::push_node_tokens(
            node,
            tok_slice,
            raw_span,
            selection,
            &mut walk.kids,
            child_spans,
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
        let scoped = ScopedSpan {
            origin: node.origin,
            span: SpanKey::from(self.raw_node_span(node)),
        };
        if property == SyntaxProperty::QualifiedName {
            if !matches!(
                node.ast,
                AnyNodeRef::ExprName(_) | AnyNodeRef::ExprAttribute(_)
            ) {
                return Ok(SyntaxValue::Absent);
            }
            return Ok(self.semantic_table().qualified_name(scoped));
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
                | SyntaxProperty::BindingTarget
                | SyntaxProperty::ScopeId
        ) {
            return Ok(self.semantic_table().query(scoped, property));
        }
        facts::node_fact(node.ast, self.node_source(node), property)
    }

    fn token_fact(
        &self,
        owner: Self::Node,
        token: SyntaxToken,
        property: SyntaxProperty,
    ) -> Result<SyntaxValue, WalkError> {
        if self.node_span(owner) == token.span {
            return self.fact(owner, property);
        }
        Err(WalkError::Unsupported)
    }

    fn semantic_diagnostics(&self, out: &mut Vec<ByteSpan>) {
        if self.parsed.errors().is_empty() {
            symtable_check::collect(self.parsed.syntax(), out);
        }
    }

    fn has_token_kind(&self, kind: KindBits) -> Flag {
        if self.demand == TokenDemand::NodesOnly {
            return Flag::Lowered;
        }
        let mask = self.token_kinds.get_or_init(|| {
            tokens::build_token_kind_mask(
                self.manifest_error,
                self.source,
                self.parsed.tokens(),
                self.annotations,
            )
        });
        mask[kind]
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
        match (self.flow, entry.parent) {
            (FlowDemand::Dormant | FlowDemand::Active, ParentNode::Root | ParentNode::Node(_)) => {
                Err(WalkError::Unsupported)
            }
        }
    }

    fn semantic_edge(
        &self,
        node: Self::Node,
        edge: SemanticEdge,
        track_ancestors: Flag,
        ancestors: &mut Vec<Self::Node>,
    ) -> NodeLookup<Self::Node> {
        let scoped = ScopedSpan {
            origin: node.origin,
            span: SpanKey::from(self.raw_node_span(node)),
        };
        let SemanticAnchor::Found(target) = self.semantic_table().semantic_anchor(scoped, edge)
        else {
            return NodeLookup::Absent;
        };
        locate::node_by_span(
            self.root(),
            self.source_len,
            target,
            track_ancestors,
            ancestors,
        )
    }
}

impl<I, G, C> SyntaxTreeSessionServicePort for RuffTreeSessionService<'_, I, G, C>
where
    I: Instruments,
    G: NodeServicePort + Send + Sync + 'static,
    C: TreeConsumerServicePort,
{
    fn open_tree(
        &mut self,
        file: NameText<'_>,
        source: ByteSlice<'_>,
        demand: TokenDemand,
        flow: FlowDemand,
    ) -> Result<SyntaxAcceptance, WalkError> {
        if file.0.as_bytes().contains(&0) {
            return Err(WalkError::Library);
        }
        self.storage.child_spans.clear();
        let kit = &self.adapter.instruments;
        let bytes = <&[u8]>::from(source);
        let source_len = match u32::try_from(bytes.len()) {
            Ok(len) => Offset::from(len),
            Err(err) => {
                debug_assert!(
                    !err.to_string().is_empty(),
                    "integer conversion error must carry a diagnostic"
                );
                return Err(WalkError::Library);
            }
        };
        let text = schemas::readable(source);
        let utf8_valid = matches!(text, Cow::Borrowed(_));
        let target_version = schemas::python_version(self.adapter.settings);
        let options = schemas::parse_options(file, self.adapter.settings);
        if schemas::classify_manifest_file(file) == ManifestFileKind::PyProject {
            let manifest_error = schemas::validate_pyproject(SourceText(text.as_ref()));
            let parsed = ruff_python_parser::parse_unchecked(EMPTY_SOURCE, options);
            let empty_annotations = StringAnnotations::default();
            let tree = self.view(RuffViewSpec {
                parsed: &parsed,
                annotations: &empty_annotations,
                source: SourceText(text.as_ref()),
                source_len,
                source_mode: SourceMode::Module,
                target_version,
                manifest_error,
                parse_mode: ParseMode::Accepted,
                demand,
                flow,
            });
            C::Walk::from((&mut *self.consumer, &tree)).run()?;
            return Ok(SyntaxAcceptance::Accepted);
        }
        let parsed = kit.measure(TreePoint::Parse.into(), || {
            ruff_python_parser::parse_unchecked(&text, options)
        });
        for err in parsed.errors() {
            self.consumer.syntax_diagnostic(ByteSpan {
                start: Offset::from(err.location.start().to_u32()),
                end: Offset::from(err.location.end().to_u32()),
            });
        }
        for err in parsed.unsupported_syntax_errors() {
            self.consumer.syntax_diagnostic(ByteSpan {
                start: Offset::from(err.range.start().to_u32()),
                end: Offset::from(err.range.end().to_u32()),
            });
        }
        let accepted = if utf8_valid && parsed.errors().is_empty() {
            SyntaxAcceptance::Accepted
        } else {
            SyntaxAcceptance::Rejected
        };
        let parse_mode = match accepted {
            SyntaxAcceptance::Accepted => ParseMode::Accepted,
            SyntaxAcceptance::Rejected if utf8_valid && demand == TokenDemand::WithTokens => {
                ParseMode::LexicalOnly
            }
            SyntaxAcceptance::Rejected | SyntaxAcceptance::Undetermined => {
                return Ok(SyntaxAcceptance::Rejected);
            }
        };
        let source_mode = if file.0.ends_with(STUB_EXTENSION) {
            SourceMode::Stub
        } else {
            SourceMode::Module
        };
        let string_annotations = if parse_mode == ParseMode::Accepted {
            annotations::collect_string_annotations(
                parsed.syntax(),
                SourceText(text.as_ref()),
                source_mode,
            )
        } else {
            StringAnnotations::default()
        };
        let tree = self.view(RuffViewSpec {
            parsed: &parsed,
            annotations: &string_annotations,
            source: SourceText(text.as_ref()),
            source_len,
            source_mode,
            target_version,
            manifest_error: ManifestDiagnostic::Valid,
            parse_mode,
            demand,
            flow,
        });
        C::Walk::from((&mut *self.consumer, &tree)).run()?;
        Ok(accepted)
    }
}
