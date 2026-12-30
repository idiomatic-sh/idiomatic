//! Zero-copy `SyntaxTreeServicePort` and `LexicalFileServicePort` adapter over `ruff_python_parser::Parsed<Mod>`.

use super::constants::EMPTY_SOURCE;
use super::passes::dismantle::GuardedParsedMod;
use super::passes::reader_dispatch::{self, DirectLocalFactBytes};
use super::passes::semantic_types::SemanticAnchor;
use super::passes::storage::{
    RuffFileContext, RuffLexicalInput, RuffLexicalSpec, RuffReaderScratch, RuffTreeInput,
    RuffTreeStorage, RuffViewSpec,
};
use super::passes::tokens;
use super::passes::walk::{PreorderTraversal, WalkStep};
use super::passes::{annotations, children, reader_facts, symtable_check};
use super::schemas;
use super::types::{
    ManifestDiagnostic, ManifestFileKind, ParentNode, PyNode, PyTokenKindMasks, SourceText,
    TreePoint,
};
use crate::domain::labels::types::Field;
use crate::domain::node::interface::NodeServicePort;
use crate::outbound::syntax_tree::interface::SyntaxTreeOutboundPort;
use crate::outbound::syntax_tree::types::SessionState;
use crate::settings::Settings;
use core::cell::{Cell, OnceCell, RefCell};
use ruff_python_ast::token::Token as RuffToken;
use ryo_language::ProviderCapabilities;
use ryo_language::author::types::ByteSlice;
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::lexical_file::interface::LexicalFileServicePort;
use ryo_language::walk::concepts::syntax_stream::schema::{FlowRegion, RawComment, SyntaxValue};
use ryo_language::walk::concepts::syntax_tree::interface::{
    PreorderVisitorServicePort, PreorderWalkServicePort, SyntaxTreeServicePort,
};
use ryo_language::walk::concepts::syntax_tree::schema::{
    AbsentNodeMask, BindingNodeFilter, FieldChild, FileSemanticSummary, NodeFacts, NodeLookup,
    NodeOperator, ScopedDirective, SemanticEdge, SiblingEdges, SyntaxFactBytes, SyntaxToken,
    TokenKindMasks, TokenSelection,
};
use ryo_language::walk::concepts::syntax_tree_provider::interface::SyntaxTreeSessionServicePort;
use ryo_language::walk::concepts::syntax_tree_provider::types::ProviderIdentity;
use ryo_language::walk::concepts::tree_consumer::interface::{
    TreeConsumerServicePort, TreeWalkServicePort as _,
};
use ryo_language::{
    ByteSpan, FieldCode, Flag, Instruments, KindBits, NameText, Offset, SyntaxAcceptance,
    SyntaxProperty,
};
use std::borrow::Cow;

