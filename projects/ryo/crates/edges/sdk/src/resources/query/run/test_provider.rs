//! Shared real `SyntaxTreeProviderServicePort` double for SDK end-to-end tests.
#![cfg(test)]

use ryo_language::author::types::{ByteSlice, FixedNames};
use ryo_language::connection::concepts::vocabulary::types::{
    FieldNames, WalkKinds, WalkVocabulary,
};
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::syntax_stream::schema::{FlowRegion, RawComment, SyntaxValue};
use ryo_language::walk::concepts::syntax_tree::interface::{
    PreorderVisitorServicePort, PreorderWalkServicePort, SyntaxTreeServicePort,
};
use ryo_language::walk::concepts::syntax_tree::schema::{
    BindingNodeFilter, FactBytesMatch, FieldChild, FileSemanticSummary, NodeFacts, NodeInterest,
    NodeLookup, NodeOperator, OperatorTag, ScopedDirective, SemanticEdge, SiblingEdges,
    SyntaxToken, TokenSelection, WalkDecision,
};
use ryo_language::walk::concepts::syntax_tree_provider::interface::{
    BindingRootSupport, BindingTargetSource, DirectiveSupport, EscapeIntroducers,
    MultiValuedFields, ProviderCapabilities, RawNameNormalization, StringDecodedSource,
    SyntaxPropertyMask, SyntaxTreeProviderServicePort, SyntaxTreeSessionServicePort,
};
use ryo_language::walk::concepts::tree_consumer::interface::{
    TreeConsumerServicePort, TreeWalkServicePort as _,
};
use ryo_language::{
    ByteSpan, Count, FieldCode, Flag, KindBits, NameText, Offset, SyntaxAcceptance, SyntaxProperty,
};
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

/// Kind code for `module`.
const KIND_MODULE: u16 = 0;
/// Kind code for `fn_def`.
const KIND_FN_DEF: u16 = 1;
/// Kind code for `ident`.
const KIND_IDENT: u16 = 2;
/// Kind code for `block`.
const KIND_BLOCK: u16 = 3;
/// Field code for `name`.
const FIELD_NAME: u16 = 1;
/// Field code for `body`.
const FIELD_BODY: u16 = 2;

/// One synthetic AST node built by [`DemoProvider`].
#[derive(Clone, Debug)]
struct DemoNode {
    /// Structural facts for this node.
    facts: NodeFacts,
    /// Ordered child indices.
    children: Vec<usize>,
}

/// Owned parsed syntax tree for one file.
#[derive(Clone, Debug)]
struct DemoTree {
    /// Arena of nodes (`0` is always `module`).
    nodes: Vec<DemoNode>,
}

/// Preorder walker over [`DemoTree`].
struct DemoPreorder<'a, V>(&'a DemoTree, &'a mut V);

impl<'a, V> From<(&'a DemoTree, &'a mut V)> for DemoPreorder<'a, V> {
    fn from((tree, visitor): (&'a DemoTree, &'a mut V)) -> Self {
        Self(tree, visitor)
    }
}

impl<V: PreorderVisitorServicePort<usize>> PreorderWalkServicePort for DemoPreorder<'_, V> {
    fn run(self) -> Result<(), WalkError> {
        let mut stack = vec![(0_usize, false)];
        let mut kids = Vec::new();
        while let Some((node, leaving)) = stack.pop() {
            if leaving {
                self.1.leave(node);
                continue;
            }
            let facts = self.0.node(node);
            let leaf = self.0.is_leaf(node);
            let descend = match self.1.interest(facts.kind) {
                NodeInterest::SkipSubtree => false,
                NodeInterest::DescendOnly => leaf == Flag::Lowered,
                NodeInterest::AncestorsOnly if leaf == Flag::Raised => false,
                NodeInterest::Visit if leaf == Flag::Raised => {
                    self.1.visit_leaf(node, facts)?;
                    false
                }
                NodeInterest::AncestorsOnly | NodeInterest::Visit => {
                    let ok = self.1.enter(node, facts)? != WalkDecision::SkipSubtree;
                    if ok && leaf == Flag::Lowered {
                        stack.push((node, true));
                    }
                    ok && leaf == Flag::Lowered
                }
            };
            if descend {
                kids.clear();
                self.0.children(node, &mut kids);
                for &child in kids.iter().rev() {
                    stack.push((child, false));
                }
            }
        }
        Ok(())
    }
}

