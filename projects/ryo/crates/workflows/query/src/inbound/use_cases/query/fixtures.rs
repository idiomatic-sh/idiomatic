//! Test fixtures and a real `SyntaxTreeProviderServicePort` double for batch query tests.

use super::sealed::{ExpectedHostedSchema, SealedMultiFileQuery, SealedQuery};
use super::types::DescriptorSetting;
use instrumentation::Off;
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
use ryo_plan::compare_plan::interface::ComparePlanServicePort as _;
use ryo_plan::compare_plan::types::{ParameterBindings, RelationSchema};
use ryo_plan::pattern_plan::interface::PatternPlanServicePort as _;
use ryo_relations::description::types::{FieldWord, KindVocabulary, KindWord, LanguageName};
use ryo_ryoql::pattern::types::PatternLibrary;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

pub(crate) mod contract;
mod engines;

pub(crate) use engines::{
    empty_request, expected_quiet_report, failing_sealed_query, quiet_request, stub_sealed_query,
};

/// Kind code for `module` root node.
const KIND_MODULE: u16 = 0;
/// Kind code for `fn_def` node.
const KIND_FN_DEF: u16 = 1;
/// Kind code for `ident` node.
const KIND_IDENT: u16 = 2;
/// Kind code for `block` node.
const KIND_BLOCK: u16 = 3;
/// Field code for `name`.
const FIELD_NAME: u16 = 1;
/// Field code for `body`.
const FIELD_BODY: u16 = 2;

/// One synthetic AST node built by `MockSyntaxProvider`.
#[derive(Clone, Debug)]
struct MockNode {
    /// Structural facts of this node.
    facts: NodeFacts,
    /// Ordered child node indices.
    children: Vec<usize>,
}

/// Owned parsed syntax tree built per file by `MockSyntaxProvider`.
#[derive(Clone, Debug)]
struct MockTree {
    /// Arena of nodes (`0` is always `module`).
    nodes: Vec<MockNode>,
}

/// Preorder walker over `MockTree`.
struct MockPreorder<'a, V>(&'a MockTree, &'a mut V);

impl<'a, V> From<(&'a MockTree, &'a mut V)> for MockPreorder<'a, V> {
    fn from((tree, visitor): (&'a MockTree, &'a mut V)) -> Self {
        Self(tree, visitor)
    }
}

impl<V: PreorderVisitorServicePort<usize>> PreorderWalkServicePort for MockPreorder<'_, V> {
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

impl SyntaxTreeServicePort for MockTree {
    type Node = usize;
    type Preorder<'a, V: PreorderVisitorServicePort<Self::Node> + 'a>
        = MockPreorder<'a, V>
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