/// Internal view-binding contract mapping `RuffTreeSessionService` to its borrowed tree and lexical views.
trait SyntaxTreeViewServicePort<'a> {
    /// Borrowed read-only syntax tree implementation for one parsed file.
    type View<'ast>: SyntaxTreeServicePort
    where
        'a: 'ast;
    /// Borrowed lexical-only view for a UTF-8-valid Python file with syntax errors.
    type Lexical<'ast>: LexicalFileServicePort
    where
        'a: 'ast;
    /// Bind one parsed module into the session's associated `SyntaxTreeServicePort`.
    fn view<'ast>(&self, spec: RuffViewSpec<'ast>) -> Self::View<'ast>
    where
        'a: 'ast;
    /// Bind raw lexed tokens into the session's associated `LexicalFileServicePort`.
    fn lexical<'ast>(&self, spec: RuffLexicalSpec<'ast>) -> Self::Lexical<'ast>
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
            .measure(TreePoint::Storage.into(), RuffTreeStorage::new)
    }
    fn capabilities(&self) -> ProviderCapabilities {
        self.instruments.measure_leaf(
            TreePoint::Capabilities.into(),
            reader_dispatch::capabilities,
        )
    }
    fn provider_identity(&self) -> ProviderIdentity {
        self.instruments
            .measure_leaf(TreePoint::Identity.into(), || {
                reader_dispatch::build_provider_identity(self.settings.target_version())
            })
    }
}
/// Bound per-worker session lending one borrowed `SyntaxTreeServicePort` per Python file.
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
        SessionState<'a, C, RuffTreeStorage>,
    )> for RuffTreeSessionService<'a, I, G, C>
{
    fn from(
        (adapter, state): (
            &'a SyntaxTreeRuffTreeAdapter<I, G>,
            SessionState<'a, C, RuffTreeStorage>,
        ),
    ) -> Self {
        Self {
            adapter,
            consumer: state.consumer,
            storage: state.storage,
        }
    }
}
impl<'a, I: Instruments, G: NodeServicePort, C> SyntaxTreeViewServicePort<'a>
    for RuffTreeSessionService<'a, I, G, C>
{
    type View<'ast>
        = RuffTreeReader<'ast, I>
    where
        'a: 'ast;
    type Lexical<'ast>
        = RuffLexicalReader<'ast, I>
    where
        'a: 'ast;
    fn view<'ast>(&self, spec: RuffViewSpec<'ast>) -> Self::View<'ast>
    where
        'a: 'ast,
    {
        Self::View::from(RuffTreeInput {
            file: spec.file,
            nodes: &self.adapter.nodes,
            instruments: &self.adapter.instruments,
            storage: spec.storage,
        })
    }
    fn lexical<'ast>(&self, spec: RuffLexicalSpec<'ast>) -> Self::Lexical<'ast>
    where
        'a: 'ast,
    {
        Self::Lexical::from(RuffLexicalInput {
            tokens: spec.tokens,
            source: spec.source,
            source_len: spec.source_len,
            instruments: &self.adapter.instruments,
        })
    }
}
impl<I, G, C> RuffTreeSessionService<'_, I, G, C>
where
    I: Instruments,
    G: NodeServicePort + Send + Sync + 'static,
    C: TreeConsumerServicePort,
{
    /// Run the consumer walk over `file` while preserving worker-local `self.storage` across calls.
    fn walk_parsed(&mut self, file: RuffFileContext<'_>) -> Result<(), WalkError> {
        let mut local_storage = std::mem::replace(&mut *self.storage, RuffTreeStorage::new());
        let walk_result = {
            let tree = self.view(RuffViewSpec {
                file,
                storage: &mut local_storage,
            });
            C::Walk::from((&mut *self.consumer, &tree)).run()
        };
        *self.storage = local_storage;
        walk_result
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
    ) -> Result<SyntaxAcceptance, WalkError> {
        let source_len = reader_dispatch::validate_source_len(file, source)?;
        self.storage.reset_for_file();
        let text = schemas::readable(source);
        let utf8_valid = if matches!(text, Cow::Borrowed(_)) {
            Flag::Raised
        } else {
            Flag::Lowered
        };
        let target_version = schemas::python_version(self.adapter.settings);
        let options = schemas::parse_options(file, self.adapter.settings);
        let src_text = SourceText(text.as_ref());
        if schemas::classify_manifest_file(file) == ManifestFileKind::PyProject {
            let parsed =
                GuardedParsedMod::new(ruff_python_parser::parse_unchecked(EMPTY_SOURCE, options));
            let empty = annotations::empty();
            let ctx = reader_dispatch::manifest_file_context(
                parsed.parsed()?,
                &empty,
                src_text,
                source_len,
                target_version,
            );
            self.walk_parsed(ctx)?;
            return Ok(SyntaxAcceptance::Accepted);
        }
        let parsed = GuardedParsedMod::new(
            self.adapter
                .instruments
                .measure(TreePoint::Parse.into(), || {
                    ruff_python_parser::parse_unchecked(text.as_ref(), options)
                }),
        );
        let parsed_ref = parsed.parsed()?;
        for span in reader_dispatch::parse_error_spans(parsed_ref) {
            self.consumer.syntax_diagnostic(span);
        }
        if utf8_valid == Flag::Lowered {
            return Ok(SyntaxAcceptance::Rejected);
        }
        if !parsed_ref.errors().is_empty() {
            let lexical_file = self.lexical(RuffLexicalSpec {
                tokens: parsed_ref.tokens(),
                source: src_text,
                source_len,
            });
            C::LexicalWalk::from((&mut *self.consumer, &lexical_file)).run()?;
            return Ok(SyntaxAcceptance::Rejected);
        }
        let collected = reader_dispatch::collect_file_annotations(
            file,
            parsed_ref.tokens(),
            parsed_ref.syntax(),
            src_text,
        );
        self.walk_parsed(reader_dispatch::parsed_file_context(
            parsed_ref,
            &collected,
            src_text,
            source_len,
            target_version,
        ))?;
        Ok(SyntaxAcceptance::Accepted)
    }
}

