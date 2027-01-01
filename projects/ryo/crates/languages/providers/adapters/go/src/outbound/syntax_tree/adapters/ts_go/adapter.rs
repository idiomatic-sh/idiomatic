//! Zero-copy flat-preorder `SyntaxTreeServicePort` for Go backed by `ryo_parser_go`.

use super::constants::{COMMENTS_RETAIN_CAP, PROVIDER_IDENTITY};
use super::passes::literals::{self, FastFactText};
use super::passes::tokens::DirectTokensQuery;
use super::passes::{bindings, bindings_scope, qualified, tokens};
use super::schemas;
use super::types::{
    BindingsScratch, CommentScratch, GoBindingsBuf, GoFactText, GoNode, QualifiedParts,
    QualifiedQuery, QualifiedState, QualifiedTarget, SourceText, TsGoPoint, TsGoStorage,
    TsGoTreeInput, TsGoViewSpec,
};
use crate::domain::syntax::types::{self as syntax_types, GoFileRecognition, Kind};
use crate::domain::tokens::types::Token;
use crate::outbound::syntax_tree::interface::SyntaxTreeOutboundPort;
use crate::outbound::syntax_tree::types::GoSessionState;
use core::cell::{OnceCell, RefCell};
use ryo_language::ProviderCapabilities;
use ryo_language::author::types::ByteSlice;
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::syntax_stream::schema::{FlowRegion, RawComment, SyntaxValue};
use ryo_language::walk::concepts::syntax_tree::interface::{
    PreorderVisitorServicePort, PreorderWalkServicePort, SyntaxTreeServicePort,
};
use ryo_language::walk::concepts::syntax_tree::schema::{
    AbsentNodeMask, BindingNodeFilter, DiagnosticSpanList, FieldChild, FileSemanticSummary,
    KindMask, NodeFacts, NodeInterest, NodeList, NodeLookup, NodeOperator, ScopedDirectiveList,
    SemanticEdge, SemanticSummaryMask, SiblingEdges, SyntaxFactBytes, SyntaxToken, SyntaxTokenList,
    TokenKindMasks, TokenSelection, WalkDecision,
};
use ryo_language::walk::concepts::syntax_tree_provider::interface::SyntaxTreeSessionServicePort;
use ryo_language::walk::concepts::tree_consumer::interface::{
    TreeConsumerServicePort, TreeWalkServicePort as _,
};
use ryo_language::{
    ByteSpan, FieldCode, Flag, Instruments, KindBits, NameText, Offset, SyntaxAcceptance,
    SyntaxProperty,
};
use ryo_parser::tree::errors::ParseError;
use ryo_parser::tree::schema::NodeIndex;
use ryo_parser::tree::types::{FlatNode, ParserSource};
use ryo_parser_go::{Field, LexToken, NodeKind, Operator, Storage};

/// Internal view-binding contract mapping `TsGoSessionService` to its borrowed `SyntaxTreeServicePort`.
trait SyntaxTreeViewServicePort<'a> {
    /// Borrowed read-only syntax tree implementation for one parsed Go file.
    type View<'v>: SyntaxTreeServicePort
    where
        'a: 'v;

    /// Construct a borrowed read-only syntax-tree view over one parsed Go flat tree.
    fn view<'v>(&self, spec: TsGoViewSpec<'v>) -> Self::View<'v>
    where
        'a: 'v;
}

/// Zero-copy pure-Rust flat-preorder Go syntax-tree outbound adapter.
#[derive(Clone, Debug)]
pub(super) struct SyntaxTreeTsGoAdapter<I> {
    /// Exclusive measurement kit supplied by the composition root.
    instruments: I,
}

impl<I> SyntaxTreeTsGoAdapter<I> {
    /// Bind worker instruments once at adapter construction.
    pub(super) const fn new(instruments: I) -> Self {
        Self { instruments }
    }
}

impl<I: Instruments> SyntaxTreeOutboundPort for SyntaxTreeTsGoAdapter<I> {
    type Storage = TsGoStorage;