impl SyntaxTreeServicePort for DemoTree {
    type Node = usize;
    type Preorder<'a, V: PreorderVisitorServicePort<Self::Node> + 'a>
        = DemoPreorder<'a, V>
    where
        Self: 'a;

    fn root(&self) -> Self::Node {
        0_usize
    }

    fn is_leaf(&self, node: Self::Node) -> Flag {
        if self.nodes[node].children.is_empty() {
            Flag::Raised
        } else {
            Flag::Lowered
        }
    }

    fn sibling_edges(&self, _node: Self::Node) -> SiblingEdges {
        SiblingEdges::Both
    }

    fn field_child(&self, node: Self::Node, field: FieldCode) -> FieldChild<Self::Node> {
        let mut found = FieldChild::Absent;
        for &child in &self.nodes[node].children {
            if self.nodes[child].facts.field == field {
                found = match found {
                    FieldChild::Absent => FieldChild::Single(child),
                    FieldChild::Single(_) | FieldChild::Multiple => FieldChild::Multiple,
                };
            }
        }
        found
    }

    fn node(&self, node: Self::Node) -> NodeFacts {
        self.nodes[node].facts
    }

    fn operator(&self, _node: Self::Node) -> NodeOperator {
        NodeOperator::Absent
    }

    fn children(&self, node: Self::Node, out: &mut Vec<Self::Node>) {
        out.extend_from_slice(&self.nodes[node].children);
    }

    fn field_children(&self, node: Self::Node, field: FieldCode, out: &mut Vec<Self::Node>) {
        for &child in &self.nodes[node].children {
            if self.nodes[child].facts.field == field {
                out.push(child);
            }
        }
    }

    fn tokens(&self, _node: Self::Node, _selection: TokenSelection, _out: &mut Vec<SyntaxToken>) {}

    fn fact(&self, _node: Self::Node, _property: SyntaxProperty) -> Result<SyntaxValue, WalkError> {
        Err(WalkError::Unsupported)
    }

    fn comments(&self) -> &[RawComment] {
        &[]
    }

    fn logical_line_end(&self, offset: Offset) -> Offset {
        offset
    }

    fn node_kind(&self, node: Self::Node) -> KindBits {
        self.node(node).kind
    }

    fn span_tokens(
        &self,
        node: Self::Node,
        _span: ByteSpan,
        selection: TokenSelection,
        out: &mut Vec<SyntaxToken>,
    ) {
        ryo_language::walk::concepts::syntax_tree::service::collect_span_tokens(
            self, node, selection, out,
        );
    }

    fn file_tokens(&self, selection: TokenSelection, out: &mut Vec<SyntaxToken>) {
        ryo_language::walk::concepts::syntax_tree::service::collect_file_tokens(
            self, selection, out,
        );
    }

    fn absent_node_mask(
        &self,
    ) -> ryo_language::walk::concepts::syntax_tree::schema::AbsentNodeMask {
        ryo_language::walk::concepts::syntax_tree::schema::AbsentNodeMask::Unsupported
    }

    fn token_kind_masks(
        &self,
    ) -> ryo_language::walk::concepts::syntax_tree::schema::TokenKindMasks {
        ryo_language::walk::concepts::syntax_tree::schema::TokenKindMasks::UNSUPPORTED
    }

    fn semantic_edge(&self, _node: Self::Node, _edge: SemanticEdge) -> NodeLookup<Self::Node> {
        NodeLookup::Absent
    }