/// Read-only lexical view over a UTF-8-valid Python file whose parser reported syntax errors.
pub(super) struct RuffLexicalReader<'ast, I> {
    /// Raw lexed token slice from `ruff_python_parser::Parsed<Mod>`.
    tokens: &'ast [RuffToken],
    /// Validated UTF-8 source text.
    source: SourceText<'ast>,
    /// Source byte length.
    source_len: Offset,
    /// Exclusive measurement kit.
    instruments: &'ast I,
    /// Lazily computed exact token presence/adjacency masks over `tokens`.
    token_kinds: OnceCell<PyTokenKindMasks>,
    /// Lazily materialized file comments in byte order.
    comments: OnceCell<Box<[RawComment]>>,
}

impl<'ast, I> From<RuffLexicalInput<'ast, I>> for RuffLexicalReader<'ast, I> {
    fn from(input: RuffLexicalInput<'ast, I>) -> Self {
        Self {
            tokens: input.tokens,
            source: input.source,
            source_len: input.source_len,
            instruments: input.instruments,
            token_kinds: OnceCell::new(),
            comments: OnceCell::new(),
        }
    }
}

impl<I: Instruments> LexicalFileServicePort for RuffLexicalReader<'_, I> {
    fn file_tokens(&self, selection: TokenSelection, out: &mut Vec<SyntaxToken>) {
        let empty = annotations::empty();
        tokens::push_file_tokens(self.tokens, self.source_len, &empty, selection, out);
    }
    fn token_fact(
        &self,
        token: SyntaxToken,
        property: SyntaxProperty,
    ) -> Result<SyntaxValue, WalkError> {
        let SyntaxToken { .. } = token;
        reader_dispatch::lexical_token_fact(property)
    }
    #[inline]
    fn token_kind_masks(&self) -> TokenKindMasks {
        let masks = self
            .token_kinds
            .get_or_init(|| reader_dispatch::build_lexical_masks(self.source, self.tokens));
        TokenKindMasks::supported(masks.present, masks.adjacent)
    }
    fn has_token_kind(&self, kind: KindBits) -> Flag {
        self.token_kinds
            .get_or_init(|| reader_dispatch::build_lexical_masks(self.source, self.tokens))
            .present[kind]
    }
    fn comments(&self) -> &[RawComment] {
        self.comments.get_or_init(|| {
            self.instruments.measure(TreePoint::Comments.into(), || {
                schemas::collect_comments(self.tokens, self.source)
            })
        })
    }
    fn logical_line_end(&self, offset: Offset) -> Offset {
        tokens::logical_line_end(self.tokens, self.source, offset)
    }
}

/// Read-only pure language-fact view over one borrowed `ruff_python_parser::Parsed<Mod>`.
pub(super) struct RuffTreeReader<'ast, I> {
    /// Immutable parsed file AST, annotations, source, and dialect context.
    file: RuffFileContext<'ast>,
    /// Precomputed root field code (`Field::None`).
    root_field_code: FieldCode,
    /// Exclusive measurement kit.
    instruments: &'ast I,
    /// Lazy exact bitsets of lexical token kinds present and consecutive-significant adjacent.
    token_kinds: OnceCell<PyTokenKindMasks>,
    /// Lazily materialized file comments in byte order.
    comments: OnceCell<Box<[RawComment]>>,
    /// Raised once `semantic` has been populated for this file.
    semantic_built: Cell<Flag>,
    /// Raised once `binding_targets` has been populated for this file.
    binding_targets_built: Cell<Flag>,
    /// Co-borrowed worker-local mutable scratch tables for this file walk.
    scratch: RefCell<RuffReaderScratch<'ast>>,
}

impl<'ast, I, G: NodeServicePort> From<RuffTreeInput<'ast, I, G>> for RuffTreeReader<'ast, I> {
    fn from(input: RuffTreeInput<'ast, I, G>) -> Self {
        Self {
            file: input.file,
            root_field_code: input.nodes.field_code(Field::None),
            instruments: input.instruments,
            token_kinds: OnceCell::new(),
            comments: OnceCell::new(),
            semantic_built: Cell::new(Flag::Lowered),
            binding_targets_built: Cell::new(Flag::Lowered),
            scratch: RefCell::new(RuffReaderScratch::from_storage(input.storage)),
        }
    }
}