    fn storage(&self) -> Self::Storage {
        self.instruments
            .measure(TsGoPoint::Storage.into(), || TsGoStorage {
                parser: Storage::empty(),
                bindings: bindings_scope::new_bindings_buf(),
                comments: Vec::new(),
            })
    }

    fn capabilities(&self) -> ProviderCapabilities {
        self.instruments
            .measure(TsGoPoint::Capabilities.into(), literals::capabilities)
    }

    fn provider_identity(&self) -> NameText<'static> {
        self.instruments.measure(TsGoPoint::Identity.into(), || {
            NameText::from(PROVIDER_IDENTITY)
        })
    }

    type Session<'a, C: TreeConsumerServicePort + 'a>
        = TsGoSessionService<'a, I, C>
    where
        Self: 'a;
}

impl TsGoStorage {
    /// Clear and cap every worker-local buffer between files so RSS stays tightly bounded.
    fn reset_all(&mut self) {
        self.parser.reset_storage();
        bindings_scope::reset_bindings_buf(&mut self.bindings);
        self.comments.clear();
        if self.comments.capacity() > COMMENTS_RETAIN_CAP {
            self.comments.shrink_to(COMMENTS_RETAIN_CAP);
        }
    }
}

/// Per-file session borrowing the adapter, engine consumer, and reusable worker storage.
pub(super) struct TsGoSessionService<'a, I, C> {
    /// Owning adapter carrying instruments.
    adapter: &'a SyntaxTreeTsGoAdapter<I>,
    /// Downstream engine consumer walking the borrowed live tree.
    consumer: &'a mut C,
    /// Reusable worker-local parser, binding, and comment scratch.
    storage: &'a mut TsGoStorage,
}

impl<'a, I, C>
    From<(
        &'a SyntaxTreeTsGoAdapter<I>,
        GoSessionState<'a, C, TsGoStorage>,
    )> for TsGoSessionService<'a, I, C>
{
    fn from(
        (adapter, state): (
            &'a SyntaxTreeTsGoAdapter<I>,
            GoSessionState<'a, C, TsGoStorage>,
        ),
    ) -> Self {
        Self {
            adapter,
            consumer: state.consumer,
            storage: state.storage,
        }
    }
}

impl<'a, I: Instruments, C> SyntaxTreeViewServicePort<'a> for TsGoSessionService<'a, I, C> {
    type View<'v>
        = TsGoTreeService<'v, I>
    where
        'a: 'v;

    fn view<'v>(&self, spec: TsGoViewSpec<'v>) -> Self::View<'v>
    where
        'a: 'v,
    {
        Self::View::from(TsGoTreeInput {
            nodes: spec.nodes,
            root_node: spec.root_node,
            parents: spec.parents,
            operators: spec.operators,
            tokens: spec.tokens,
            token_kinds: spec.token_kinds,
            source: spec.source,
            instruments: &self.adapter.instruments,
            bindings: spec.bindings,
            comments: spec.comments,
        })
    }
}