    fn with_fact_bytes<R>(
        &self,
        _node: Self::Node,
        _property: SyntaxProperty,
        _inspect: impl FnMut(&[u8]) -> R,
    ) -> Result<FactBytesMatch<R>, WalkError> {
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
}

/// Parse toy demo syntax (`fn <name> { <body> }` lines or generic `ident` body) into `MockTree`.
fn parse_demo_source(source: &[u8]) -> (MockTree, SyntaxAcceptance, Vec<ByteSpan>) {
    let total_len = u32::try_from(source.len()).unwrap_or(u32::MAX);
    if source.is_empty() || source.starts_with(b"SYNTAX_ERROR") {
        let diag_end = total_len.min(1_u32);
        return (
            MockTree {
                nodes: vec![MockNode {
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

    let mut nodes = vec![MockNode {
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
            let name_start = offset + 3_usize + after_fn.find(name_raw).unwrap_or(0_usize);
            let name_end = name_start + name_raw.len();
            let block_start = offset + 3_usize + brace_rel;
            let block_end = offset + trimmed.len();
            let line_end = offset + trimmed.len();

            let fn_idx = nodes.len();
            let ident_idx = fn_idx + 1_usize;
            let block_idx = fn_idx + 2_usize;
            nodes[0].children.push(fn_idx);
            nodes.push(MockNode {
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
            nodes.push(MockNode {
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
            nodes.push(MockNode {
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

    (MockTree { nodes }, SyntaxAcceptance::Accepted, Vec::new())
}

/// Fault-injection behavior configured on [`MockSyntaxProvider`] for dependency-substitution tests.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ProviderFaultMode {
    /// Parse and emit syntax trees normally.
    Normal,
    /// Trigger path-keyed errors and panics for worker-error precedence tests.
    SelectiveFailures,
    /// Always fail `open_tree` with `WalkError::Library`.
    AlwaysLibraryError,
}

/// Real `SyntaxTreeProviderServicePort` test provider counting `open_tree` calls.
#[derive(Clone, Debug)]
pub(crate) struct MockSyntaxProvider {
    /// Count of `open_tree` invocations across all threads.
    pub(crate) opens: Arc<AtomicUsize>,
    /// Provider capability mask validated at compile time.
    pub(crate) capabilities: ProviderCapabilities,
    /// Fault-injection mode for testing walk error and panic handling.
    pub(crate) fault_mode: ProviderFaultMode,
}

impl Default for MockSyntaxProvider {
    fn default() -> Self {
        Self::with_counter(Arc::new(AtomicUsize::new(0_usize)))
    }
}

impl MockSyntaxProvider {
    /// Default capability profile for mock test providers.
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

    /// Construct a fresh mock provider sharing `opens` counter.
    pub(crate) fn with_counter(opens: Arc<AtomicUsize>) -> Self {
        Self {
            opens,
            capabilities: Self::default_capabilities(),
            fault_mode: ProviderFaultMode::Normal,
        }
    }

    /// Construct a mock provider triggering deterministic errors/panics on special paths.
    pub(crate) fn with_selective_failures(opens: Arc<AtomicUsize>) -> Self {
        Self {
            opens,
            capabilities: Self::default_capabilities(),
            fault_mode: ProviderFaultMode::SelectiveFailures,
        }
    }

    /// Construct a mock provider that always returns `WalkError::Library` on `open_tree`.
    pub(crate) fn always_failing() -> Self {
        Self {
            opens: Arc::new(AtomicUsize::new(0_usize)),
            capabilities: Self::default_capabilities(),
            fault_mode: ProviderFaultMode::AlwaysLibraryError,
        }
    }
}

/// Per-file provider session for `MockSyntaxProvider`.
pub(crate) struct MockSession<'a, C>(&'a MockSyntaxProvider, &'a mut C);

impl<'a, C> From<(&'a MockSyntaxProvider, &'a mut C, &'a mut ())> for MockSession<'a, C> {
    fn from((provider, consumer, ()): (&'a MockSyntaxProvider, &'a mut C, &'a mut ())) -> Self {
        Self(provider, consumer)
    }
}

impl<C: TreeConsumerServicePort> SyntaxTreeSessionServicePort for MockSession<'_, C> {
    fn open_tree(
        &mut self,
        file: NameText<'_>,
        source: ByteSlice<'_>,
    ) -> Result<SyntaxAcceptance, WalkError> {
        let _prev = self.0.opens.fetch_add(1_usize, Ordering::Relaxed);
        match self.0.fault_mode {
            ProviderFaultMode::Normal => {}
            ProviderFaultMode::AlwaysLibraryError => return Err(WalkError::Library),
            ProviderFaultMode::SelectiveFailures => {
                let path: &str = file.into();
                if path == "src/err_low.demo" {
                    return Err(WalkError::Unsupported);
                }
                assert_ne!(
                    path, "src/panic_high.demo",
                    "simulated worker panic on high-index large file"
                );
                if path == "src/err_high.demo" {
                    return Err(WalkError::Library);
                }
            }
        }
        let bytes: &[u8] = source.into();
        let (tree, acceptance, diags) = parse_demo_source(bytes);
        for diag in diags {
            self.1.syntax_diagnostic(diag);
        }
        C::Walk::from((&mut *self.1, &tree)).run()?;
        Ok(acceptance)
    }
}

impl SyntaxTreeProviderServicePort for MockSyntaxProvider {
    type Storage = ();
    type Session<'a, C: TreeConsumerServicePort + 'a>
        = MockSession<'a, C>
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
        String::from("query-fixture:mock")
    }
}

/// Convert `WalkVocabulary` to `(KindVocabulary, Count)` for test planning.
pub(crate) fn mock_kind_vocabulary(provider: &MockSyntaxProvider) -> (KindVocabulary, Count) {
    let walk = provider.grammar();
    let vocab = KindVocabulary {
        grammar: walk.grammar,
        roots: walk
            .roots
            .into_iter()
            .map(|w| KindWord::from(String::from(w.0)))
            .collect(),
        language: LanguageName::from(String::from("demo")),
        kinds: walk
            .kinds
            .0
            .into_iter()
            .map(|w| KindWord::from(String::from(w.0)))
            .collect(),
        fields: walk
            .fields
            .0
            .into_iter()
            .map(|w| FieldWord::from(String::from(w.0)))
            .collect(),
        fixed: Vec::new(),
    };
    (vocab, walk.node_kinds)
}

/// Compile one or more RyoQL rules into a [`SealedQuery`] backed by `provider`.
pub(crate) fn compile_sealed_query(
    provider: MockSyntaxProvider,
    adapter_id: &str,
    rules: &[(&str, &str)],
    settings: &[(&str, &str)],
) -> SealedQuery<MockSyntaxProvider> {
    let (vocab, node_count) = mock_kind_vocabulary(&provider);
    let caps = provider.capabilities();
    let tokens = ryo_ryoql::query_tokens::factory::new(Off);
    let parser = ryo_ryoql::factory::new(tokens, PatternLibrary::empty(), Off);
    let planner = ryo_plan::factory::new(parser, Off);
    let mut plans = Vec::with_capacity(rules.len());
    let mut names = Vec::with_capacity(rules.len());
    for &(name, src) in rules {
        let plan = planner
            .lower_with_capabilities(src.into(), &vocab, node_count, caps)
            .expect("test rule lowers cleanly");
        plans.push(plan);
        names.push(Box::from(name));
    }
    let desc_settings: Vec<DescriptorSetting> = settings
        .iter()
        .map(|&(key, val)| DescriptorSetting {
            key: Box::from(key),
            value: Box::from(val),
        })
        .collect();
    SealedQuery::compile(provider, adapter_id, &names, &desc_settings, &plans, Off)
        .expect("sealed query compiles cleanly")
}

/// Compile a full multi-file RyoQL query into a [`SealedMultiFileQuery`] backed by `provider`.
pub(crate) fn compile_sealed_multi(
    provider: MockSyntaxProvider,
    adapter_id: &str,
    source: &str,
    hosted_schemas: &[RelationSchema],
    expected_hosted: Vec<ExpectedHostedSchema>,
) -> SealedMultiFileQuery<MockSyntaxProvider> {
    let (vocab, node_count) = mock_kind_vocabulary(&provider);
    let mut planner_schemas = hosted_schemas.to_vec();
    planner_schemas.push(RelationSchema {
        name: ryo_ryoql::query_tokens::types::WordText::from("files"),
        columns: vec![
            ryo_plan::compare_plan::types::RelationColumnSchema {
                name: ryo_ryoql::query_tokens::types::WordText::from("path"),
                cell_type: ryo_plan::compare_plan::types::CompareCellType::File,
            },
            ryo_plan::compare_plan::types::RelationColumnSchema {
                name: ryo_ryoql::query_tokens::types::WordText::from("lines"),
                cell_type: ryo_plan::compare_plan::types::CompareCellType::Number,
            },
            ryo_plan::compare_plan::types::RelationColumnSchema {
                name: ryo_ryoql::query_tokens::types::WordText::from("bytes"),
                cell_type: ryo_plan::compare_plan::types::CompareCellType::Number,
            },
        ],
    });
    let tokens = ryo_ryoql::query_tokens::factory::new(Off);
    let parser = ryo_ryoql::factory::new(tokens, PatternLibrary::empty(), Off);
    let planner = ryo_plan::compare_plan::factory::new(parser, Off);
    let plan = planner
        .plan_query_with_capabilities(
            source.into(),
            &vocab,
            node_count,
            &planner_schemas,
            &ParameterBindings::empty(),
            provider.capabilities(),
        )
        .expect("multi-file test query plans cleanly");
    SealedMultiFileQuery::compile(provider, adapter_id, &plan, expected_hosted, Off)
        .expect("sealed multi-file query compiles cleanly")
}