impl<'ast, I: Instruments> RuffTreeReader<'ast, I> {
    /// Compute or borrow the lazy lexical token presence, adjacency, and absent-node masks.
    #[inline]
    fn masks(&self) -> &PyTokenKindMasks {
        self.token_kinds
            .get_or_init(|| reader_dispatch::build_file_masks(&self.file))
    }
    /// Ensure the reusable `PySemantic` tables are populated for this file.
    #[inline]
    fn ensure_semantic(&self) -> Result<(), WalkError> {
        if self.semantic_built.get() == Flag::Raised {
            return Ok(());
        }
        self.instruments.measure(TreePoint::Semantic.into(), || {
            self.scratch.borrow_mut().build_semantic(&self.file)
        })?;
        self.semantic_built.set(Flag::Raised);
        Ok(())
    }
    /// Ensure the reusable `BindingTargetTable` is populated for this file.
    #[inline]
    fn ensure_binding_targets(&self) {
        if self.binding_targets_built.get() == Flag::Lowered {
            self.instruments.measure(TreePoint::Semantic.into(), || {
                self.scratch.borrow_mut().build_binding_targets(&self.file);
            });
            self.binding_targets_built.set(Flag::Raised);
        }
    }
    /// Resolve a semantic edge anchor after ensuring lazy semantic tables are built.
    #[inline]
    fn resolve_anchor(&self, node: PyNode<'ast>, edge: SemanticEdge) -> SemanticAnchor {
        assert!(
            self.ensure_semantic().is_ok(),
            "semantic arena invariant violated"
        );
        self.scratch
            .borrow_mut()
            .resolve_anchor_for(reader_facts::node_target(node, self.file.source_len), edge)
    }
    /// Whether `node` may carry a resolved `QualifiedName` (skipping semantic build when provably false).
    #[inline]
    fn may_have_qualified_name(&self, node: PyNode<'ast>) -> Flag {
        if self.semantic_built.get() == Flag::Raised {
            return Flag::Raised;
        }
        let masks = self
            .token_kinds
            .get_or_init(|| reader_dispatch::build_file_masks(&self.file));
        reader_facts::can_have_qualified_name(
            node.ast,
            masks,
            self.file.target_version,
            self.file.source_type,
        )
    }
}

impl<'ast, I: Instruments> SyntaxTreeServicePort for RuffTreeReader<'ast, I> {
    type Node = PyNode<'ast>;
    type Preorder<'a, V: PreorderVisitorServicePort<Self::Node> + 'a>
        = RuffPreorderWalkService<'a, Self, V>
    where
        Self: 'a;