impl<I, C> SyntaxTreeSessionServicePort for TsGoSessionService<'_, I, C>
where
    I: Instruments,
    C: TreeConsumerServicePort,
{
    fn open_tree(
        &mut self,
        file: NameText<'_>,
        source: ByteSlice<'_>,
    ) -> Result<SyntaxAcceptance, WalkError> {
        if GoFileRecognition::from(file) == GoFileRecognition::Unsupported {
            return Err(WalkError::Unsupported);
        }
        let raw_bytes: &[u8] = source.into();
        if u32::try_from(raw_bytes.len()).is_err() {
            return Err(WalkError::Library);
        }
        let Ok(full_text) = str::from_utf8(raw_bytes) else {
            return Err(WalkError::Rejected);
        };

        self.storage.reset_all();
        let parse_res = self
            .adapter
            .instruments
            .measure(TsGoPoint::Parse.into(), || {
                self.storage
                    .parser
                    .parse(ParserSource::from(full_text))
                    .map(|parsed| parsed.extra)
            });

        let summary = match parse_res {
            Ok(summary) => summary,
            Err(ParseError::Syntax { start, end, .. }) => {
                self.consumer.syntax_diagnostic(ByteSpan {
                    start: Offset::from(start),
                    end: Offset::from(end),
                });
                self.storage.reset_all();
                return Err(WalkError::Rejected);
            }
            Err(
                ParseError::SourceTooLarge { .. }
                | ParseError::NodeIndexOverflow { .. }
                | ParseError::UnbalancedBuilderFrame { .. }
                | ParseError::UnclosedBuilderFrames { .. }
                | ParseError::EmptyTree
                | ParseError::InvalidTree(_),
            ) => {
                self.storage.reset_all();
                return Err(WalkError::Library);
            }
        };

        let token_kinds = schemas::build_token_mask(summary);
        let mut local_storage = core::mem::replace(
            &mut *self.storage,
            TsGoStorage {
                parser: Storage::empty(),
                bindings: bindings_scope::new_bindings_buf(),
                comments: Vec::new(),
            },
        );
        let walk_result = {
            let Ok(tree) = local_storage.parser.tree() else {
                *self.storage = local_storage;
                self.storage.reset_all();
                return Err(WalkError::Library);
            };
            let Ok(&root_node) = tree.root() else {
                *self.storage = local_storage;
                self.storage.reset_all();
                return Err(WalkError::Library);
            };
            let view = self.view(TsGoViewSpec {
                nodes: tree.as_slice(),
                root_node,
                parents: local_storage.parser.parents(),
                operators: local_storage.parser.operators(),
                tokens: local_storage.parser.tokens(),
                token_kinds,
                source: SourceText(full_text),
                bindings: &mut local_storage.bindings,
                comments: &mut local_storage.comments,
            });
            C::Walk::from((&mut *self.consumer, &view)).run()
        };
        *self.storage = local_storage;
        self.storage.reset_all();
        walk_result?;
        Ok(SyntaxAcceptance::Accepted)
    }
}

/// Bound linear-array preorder traversal session pairing `TsGoTreeService` with one engine visitor.
pub(super) struct TsGoPreorderWalkService<'a, T, V> {
    /// Borrowed Go syntax-tree view.
    tree: &'a T,
    /// Engine-owned preorder callback.
    visitor: &'a mut V,
}

impl<'a, T, V> From<(&'a T, &'a mut V)> for TsGoPreorderWalkService<'a, T, V> {
    fn from((tree, visitor): (&'a T, &'a mut V)) -> Self {
        Self { tree, visitor }
    }
}

impl<I, V> PreorderWalkServicePort for TsGoPreorderWalkService<'_, TsGoTreeService<'_, I>, V>
where
    I: Instruments,
    V: PreorderVisitorServicePort<GoNode>,
{
    fn run(self) -> Result<(), WalkError> {
        let (nodes, operators) = (self.tree.nodes, self.tree.operators);
        let mut leaves = Vec::with_capacity(64_usize);
        let mut struct_depth = 0_usize;
        let mut idx = 0_usize;
        while idx < nodes.len() || !leaves.is_empty() {
            if let Some(&(end, _, _)) = leaves.last()
                && end <= idx
            {
                if let Some((_, node, structural)) = leaves.pop() {
                    if structural == Flag::Raised {
                        struct_depth = struct_depth.saturating_sub(1_usize);
                    }
                    self.visitor.leave(node);
                }
                continue;
            }
            let Some(&flat) = nodes.get(idx) else { break };
            let kind = schemas::flat_kind_bits(flat.kind());
            let leaf = schemas::flat_is_leaf(flat.kind());
            let end = schemas::u32_to_usize(u32::from(flat.subtree_end()))
                .clamp(idx.saturating_add(1_usize), nodes.len());
            let interest = if struct_depth > 0_usize {
                self.visitor.structural_interest(kind)
            } else {
                self.visitor.interest(kind)
            };
            idx = match interest {
                NodeInterest::SkipSubtree => end,
                NodeInterest::DescendOnly => {
                    if leaf == Flag::Lowered {
                        idx.saturating_add(1_usize)
                    } else {
                        end
                    }
                }
                NodeInterest::AncestorsOnly if leaf == Flag::Raised => end,
                NodeInterest::Visit if leaf == Flag::Raised => {
                    let node = GoNode(schemas::try_node_index(idx)?);
                    self.visitor
                        .visit_leaf(node, schemas::flat_node_facts(operators, idx, flat))?;
                    end
                }
                NodeInterest::AncestorsOnly | NodeInterest::Visit => {
                    let node = GoNode(schemas::try_node_index(idx)?);
                    let dec = if interest == NodeInterest::AncestorsOnly {
                        self.visitor.enter_ancestor(node, kind)?
                    } else {
                        self.visitor
                            .enter(node, schemas::flat_node_facts(operators, idx, flat))?
                    };
                    match dec {
                        WalkDecision::Descend => {
                            leaves.push((end, node, Flag::Lowered));
                            idx.saturating_add(1_usize)
                        }
                        WalkDecision::DescendStructuralOnly => {
                            struct_depth = struct_depth.saturating_add(1_usize);
                            leaves.push((end, node, Flag::Raised));
                            idx.saturating_add(1_usize)
                        }
                        WalkDecision::SkipSubtree => end,
                    }
                }
            };
        }
        Ok(())
    }
}