    fn semantic_edge_with_ancestors(
        &self,
        _node: Self::Node,
        _edge: SemanticEdge,
        _ancestors: &mut Vec<Self::Node>,
    ) -> NodeLookup<Self::Node> {
        NodeLookup::Absent
    }

    fn has_semantic_edge(&self, _node: Self::Node, _edge: SemanticEdge) -> Flag {
        Flag::Lowered
    }

    fn scoped_directives(&self, _out: &mut Vec<ScopedDirective>) {}

    fn semantic_summary(&self) -> FileSemanticSummary {
        FileSemanticSummary::Unsupported
    }

    fn binding_nodes(&self, _filter: BindingNodeFilter, _out: &mut Vec<Self::Node>) {}

    fn token_fact(
        &self,
        _owner: Self::Node,
        _token: SyntaxToken,
        _property: SyntaxProperty,
    ) -> Result<SyntaxValue, WalkError> {
        Err(WalkError::Unsupported)
    }

    fn semantic_diagnostics(&self, _out: &mut Vec<ByteSpan>) {}

    fn has_token_kind(&self, _kind: KindBits) -> Flag {
        Flag::Lowered
    }

    fn flow_region(&self, _entry: Self::Node) -> Result<FlowRegion, WalkError> {
        Err(WalkError::Unsupported)
    }

    fn with_fact_bytes<R>(
        &self,
        _node: Self::Node,
        _property: SyntaxProperty,
        _inspect: impl FnMut(&[u8]) -> R,
    ) -> Result<FactBytesMatch<R>, WalkError> {
        Err(WalkError::Unsupported)
    }
}

/// Parse demo `fn <name> { <body> }` lines into [`DemoTree`], rejecting empty or `SYNTAX_ERROR` files.
fn parse_demo(source: &[u8]) -> (DemoTree, SyntaxAcceptance, Vec<ByteSpan>) {
    let total_len = u32::try_from(source.len()).unwrap_or(u32::MAX);
    if source.is_empty() || source.starts_with(b"SYNTAX_ERROR") {
        let diag_end = total_len.min(1_u32);
        return (
            DemoTree {
                nodes: vec![DemoNode {
                    facts: NodeFacts {
                        kind: KindBits::from(KIND_MODULE),
                        field: FieldCode::from(0_u16),
                        tag: OperatorTag::Absent,
                        span: ByteSpan {
                            start: Offset::from(0_u32),
                            end: Offset::from(total_len),
                        },
                    },
                    children: Vec::new(),
                }],
            },
            SyntaxAcceptance::Rejected,
            vec![ByteSpan {
                start: Offset::from(0_u32),
                end: Offset::from(diag_end),
            }],
        );
    }

    let mut nodes = vec![DemoNode {
        facts: NodeFacts {
            kind: KindBits::from(KIND_MODULE),
            field: FieldCode::from(0_u16),
            tag: OperatorTag::Absent,
            span: ByteSpan {
                start: Offset::from(0_u32),
                end: Offset::from(total_len),
            },
        },
        children: Vec::new(),
    }];

    let text = std::str::from_utf8(source).unwrap_or("");
    let mut offset = 0_usize;
    for line in text.split_inclusive('\n') {
        let trimmed = line.trim_end_matches(['\r', '\n']);
        if let Some(after_fn) = trimmed.strip_prefix("fn ")
            && let Some((before_brace, _rest)) = after_fn.split_once('{')
        {
            let brace_rel = before_brace.len();
            let name_raw = before_brace.trim();
            let name_start = offset + 3_usize + before_brace.find(name_raw).unwrap_or(0_usize);
            let name_end = name_start + name_raw.len();
            let block_start = offset + 3_usize + brace_rel;
            let block_end = offset + trimmed.len();
            let line_end = offset + trimmed.len();

            let fn_idx = nodes.len();
            let ident_idx = fn_idx + 1_usize;
            let block_idx = fn_idx + 2_usize;
            nodes[0].children.push(fn_idx);
            nodes.push(DemoNode {
                facts: NodeFacts {
                    kind: KindBits::from(KIND_FN_DEF),
                    field: FieldCode::from(0_u16),
                    tag: OperatorTag::Absent,
                    span: ByteSpan {
                        start: Offset::from(u32::try_from(offset).unwrap_or(u32::MAX)),
                        end: Offset::from(u32::try_from(line_end).unwrap_or(u32::MAX)),
                    },
                },
                children: vec![ident_idx, block_idx],
            });
            nodes.push(DemoNode {
                facts: NodeFacts {
                    kind: KindBits::from(KIND_IDENT),
                    field: FieldCode::from(FIELD_NAME),
                    tag: OperatorTag::Absent,
                    span: ByteSpan {
                        start: Offset::from(u32::try_from(name_start).unwrap_or(u32::MAX)),
                        end: Offset::from(u32::try_from(name_end).unwrap_or(u32::MAX)),
                    },
                },
                children: Vec::new(),
            });
            nodes.push(DemoNode {
                facts: NodeFacts {
                    kind: KindBits::from(KIND_BLOCK),
                    field: FieldCode::from(FIELD_BODY),
                    tag: OperatorTag::Absent,
                    span: ByteSpan {
                        start: Offset::from(u32::try_from(block_start).unwrap_or(u32::MAX)),
                        end: Offset::from(u32::try_from(block_end).unwrap_or(u32::MAX)),
                    },
                },
                children: Vec::new(),
            });
        }
        offset += line.len();
    }
    (DemoTree { nodes }, SyntaxAcceptance::Accepted, Vec::new())
}