    fn root(&self) -> Self::Node {
        reader_facts::root_node(self.file.parsed, self.root_field_code)
    }
    #[inline]
    fn node(&self, node: Self::Node) -> NodeFacts {
        reader_dispatch::node_facts_of(&self.file, node)
    }
    #[inline]
    fn node_kind(&self, node: Self::Node) -> KindBits {
        node.kind
    }
    #[inline]
    fn fact_bytes(
        &self,
        node: Self::Node,
        property: SyntaxProperty,
    ) -> Result<SyntaxFactBytes<'_>, WalkError> {
        match property {
            SyntaxProperty::QualifiedName => {
                if self.may_have_qualified_name(node) == Flag::Lowered {
                    return Ok(SyntaxFactBytes::Absent);
                }
                self.ensure_semantic()?;
                Ok(self
                    .scratch
                    .borrow()
                    .semantic
                    .qualified_name_fact_bytes(node.ast, node.origin))
            }
            SyntaxProperty::StaticName
            | SyntaxProperty::StringDecoded
            | SyntaxProperty::NumericDigits
            | SyntaxProperty::ExpressionKey
            | SyntaxProperty::ConstantKey
            | SyntaxProperty::NumericOrder => {
                match reader_dispatch::direct_local_fact_bytes(&self.file, node, property) {
                    DirectLocalFactBytes::Resolved(bytes) => Ok(bytes),
                    DirectLocalFactBytes::NeedsScratch => {
                        Ok(reader_dispatch::format_local_fact_bytes(
                            &self.file,
                            node,
                            property,
                            &mut self.scratch.borrow_mut(),
                        ))
                    }
                }
            }
            SyntaxProperty::BindingKind => {
                self.ensure_semantic()?;
                let target = reader_facts::node_target(node, self.file.source_len);
                let occ = self.scratch.borrow_mut().lookup_occ(target);
                Ok(reader_dispatch::resolve_binding_kind_fact_bytes(
                    occ,
                    &self.scratch.borrow(),
                ))
            }
            SyntaxProperty::BindingTarget => {
                self.ensure_semantic()?;
                self.ensure_binding_targets();
                let target = reader_facts::node_target(node, self.file.source_len);
                let occ = self.scratch.borrow_mut().lookup_occ(target);
                reader_dispatch::resolve_binding_target_fact_bytes(occ, &self.scratch.borrow())
            }
            SyntaxProperty::StringRaw
            | SyntaxProperty::StringEscaped
            | SyntaxProperty::NumericValue
            | SyntaxProperty::NumericFloat
            | SyntaxProperty::NumericRadix
            | SyntaxProperty::ExpressionPure
            | SyntaxProperty::BindingId
            | SyntaxProperty::BindingState
            | SyntaxProperty::BindingAccess
            | SyntaxProperty::BindingReads
            | SyntaxProperty::BindingValueReads
            | SyntaxProperty::BindingDepth
            | SyntaxProperty::BindingWrites
            | SyntaxProperty::BindingDeclaration
            | SyntaxProperty::ScopeId => Ok(SyntaxFactBytes::Absent),
            SyntaxProperty::NumericSuffix
            | SyntaxProperty::NumericExact
            | SyntaxProperty::RangeStart
            | SyntaxProperty::RangeEnd
            | SyntaxProperty::DecorationTarget
            | SyntaxProperty::DecorationArguments
            | SyntaxProperty::DecorationItem
            | SyntaxProperty::FlowReachable
            | SyntaxProperty::FlowImplicitReturn
            | SyntaxProperty::FlowPath
            | SyntaxProperty::PatternStatus
            | SyntaxProperty::PatternFlags
            | SyntaxProperty::PatternCharacter
            | SyntaxProperty::PatternClass
            | SyntaxProperty::PatternReference
            | SyntaxProperty::PatternSequence
            | SyntaxProperty::PatternIssue => Err(WalkError::Unsupported),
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
        schemas::node_operator(
            node.ast,
            reader_facts::node_tokens(node, self.file.parsed, self.file.annotations),
        )
    }
    #[inline]
    fn children(&self, node: Self::Node, out: &mut Vec<Self::Node>) {
        children::push_children(node, out);
        reader_facts::push_annotation_child(node, self.file.annotations, out);
    }
    #[inline]
    fn field_children(&self, node: Self::Node, field: FieldCode, out: &mut Vec<Self::Node>) {
        children::push_field_children(node, field, out);
        if field == FieldCode::from(Field::Value) {
            reader_facts::push_annotation_child(node, self.file.annotations, out);
        }
    }
    #[inline]
    fn field_child(&self, node: Self::Node, field: FieldCode) -> FieldChild<Self::Node> {
        reader_facts::resolve_field_child(self.file.annotations, node, field)
    }

