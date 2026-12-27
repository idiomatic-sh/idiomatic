//! External contract suite proving caller-selected provider registration and sealed SDK query execution.

use ryo::query::{
    BatchBytes, BatchPath, BoundProvider, CompiledQuery, ProfileRecording, ProviderDescriptor,
    ProviderName, ProviderRegistry, QueryPackSpec, RuleSource, RunConfig, RunEntryServicePort as _,
    RunError, RunRequest, SourceFile,
};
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
    SyntaxToken, TokenSelection,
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

/// Minimal single-node tree for external SDK contract verification.
struct ContractTree {
    /// Total source length.
    len: u32,
}

/// Preorder walk emitting one `item` leaf node spanning `0..len`.
struct ContractWalk<'a, V>(&'a ContractTree, &'a mut V);

impl<'a, V> From<(&'a ContractTree, &'a mut V)> for ContractWalk<'a, V> {
    fn from((tree, visitor): (&'a ContractTree, &'a mut V)) -> Self {
        Self(tree, visitor)
    }
}

impl<V: PreorderVisitorServicePort<usize>> PreorderWalkServicePort for ContractWalk<'_, V> {
    fn run(self) -> Result<(), WalkError> {
        let facts = self.0.node(0_usize);
        match self.1.interest(facts.kind) {
            NodeInterest::Visit => self.1.visit_leaf(0_usize, facts),
            NodeInterest::SkipSubtree | NodeInterest::DescendOnly | NodeInterest::AncestorsOnly => {
                Ok(())
            }
        }
    }
}

impl SyntaxTreeServicePort for ContractTree {
    type Node = usize;
    type Preorder<'a, V: PreorderVisitorServicePort<Self::Node> + 'a>
        = ContractWalk<'a, V>
    where
        Self: 'a;

    fn root(&self) -> Self::Node {
        0_usize
    }

    fn is_leaf(&self, _node: Self::Node) -> Flag {
        Flag::Raised
    }

    fn sibling_edges(&self, _node: Self::Node) -> SiblingEdges {
        SiblingEdges::Both
    }

    fn field_child(&self, _node: Self::Node, _field: FieldCode) -> FieldChild<Self::Node> {
        FieldChild::Absent
    }

    fn node(&self, _node: Self::Node) -> NodeFacts {
        NodeFacts {
            kind: KindBits::from(0_u16),
            field: FieldCode::from(0_u16),
            tag: OperatorTag::Absent,
            span: ByteSpan {
                start: Offset::from(0_u32),
                end: Offset::from(self.len),
            },
        }
    }

    fn operator(&self, _node: Self::Node) -> NodeOperator {
        NodeOperator::Absent
    }

    fn children(&self, _node: Self::Node, _out: &mut Vec<Self::Node>) {}

    fn field_children(&self, _node: Self::Node, _field: FieldCode, _out: &mut Vec<Self::Node>) {}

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

/// Minimal native language provider for external SDK contract tests.
#[derive(Clone)]
struct ContractProvider;

/// Session lending [`ContractTree`] to one consumer.
struct ContractSession<'a, C>(&'a mut C);

impl<'a, C> From<(&'a ContractProvider, &'a mut C, &'a mut ())> for ContractSession<'a, C> {
    fn from((_provider, consumer, ()): (&'a ContractProvider, &'a mut C, &'a mut ())) -> Self {
        Self(consumer)
    }
}

impl<C: TreeConsumerServicePort> SyntaxTreeSessionServicePort for ContractSession<'_, C> {
    fn open_tree(
        &mut self,
        _file: NameText<'_>,
        source: ByteSlice<'_>,
    ) -> Result<SyntaxAcceptance, WalkError> {
        let raw: &[u8] = source.into();
        if raw.is_empty() {
            return Ok(SyntaxAcceptance::Rejected);
        }
        let tree = ContractTree {
            len: u32::try_from(raw.len()).unwrap_or(u32::MAX),
        };
        C::Walk::from((&mut *self.0, &tree)).run()?;
        Ok(SyntaxAcceptance::Accepted)
    }
}