/// Configurable dialect behavior for [`DemoProvider`], reflected in `provider_identity()`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum DemoDialect {
    /// Standard demo grammar accepting all non-empty, non-`SYNTAX_ERROR` sources.
    #[default]
    Standard,
    /// Strict dialect rejecting any source starting with the given byte prefix.
    RejectPrefix(&'static [u8]),
    /// Misconfigured provider returning an empty `provider_identity()` for negative compile tests.
    EmptyIdentity,
}

/// Real `SyntaxTreeProviderServicePort` test provider for SDK end-to-end tests.
#[derive(Clone, Debug)]
pub(crate) struct DemoProvider {
    /// Total `open_tree` calls observed across all workers.
    pub(crate) opens: Arc<AtomicUsize>,
    /// Provider compile-time capability mask.
    pub(crate) capabilities: ProviderCapabilities,
    /// Authoritative dialect configuration hashed into `provider_identity()`.
    pub(crate) dialect: DemoDialect,
}

impl Default for DemoProvider {
    fn default() -> Self {
        Self::with_counter(Arc::new(AtomicUsize::new(0_usize)))
    }
}

impl DemoProvider {
    /// Default capability profile for demo SDK test providers.
    const fn default_capabilities() -> ProviderCapabilities {
        ProviderCapabilities {
            supported_properties: SyntaxPropertyMask::ALL,
            token_properties: SyntaxPropertyMask::ALL,
            static_name_raw_bytes: RawNameNormalization::Normalized,
            string_decoded_source: StringDecodedSource::LocalSpan,
            escape_introducers: EscapeIntroducers::Backslash,
            binding_target_source: BindingTargetSource::Verbatim,
            scoped_directives: DirectiveSupport::Unsupported,
            binding_root_axis: BindingRootSupport::Unsupported,
            multi_valued_fields: MultiValuedFields::EMPTY,
        }
    }

    /// Construct a provider sharing `opens` atomic counter.
    pub(crate) fn with_counter(opens: Arc<AtomicUsize>) -> Self {
        Self {
            opens,
            capabilities: Self::default_capabilities(),
            dialect: DemoDialect::Standard,
        }
    }