/// Read-only zero-copy `SyntaxTreeServicePort` view over one 16-byte flat preorder Go AST slice.
pub(super) struct TsGoTreeService<'ast, I> {
    /// Borrowed 16-byte flat preorder Go AST nodes for this file (guaranteed non-empty and validated).
    nodes: &'ast [FlatNode<NodeKind, Field>],
    /// Validated root `SourceFile` node at index `0`.
    root_node: FlatNode<NodeKind, Field>,
    /// Borrowed 1-to-1 preorder parent index table aligned with `nodes`.
    parents: &'ast [NodeIndex],
    /// Borrowed 1-to-1 preorder operator tag table aligned with `nodes`.
    operators: &'ast [Operator],
    /// Borrowed pre-lexed Go tokens for this file.
    tokens: &'ast [LexToken],
    /// Exact lexical token-kind bitset accumulated during lexing.
    token_kinds: KindMask,
    /// Borrowed full UTF-8 Go source text.
    source: SourceText<'ast>,
    /// Exclusive worker instrumentation kit.
    instruments: &'ast I,
    /// Borrowed worker-local mutable comments buffer consumed at most once on demand.
    comments_scratch: RefCell<CommentScratch<'ast>>,
    /// Lazily materialized file comments frozen from worker storage in byte order.
    comments: OnceCell<&'ast [RawComment]>,
    /// Lazily resolved file-level imports and per-scope shadow caches.
    qualified: OnceCell<QualifiedState<'ast>>,
    /// Borrowed worker-local mutable bindings buffer consumed at most once on demand.
    bindings_scratch: RefCell<BindingsScratch<'ast>>,
    /// Lazily resolved lexical scopes, symbol read/write counts, and anchor indices.
    bindings: OnceCell<&'ast GoBindingsBuf>,
    /// Lazily computed sound file-level semantic summary bitmask.
    semantic_summary: OnceCell<SemanticSummaryMask>,
}

impl<'ast, I> From<TsGoTreeInput<'ast, I>> for TsGoTreeService<'ast, I> {
    fn from(input: TsGoTreeInput<'ast, I>) -> Self {
        Self {
            nodes: input.nodes,
            root_node: input.root_node,
            parents: input.parents,
            operators: input.operators,
            tokens: input.tokens,
            token_kinds: input.token_kinds,
            source: input.source,
            instruments: input.instruments,
            comments_scratch: RefCell::new(CommentScratch::Available(input.comments)),
            comments: OnceCell::new(),
            qualified: OnceCell::new(),
            bindings_scratch: RefCell::new(BindingsScratch::Available(input.bindings)),
            bindings: OnceCell::new(),
            semantic_summary: OnceCell::new(),
        }
    }
}