impl SyntaxTreeProviderServicePort for ContractProvider {
    type Storage = ();
    type Session<'a, C: TreeConsumerServicePort + 'a>
        = ContractSession<'a, C>
    where
        Self: 'a;

    fn storage(&self) -> Self::Storage {}

    fn grammar(&self) -> WalkVocabulary {
        WalkVocabulary {
            grammar: Vec::new(),
            roots: vec![NameText("item")],
            node_kinds: Count(1_usize),
            kinds: WalkKinds(vec![NameText("item")]),
            fields: FieldNames(vec![NameText("")]),
            fixed: FixedNames(Vec::new()),
        }
    }

    fn capabilities(&self) -> ProviderCapabilities {
        ProviderCapabilities {
            supported_properties: SyntaxPropertyMask::EMPTY,
            token_properties: SyntaxPropertyMask::EMPTY,
            static_name_raw_bytes: RawNameNormalization::Normalized,
            string_decoded_source: StringDecodedSource::LocalSpan,
            escape_introducers: EscapeIntroducers::Backslash,
            binding_target_source: BindingTargetSource::Verbatim,
            scoped_directives: DirectiveSupport::Unsupported,
            binding_root_axis: BindingRootSupport::Unsupported,
            multi_valued_fields: MultiValuedFields::EMPTY,
        }
    }

    fn provider_identity(&self) -> String {
        String::from("sdk-contract:test")
    }
}

#[test]
fn registers_individual_and_grouped_provider_connections() {
    let provider = BoundProvider::new(ProviderName(String::from("first")), ContractProvider)
        .expect("bind provider");
    let compiled = CompiledQuery::compile(
        provider,
        &QueryPackSpec {
            rules: vec![RuleSource {
                name: String::from("r0"),
                source: String::from("match x: item; emit x;"),
            }],
            settings: Vec::new(),
        },
    )
    .expect("compile sealed query");

    let empty_rejection =
        ProviderRegistry::empty().build_runner(compiled.clone(), RunConfig::single_worker());
    assert!(
        matches!(empty_rejection, Err(RunError::InvalidSpec(_))),
        "unregistered provider must be refused by build_runner"
    );

    let single = ProviderRegistry::empty()
        .with_provider(compiled.provider_descriptor())
        .expect("register single provider");
    let dup_single = single.clone().with_provider(compiled.provider_descriptor());
    assert!(
        matches!(dup_single, Err(RunError::InvalidSpec(_))),
        "duplicate provider descriptor must be rejected by with_provider"
    );

    let dup_batch = single.clone().with_connections(|| {
        Ok(vec![
            ProviderDescriptor {
                name: ProviderName(String::from("second")),
            },
            ProviderDescriptor {
                name: ProviderName(String::from("second")),
            },
        ])
    });
    assert!(
        matches!(dup_batch, Err(RunError::InvalidSpec(_))),
        "duplicate provider descriptor inside batch must be rejected by with_connections"
    );

    let registered = single
        .with_connections(|| {
            Ok(vec![
                ProviderDescriptor {
                    name: ProviderName(String::from("second")),
                },
                ProviderDescriptor {
                    name: ProviderName(String::from("third")),
                },
            ])
        })
        .expect("register grouped providers");
    assert_eq!(
        registered.providers.len(),
        3_usize,
        "three providers registered"
    );

    let runner = registered
        .build_runner(compiled, RunConfig::single_worker())
        .expect("build runner for registered provider");
    let execution = runner.run(RunRequest {
        files: vec![SourceFile {
            path: BatchPath(String::from("sample.txt")),
            source: BatchBytes(b"body".to_vec()),
        }],
        recording: ProfileRecording::Off,
    });
    let report = match execution {
        Ok(report) => report,
        Err(err) => panic!("expected SDK batch run to succeed: {err}"),
    };
    assert_eq!(report.files.len(), 1_usize, "one finding emitted");
}