    /// Construct a provider declaring custom `capabilities`.
    pub(crate) fn with_capabilities(capabilities: ProviderCapabilities) -> Self {
        Self {
            opens: Arc::new(AtomicUsize::new(0_usize)),
            capabilities,
            dialect: DemoDialect::Standard,
        }
    }

    /// Construct a provider with a shared counter and dialect configuration.
    pub(crate) fn with_dialect(opens: Arc<AtomicUsize>, dialect: DemoDialect) -> Self {
        Self {
            opens,
            capabilities: Self::default_capabilities(),
            dialect,
        }
    }
}

/// Per-file provider session for [`DemoProvider`].
pub(crate) struct DemoSession<'a, C>(&'a DemoProvider, &'a mut C);

impl<'a, C> From<(&'a DemoProvider, &'a mut C, &'a mut ())> for DemoSession<'a, C> {
    fn from((provider, consumer, ()): (&'a DemoProvider, &'a mut C, &'a mut ())) -> Self {
        Self(provider, consumer)
    }
}

impl<C: TreeConsumerServicePort> SyntaxTreeSessionServicePort for DemoSession<'_, C> {
    fn open_tree(
        &mut self,
        _file: NameText<'_>,
        source: ByteSlice<'_>,
    ) -> Result<SyntaxAcceptance, WalkError> {
        let _prev = self.0.opens.fetch_add(1_usize, Ordering::Relaxed);
        let raw: &[u8] = source.into();
        if let DemoDialect::RejectPrefix(prefix) = self.0.dialect
            && raw.starts_with(prefix)
        {
            let diag_end = u32::try_from(raw.len()).unwrap_or(u32::MAX).min(1_u32);
            let empty_tree = DemoTree {
                nodes: vec![DemoNode {
                    facts: NodeFacts {
                        kind: KindBits::from(KIND_MODULE),
                        field: FieldCode::from(0_u16),
                        tag: OperatorTag::Absent,
                        span: ByteSpan {
                            start: Offset::from(0_u32),
                            end: Offset::from(u32::try_from(raw.len()).unwrap_or(u32::MAX)),
                        },
                    },
                    children: Vec::new(),
                }],
            };
            self.1.syntax_diagnostic(ByteSpan {
                start: Offset::from(0_u32),
                end: Offset::from(diag_end),
            });
            C::Walk::from((&mut *self.1, &empty_tree)).run()?;
            return Ok(SyntaxAcceptance::Rejected);
        }
        let (tree, acceptance, diags) = parse_demo(raw);
        for diag in diags {
            self.1.syntax_diagnostic(diag);
        }
        C::Walk::from((&mut *self.1, &tree)).run()?;
        Ok(acceptance)
    }
}

impl SyntaxTreeProviderServicePort for DemoProvider {
    type Storage = ();
    type Session<'a, C: TreeConsumerServicePort + 'a>
        = DemoSession<'a, C>
    where
        Self: 'a;

    fn storage(&self) -> Self::Storage {}

    fn grammar(&self) -> WalkVocabulary {
        WalkVocabulary {
            grammar: Vec::new(),
            roots: vec![NameText("module")],
            node_kinds: Count(4_usize),
            kinds: WalkKinds(vec![
                NameText("module"),
                NameText("fn_def"),
                NameText("ident"),
                NameText("block"),
            ]),
            fields: FieldNames(vec![NameText(""), NameText("name"), NameText("body")]),
            fixed: FixedNames(Vec::new()),
        }
    }

    fn capabilities(&self) -> ProviderCapabilities {
        self.capabilities
    }

    fn provider_identity(&self) -> String {
        match self.dialect {
            DemoDialect::Standard => String::from("demo-dialect:standard"),
            DemoDialect::RejectPrefix(prefix) => {
                format!(
                    "demo-dialect:reject-prefix:{}",
                    String::from_utf8_lossy(prefix)
                )
            }
            DemoDialect::EmptyIdentity => String::new(),
        }
    }
}