impl<'ast, I: Instruments> TsGoTreeService<'ast, I> {
    /// Lazily construct or borrow the file-level imports and per-scope shadow cache.
    #[inline]
    fn ensure_qualified(&self) -> &QualifiedState<'ast> {
        self.qualified.get_or_init(|| {
            self.instruments.measure(TsGoPoint::Qualified.into(), || {
                qualified::collect_file_imports(self.nodes, self.source)
            })
        })
    }

    /// Resolve a `QualifiedName` target pair without heap allocation.
    #[inline]
    fn resolve_qualified_target(&self, node: GoNode) -> QualifiedTarget<'_, 'ast> {
        let QualifiedParts::Parts { pkg, member } =
            qualified::extract_parts(self.nodes, node, self.source)
        else {
            return QualifiedTarget::Absent;
        };
        let state = self.ensure_qualified();
        if state.imports.is_empty() {
            return QualifiedTarget::Absent;
        }
        qualified::resolve_qualified(
            state,
            QualifiedQuery {
                nodes: self.nodes,
                parents: self.parents,
                operators: self.operators,
                node,
                pkg,
                member,
                source: self.source,
            },
        )
    }

    /// Lazily populate and freeze the reusable worker-local Go lexical binding tables without silent fallback.
    #[inline]
    fn ensure_bindings(&self) -> Result<&'ast GoBindingsBuf, WalkError> {
        if let Some(&table) = self.bindings.get() {
            return Ok(table);
        }
        let mut slot = self.bindings_scratch.borrow_mut();
        let BindingsScratch::Available(buf) =
            core::mem::replace(&mut *slot, BindingsScratch::Taken)
        else {
            return Err(WalkError::Library);
        };
        self.instruments.measure(TsGoPoint::Bindings.into(), || {
            bindings::collect_bindings(self.nodes, self.operators, self.source, buf);
        });
        let frozen: &'ast GoBindingsBuf = buf;
        if self.bindings.set(frozen).is_err() {
            return Err(WalkError::Library);
        }
        Ok(frozen)
    }
}

