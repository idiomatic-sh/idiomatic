# idiomatic-sh-ryo-sdk

Public Rust SDK composing caller-selected language providers, sealed compiled executables, and zero-copy batch structural query execution over `ryo_engine` and `ryo_engine`.

## Usage example

```rust
use ryo::query::{
    BatchBytes, BatchCache, BatchPath, CaptureBinding, EmitExtent, ExecutionWorkers,
    FileContextMeta, FileDelivery, FileIndex, FileLoaderServicePort, LoadedSourceFile, NodeAnchor,
    ProfileRecording, ProviderName, QueryClause, QueryPackSpec, QueryRule, QuerySinkServicePort,
    QuerySpec, RuleArm, RunEntryServicePort as _, RunError, RunRequest, ScreeningPolicy,
    SdkFileModule, SdkHitChunk, SdkRuleName, SdkSettings, SourceFile, SuppressionPolicy,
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
    AbsentNodeMask, BindingNodeFilter, DiagnosticSpanList, FieldChild, FileSemanticSummary,
    NodeFacts, NodeInterest, NodeList, NodeLookup, NodeOperator, OperatorTag, ScopedDirectiveList,
    SemanticEdge, SiblingEdges, SyntaxFactBytes, SyntaxToken, SyntaxTokenList, TokenKindMasks,
    TokenSelection,
};
use ryo_language::walk::concepts::syntax_tree_provider::interface::{
    SyntaxTreeProviderServicePort, SyntaxTreeSessionServicePort,
};
use ryo_language::walk::concepts::syntax_tree_provider::types::{
    ProviderIdentity, TreeSessionContext,
};
use ryo_language::walk::concepts::tree_consumer::interface::{
    TreeConsumerServicePort, TreeWalkServicePort as _,
};
use ryo_language::{
    BindingRootSupport, BindingTargetSource, ByteSpan, Count, DirectiveSupport, EscapeIntroducers,
    FieldCode, Flag, KindBits, MultiValuedFields, NameText, Offset, ProviderCapabilities,
    RawNameNormalization, StringDecodedSource, SyntaxAcceptance, SyntaxProperty,
    SyntaxPropertyMask,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
struct DemoNode(usize);
struct DemoTree(u32);
struct DemoWalk<'a, V>(&'a DemoTree, &'a mut V);
impl<'a, V> From<(&'a DemoTree, &'a mut V)> for DemoWalk<'a, V> {
    fn from((tree, visitor): (&'a DemoTree, &'a mut V)) -> Self { Self(tree, visitor) }
}
impl<V: PreorderVisitorServicePort<DemoNode>> PreorderWalkServicePort for DemoWalk<'_, V> {
    fn run(self) -> Result<(), WalkError> {
        let facts = self.0.node(DemoNode(0));
        if matches!(self.1.interest(facts.kind), NodeInterest::Visit) {
            self.1.visit_leaf(DemoNode(0), facts)?;
        }
        Ok(())
    }
}
impl SyntaxTreeServicePort for DemoTree {
    type Node = DemoNode;
    type Preorder<'a, V: PreorderVisitorServicePort<Self::Node> + 'a> = DemoWalk<'a, V> where Self: 'a;
    fn root(&self) -> Self::Node { DemoNode(0) }
    fn is_leaf(&self, _node: Self::Node) -> Flag { Flag::Raised }
    fn sibling_edges(&self, _node: Self::Node) -> SiblingEdges { SiblingEdges::Both }
    fn field_child(&self, _node: Self::Node, _field: FieldCode) -> FieldChild<Self::Node> { FieldChild::Absent }
    fn node(&self, _node: Self::Node) -> NodeFacts {
        NodeFacts { kind: KindBits::from(0_u16), field: FieldCode::from(0_u16), tag: OperatorTag::Absent, span: ByteSpan { start: Offset::from(0_u32), end: Offset::from(self.0) } }
    }
    fn operator(&self, _node: Self::Node) -> NodeOperator { NodeOperator::Absent }
    fn children(&self, _node: Self::Node, _out: &mut NodeList<Self::Node>) {}
    fn field_children(&self, _node: Self::Node, _field: FieldCode, _out: &mut NodeList<Self::Node>) {}
    fn tokens(&self, _node: Self::Node, _selection: TokenSelection, _out: &mut SyntaxTokenList) {}
    fn fact(&self, _node: Self::Node, _property: SyntaxProperty) -> Result<SyntaxValue, WalkError> { Err(WalkError::Unsupported) }
    fn fact_bytes(&self, _node: Self::Node, _property: SyntaxProperty) -> Result<SyntaxFactBytes<'_>, WalkError> { Err(WalkError::Unsupported) }
    fn comments(&self) -> &[RawComment] { &[] }
    fn logical_line_end(&self, offset: Offset) -> Offset { offset }
    fn node_kind(&self, node: Self::Node) -> KindBits { self.node(node).kind }
    fn span_tokens(&self, _node: Self::Node, _span: ByteSpan, _selection: TokenSelection, _out: &mut SyntaxTokenList) {}
    fn file_tokens(&self, _selection: TokenSelection, _out: &mut SyntaxTokenList) {}
    fn absent_node_mask(&self) -> AbsentNodeMask { AbsentNodeMask::Unsupported }
    fn token_kind_masks(&self) -> TokenKindMasks { TokenKindMasks::UNSUPPORTED }
    fn semantic_edge(&self, _node: Self::Node, _edge: SemanticEdge) -> NodeLookup<Self::Node> { NodeLookup::Absent }
    fn semantic_edge_with_ancestors(&self, _node: Self::Node, _edge: SemanticEdge, _anc: &mut NodeList<Self::Node>) -> NodeLookup<Self::Node> { NodeLookup::Absent }
    fn has_semantic_edge(&self, _node: Self::Node, _edge: SemanticEdge) -> Flag { Flag::Lowered }
    fn scoped_directives(&self, _out: &mut ScopedDirectiveList) {}
    fn semantic_summary(&self) -> FileSemanticSummary { FileSemanticSummary::Unsupported }
    fn binding_nodes(&self, _filter: BindingNodeFilter, _out: &mut NodeList<Self::Node>) {}
    fn token_fact(&self, _owner: Self::Node, _token: SyntaxToken, _property: SyntaxProperty) -> Result<SyntaxValue, WalkError> { Err(WalkError::Unsupported) }
    fn semantic_diagnostics(&self, _out: &mut DiagnosticSpanList) {}
    fn has_token_kind(&self, _kind: KindBits) -> Flag { Flag::Lowered }
    fn flow_region(&self, _entry: Self::Node) -> Result<FlowRegion, WalkError> { Err(WalkError::Unsupported) }
}

struct DemoProvider;
struct DemoSession<'a, C>(&'a mut C);
impl<'a, C> From<(&'a DemoProvider, TreeSessionContext<'a, C, ()>)> for DemoSession<'a, C> {
    fn from((_provider, ctx): (&'a DemoProvider, TreeSessionContext<'a, C, ()>)) -> Self {
        Self(ctx.consumer)
    }
}
impl<C: TreeConsumerServicePort> SyntaxTreeSessionServicePort for DemoSession<'_, C> {
    fn open_tree(&mut self, _file: NameText<'_>, source: ByteSlice<'_>) -> Result<SyntaxAcceptance, WalkError> {
        let len = u32::try_from(<&[u8]>::from(source).len()).unwrap_or(u32::MAX);
        let tree = DemoTree(len);
        C::Walk::from((&mut *self.0, &tree)).run()?;
        Ok(SyntaxAcceptance::Accepted)
    }
}
impl SyntaxTreeProviderServicePort for DemoProvider {
    type Storage = ();
    type Session<'a, C: TreeConsumerServicePort + 'a> = DemoSession<'a, C> where Self: 'a;
    fn storage(&self) -> Self::Storage {}
    fn grammar(&self) -> WalkVocabulary {
        WalkVocabulary { grammar: Vec::new(), roots: vec![NameText("item")], node_kinds: Count(1), kinds: WalkKinds(vec![NameText("item")]), fields: FieldNames(vec![NameText("")]), fixed: FixedNames(Vec::new()) }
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
    fn provider_identity(&self) -> ProviderIdentity {
        ProviderIdentity(Box::from("sdk-readme:demo"))
    }
}

struct DemoLoader;
impl FileLoaderServicePort for DemoLoader {
    fn load_file(&self, _index: FileIndex, _path: &BatchPath) -> Result<LoadedSourceFile, RunError> {
        Ok(LoadedSourceFile {
            loaded_source: BatchBytes(Vec::new()),
            loaded_meta: FileContextMeta {
                executable: Flag::Lowered,
                readable: Flag::Raised,
                module: SdkFileModule(Box::from("")),
            },
        })
    }
}

struct DemoSink;
impl QuerySinkServicePort for DemoSink {
    fn on_file_chunk(&self, _file_index: FileIndex, _hits: SdkHitChunk<'_>) -> Result<(), RunError> { Ok(()) }
    fn on_file(&self, _delivery: FileDelivery) -> Result<(), RunError> { Ok(()) }
}

let provider = DemoProvider;
let entry = ryo::factory::new(
    SdkSettings {
        provider_name: ProviderName(String::from("sample")),
        workers: ExecutionWorkers::Single,
        cache: BatchCache::Off,
        screening: ScreeningPolicy::Screened,
    },
    &provider,
    DemoLoader,
    DemoSink,
);
let mut root = NodeAnchor::kind("item");
root.node_bind = CaptureBinding::Named("x".into());
let compiled = entry
    .compile(QueryPackSpec {
        pack_rules: vec![QueryRule {
            rule_name: SdkRuleName(String::from("r0")),
            query: QuerySpec::of(RuleArm::Emit {
                clause: QueryClause::matching(root),
                primary: "x".into(),
                extent: EmitExtent::Primary,
                suppression: SuppressionPolicy::None,
            }),
        }],
        pack_settings: Vec::new(),
    })
    .expect("compile");
let report = entry
    .run(RunRequest {
        program: compiled,
        files: vec![SourceFile {
            path: BatchPath(String::from("sample.txt")),
            source: BatchBytes(b"body".to_vec()),
        }],
        recording: ProfileRecording::Off,
    })
    .expect("valid batch executes through sealed SDK query runner");
assert_eq!(report.files.len(), 1);
```