    fn tokens(&self, node: Self::Node, selection: TokenSelection, out: &mut Vec<SyntaxToken>) {
        self.scratch
            .borrow_mut()
            .emit_node_tokens(&self.file, node, selection, out);
    }
    fn file_tokens(&self, selection: TokenSelection, out: &mut Vec<SyntaxToken>) {
        if let ManifestDiagnostic::Invalid(span) = self.file.manifest_error {
            tokens::push_manifest_error_token(span, selection, out);
            return;
        }
        tokens::push_file_tokens(
            self.file.parsed.tokens(),
            self.file.source_len,
            self.file.annotations,
            selection,
            out,
        );
    }
    fn span_tokens(
        &self,
        node: Self::Node,
        span: ByteSpan,
        selection: TokenSelection,
        out: &mut Vec<SyntaxToken>,
    ) {
        let ByteSpan { .. } = span;
        self.scratch
            .borrow_mut()
            .emit_span_tokens(&self.file, node, selection, out);
    }
    fn fact(&self, node: Self::Node, property: SyntaxProperty) -> Result<SyntaxValue, WalkError> {
        if property == SyntaxProperty::QualifiedName {
            if self.may_have_qualified_name(node) == Flag::Lowered {
                return Ok(SyntaxValue::Absent);
            }
            self.ensure_semantic()?;
            return Ok(self
                .scratch
                .borrow()
                .semantic
                .qualified_name(node.ast, node.origin));
        }
        if property == SyntaxProperty::BindingTarget
            || reader_facts::is_semantic_occ_property(property) == Flag::Raised
        {
            self.ensure_semantic()?;
            if property == SyntaxProperty::BindingTarget {
                self.ensure_binding_targets();
            }
            let target = reader_facts::node_target(node, self.file.source_len);
            let occ = self.scratch.borrow_mut().lookup_occ(target);
            return reader_dispatch::resolve_semantic_fact(
                &self.file,
                node,
                property,
                occ,
                &self.scratch.borrow(),
            );
        }
        reader_dispatch::resolve_local_fact(
            &self.file,
            node,
            property,
            &mut self.scratch.borrow_mut(),
        )
    }
    fn token_fact(
        &self,
        owner: Self::Node,
        token: SyntaxToken,
        property: SyntaxProperty,
    ) -> Result<SyntaxValue, WalkError> {
        if reader_dispatch::token_fact_guard(&self.file, owner, token, property)? == Flag::Raised {
            return self.fact(owner, property);
        }
        Ok(SyntaxValue::Absent)
    }
    fn semantic_diagnostics(&self, out: &mut Vec<ByteSpan>) {
        if self.file.parsed.errors().is_empty() {
            symtable_check::collect(self.file.parsed.syntax(), out);
        }
    }
    #[inline]
    fn absent_node_mask(&self) -> AbsentNodeMask {
        AbsentNodeMask::Supported(self.masks().absent_nodes)
    }
    #[inline]
    fn token_kind_masks(&self) -> TokenKindMasks {
        let masks = self.masks();
        TokenKindMasks::supported(masks.present, masks.adjacent)
    }
    fn has_token_kind(&self, kind: KindBits) -> Flag {
        self.masks().present[kind]
    }
    fn comments(&self) -> &[RawComment] {
        self.comments.get_or_init(|| {
            self.instruments.measure(TreePoint::Comments.into(), || {
                schemas::collect_comments(self.file.parsed.tokens(), self.file.source)
            })
        })
    }
    fn logical_line_end(&self, offset: Offset) -> Offset {
        tokens::logical_line_end(self.file.parsed.tokens(), self.file.source, offset)
    }
    fn scoped_directives(&self, out: &mut Vec<ScopedDirective>) {
        out.clear();
    }
    fn semantic_summary(&self) -> FileSemanticSummary {
        assert!(
            self.ensure_semantic().is_ok(),
            "semantic arena invariant violated"
        );
        FileSemanticSummary::Supported(self.scratch.borrow().semantic.summary)
    }
    fn binding_nodes(&self, filter: BindingNodeFilter, out: &mut Vec<Self::Node>) {
        assert!(
            self.ensure_semantic().is_ok(),
            "semantic arena invariant violated"
        );
        reader_dispatch::collect_binding_nodes_for_file(
            self.root(),
            &self.file,
            &self.scratch.borrow(),
            filter,
            out,
        );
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
        reader_dispatch::locate_anchor(
            self.root(),
            &self.file,
            target,
            &mut self.scratch.borrow_mut(),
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
        self.scratch.borrow_mut().locate_anchor_with_ancestors(
            self.root(),
            &self.file,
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
        let mut active = reader_facts::default_interest_table();
        let mut structural = reader_facts::default_interest_table();
        for raw in 0_u16..256_u16 {
            let (bits, idx) = (KindBits(raw), usize::from(raw));
            if let Some(slot) = active.0.get_mut(idx) {
                *slot = self.visitor.interest(bits);
            }
            if let Some(slot) = structural.0.get_mut(idx) {
                *slot = self.visitor.structural_interest(bits);
            }
        }
        let mut traversal = PreorderTraversal::new(
            self.tree.root(),
            self.tree.file.source_len,
            self.tree.file.annotations,
            &active,
            &structural,
        );
        loop {
            match traversal.next_step() {
                WalkStep::Done => break,
                WalkStep::Leave(node) => self.visitor.leave(node),
                WalkStep::VisitLeaf { node, facts } => self.visitor.visit_leaf(node, facts)?,
                WalkStep::EnterAncestor { node, kind } => {
                    let dec = self.visitor.enter_ancestor(node, kind)?;
                    traversal.descend(node, dec);
                }
                WalkStep::EnterBranch { node, facts } => {
                    let dec = self.visitor.enter(node, facts)?;
                    traversal.descend(node, dec);
                }
            }
        }
        Ok(())
    }
}