impl<I: Instruments> SyntaxTreeServicePort for TsGoTreeService<'_, I> {
    type Node = GoNode;
    type Preorder<'a, V: PreorderVisitorServicePort<Self::Node> + 'a>
        = TsGoPreorderWalkService<'a, Self, V>
    where
        Self: 'a;

    #[inline]
    fn root(&self) -> Self::Node {
        GoNode(0_u32)
    }

    #[inline]
    fn node(&self, node: Self::Node) -> NodeFacts {
        let flat = schemas::require_node(self.nodes, node, self.root_node);
        schemas::flat_node_facts(self.operators, schemas::u32_to_usize(node.0), flat)
    }

    #[inline]
    fn node_kind(&self, node: Self::Node) -> KindBits {
        schemas::flat_kind_bits(schemas::require_node(self.nodes, node, self.root_node).kind())
    }

    #[inline]
    fn fact_bytes(
        &self,
        node: Self::Node,
        property: SyntaxProperty,
    ) -> Result<SyntaxFactBytes<'_>, WalkError> {
        match literals::fast_fact_text(self.nodes, self.tokens, node, self.source, property) {
            FastFactText::Found(GoFactText::Borrowed(slice)) => {
                return Ok(SyntaxFactBytes::Borrowed(ByteSlice::from(
                    slice.0.as_bytes(),
                )));
            }
            FastFactText::Found(GoFactText::Owned(owned)) => {
                return Ok(SyntaxFactBytes::from(owned.0));
            }
            FastFactText::Absent => return Ok(SyntaxFactBytes::Absent),
            FastFactText::Delegate => {}
        }
        if property == SyntaxProperty::QualifiedName {
            let QualifiedTarget::Found {
                import_path,
                member,
            } = self.resolve_qualified_target(node)
            else {
                return Ok(SyntaxFactBytes::Absent);
            };
            let mut buf = String::with_capacity(import_path.0.len() + 1_usize + member.0.len());
            buf.push_str(import_path.0.as_ref());
            buf.push('.');
            buf.push_str(member.0.as_ref());
            return Ok(SyntaxFactBytes::from(buf));
        }
        Ok(match self.fact(node, property)? {
            SyntaxValue::Text(text) => SyntaxFactBytes::Text(text),
            SyntaxValue::Expression(expr) => SyntaxFactBytes::from(expr.shape.as_ref()),
            SyntaxValue::Absent
            | SyntaxValue::Number(_)
            | SyntaxValue::PatternStatus(_)
            | SyntaxValue::BindingState(_)
            | SyntaxValue::BindingAccess(_)
            | SyntaxValue::FloatOrder { .. }
            | SyntaxValue::Items(_) => SyntaxFactBytes::Absent,
        })
    }

    #[inline]
    fn is_leaf(&self, node: Self::Node) -> Flag {
        schemas::flat_is_leaf(schemas::require_node(self.nodes, node, self.root_node).kind())
    }

    #[inline]
    fn sibling_edges(&self, node: Self::Node) -> SiblingEdges {
        schemas::sibling_edges_of(
            schemas::require_node(self.nodes, node, self.root_node).sibling_position(),
        )
    }

    #[inline]
    fn operator(&self, node: Self::Node) -> NodeOperator {
        tokens::operator_of(self.nodes, self.operators, self.tokens, node)
    }

    #[inline]
    fn children(&self, node: Self::Node, out: &mut NodeList<Self::Node>) {
        schemas::collect_children(self.nodes, node, &mut out.0);
    }

    #[inline]
    fn field_children(&self, node: Self::Node, field: FieldCode, out: &mut NodeList<Self::Node>) {
        schemas::collect_field_children(self.nodes, node, field, &mut out.0);
    }

    #[inline]
    fn field_child(&self, node: Self::Node, field: FieldCode) -> FieldChild<Self::Node> {
        schemas::find_field_child(self.nodes, node, field)
    }

    #[inline]
    fn tokens(&self, node: Self::Node, selection: TokenSelection, out: &mut SyntaxTokenList) {
        let comments = if tokens::selection_needs_comments(selection) == Flag::Raised {
            self.comments()
        } else {
            &[]
        };
        tokens::direct_tokens(
            DirectTokensQuery {
                nodes: self.nodes,
                operators: self.operators,
                tokens: self.tokens,
                comments,
                node,
                source: self.source,
                selection,
            },
            &mut out.0,
        );
    }

    #[inline]
    fn fact(&self, node: Self::Node, property: SyntaxProperty) -> Result<SyntaxValue, WalkError> {
        if literals::is_supported_property(property) == Flag::Lowered {
            return Err(WalkError::Unsupported);
        }
        if property == SyntaxProperty::QualifiedName {
            return match self.resolve_qualified_target(node) {
                QualifiedTarget::Found {
                    import_path,
                    member,
                } => {
                    let mut out =
                        String::with_capacity(import_path.0.len() + 1_usize + member.0.len());
                    out.push_str(import_path.0.as_ref());
                    out.push('.');
                    out.push_str(member.0);
                    Ok(SyntaxValue::Text(out.into()))
                }
                QualifiedTarget::Absent => Ok(SyntaxValue::Absent),
            };
        }
        if property == SyntaxProperty::ScopeId {
            let table = self.ensure_bindings()?;
            return Ok(bindings_scope::resolve_scope_id(self.parents, table, node));
        }
        if bindings_scope::is_binding_property(property) == Flag::Raised {
            let table = self.ensure_bindings()?;
            return Ok(bindings_scope::query_binding(table, node, property));
        }
        Ok(literals::node_local_fact(
            self.nodes,
            self.operators,
            self.tokens,
            node,
            self.source,
            property,
        )
        .unwrap_or(SyntaxValue::Absent))
    }

    fn token_fact(
        &self,
        owner: Self::Node,
        token: SyntaxToken,
        property: SyntaxProperty,
    ) -> Result<SyntaxValue, WalkError> {
        literals::token_fact_value(self.nodes, owner, token, self.source, property)
    }

    fn semantic_diagnostics(&self, out: &mut DiagnosticSpanList) {
        out.0.clear();
    }

    fn span_tokens(
        &self,
        node: Self::Node,
        span: ByteSpan,
        selection: TokenSelection,
        out: &mut SyntaxTokenList,
    ) {
        if span.start > span.end {
            out.0.clear();
            return;
        }
        let mut stack = vec![node];
        let mut children = NodeList(Vec::new());
        while let Some(cur) = stack.pop() {
            self.tokens(cur, selection, out);
            if self.is_leaf(cur) == Flag::Lowered {
                children.0.clear();
                self.children(cur, &mut children);
                stack.extend(children.0.iter().rev().copied());
            }
        }
    }

    fn file_tokens(&self, selection: TokenSelection, out: &mut SyntaxTokenList) {
        let zero = Offset::from(0_u32);
        self.span_tokens(
            self.root(),
            ByteSpan {
                start: zero,
                end: zero,
            },
            selection,
            out,
        );
    }

    #[inline]
    fn absent_node_mask(&self) -> AbsentNodeMask {
        AbsentNodeMask::Unsupported
    }

    #[inline]
    fn token_kind_masks(&self) -> TokenKindMasks {
        TokenKindMasks::supported(self.token_kinds, self.token_kinds)
    }

    #[inline]
    fn has_token_kind(&self, kind: KindBits) -> Flag {
        self.token_kinds[kind]
    }

    fn comments(&self) -> &[RawComment] {
        if self.token_kinds[syntax_types::kind_bits(Kind::Token(Token::Comment))] == Flag::Lowered {
            return &[];
        }
        self.comments.get_or_init(|| {
            let mut slot = self.comments_scratch.borrow_mut();
            match core::mem::replace(&mut *slot, CommentScratch::Taken) {
                CommentScratch::Available(buf) => {
                    self.instruments.measure(TsGoPoint::Comments.into(), || {
                        tokens::scan_comments_into(self.source, buf);
                    });
                    buf.as_slice()
                }
                CommentScratch::Taken => &[],
            }
        })
    }

    fn scoped_directives(&self, out: &mut ScopedDirectiveList) {
        out.0.clear();
    }

    fn semantic_summary(&self) -> FileSemanticSummary {
        let mask = *self.semantic_summary.get_or_init(|| {
            let Ok(table) = self.ensure_bindings() else {
                panic!("Go bindings scratch must be available for semantic_summary");
            };
            bindings_scope::compute_semantic_summary(table)
        });
        FileSemanticSummary::Supported(mask)
    }

    fn binding_nodes(&self, filter: BindingNodeFilter, out: &mut NodeList<Self::Node>) {
        out.0.clear();
        let Ok(table) = self.ensure_bindings() else {
            panic!("Go bindings scratch must be available for binding_nodes");
        };
        bindings_scope::binding_nodes(table, filter, &mut out.0);
    }

    fn flow_region(&self, entry: Self::Node) -> Result<FlowRegion, WalkError> {
        let GoNode(_) = entry;
        Err(WalkError::Unsupported)
    }

    #[inline]
    fn logical_line_end(&self, offset: Offset) -> Offset {
        offset
    }

    #[inline]
    fn semantic_edge(&self, node: Self::Node, edge: SemanticEdge) -> NodeLookup<Self::Node> {
        let Ok(table) = self.ensure_bindings() else {
            panic!("Go bindings scratch must be available for semantic_edge lookup");
        };
        bindings_scope::semantic_target(table, node, edge)
    }

    #[inline]
    fn semantic_edge_with_ancestors(
        &self,
        node: Self::Node,
        edge: SemanticEdge,
        ancestors: &mut NodeList<Self::Node>,
    ) -> NodeLookup<Self::Node> {
        let Ok(table) = self.ensure_bindings() else {
            panic!("Go bindings scratch must be available for semantic_edge_with_ancestors lookup");
        };
        let found = bindings_scope::semantic_target(table, node, edge);
        if let NodeLookup::Found(target) = found {
            bindings_scope::push_ancestors(self.parents, target, &mut ancestors.0);
        }
        found
    }

    #[inline]
    fn has_semantic_edge(&self, node: Self::Node, edge: SemanticEdge) -> Flag {
        match self.semantic_edge(node, edge) {
            NodeLookup::Found(_) => Flag::Raised,
            NodeLookup::Absent => Flag::Lowered,
        }
    }
}
