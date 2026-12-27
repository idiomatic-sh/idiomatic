# idiomatic-sh-ryo-query

Executes compiled structural RyoQL packs across batches of source files on a single canonical LPT work-stealing scheduler with bounded 96 MiB in-flight byte admission, optional warm caching, and streaming or collected reporting.

## Usage example

```rust
use instrumentation::Off;
use ryo_language::author::types::{ByteSlice, FixedNames};
use ryo_language::connection::concepts::vocabulary::types::{
    FieldNames, WalkKinds, WalkVocabulary,
};
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::syntax_stream::schema::{
    FlowRegion, RawComment, SyntaxValue,
};
use ryo_language::walk::concepts::syntax_tree::interface::{
    PreorderVisitorServicePort, PreorderWalkServicePort, SyntaxTreeServicePort,
};
use ryo_language::walk::concepts::syntax_tree::schema::{
    AbsentNodeMask, BindingNodeFilter, FactBytesMatch, FieldChild, FileSemanticSummary, NodeFacts,
    NodeInterest, NodeLookup, NodeOperator, OperatorTag, ScopedDirective, SemanticEdge,
    SiblingEdges, SyntaxToken, TokenKindMasks, TokenSelection,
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
use ryo_query::inbound::use_cases::query::interface::QueryUseCase as _;
use ryo_query::inbound::use_cases::query::sealed::SealedQuery;
use ryo_query::inbound::use_cases::query::types::{
    BatchBytes, BatchPath, ProfileRecording, QueryRequest, RecordedProfile, SourceFile,
};

struct EmptyTree;
struct EmptyWalk;
impl<'a, V> From<(&'a EmptyTree, &'a mut V)> for EmptyWalk {
    fn from(_: (&'a EmptyTree, &'a mut V)) -> Self {
        Self
    }
}
impl PreorderWalkServicePort for EmptyWalk {
    fn run(self) -> Result<(), WalkError> {
        Ok(())
    }
}
impl SyntaxTreeServicePort for EmptyTree {
    type Node = usize;
    type Preorder<'a, V: PreorderVisitorServicePort<Self::Node> + 'a> = EmptyWalk where Self: 'a;
    fn root(&self) -> Self::Node { 0 }
    fn is_leaf(&self, _: Self::Node) -> Flag { Flag::Raised }
    fn sibling_edges(&self, _: Self::Node) -> SiblingEdges { SiblingEdges::Both }
    fn field_child(&self, _: Self::Node, _: FieldCode) -> FieldChild<Self::Node> { FieldChild::Absent }
    fn node(&self, _: Self::Node) -> NodeFacts {
        NodeFacts {
            kind: KindBits::from(0_u16),
            field: FieldCode::from(0_u16),
            tag: OperatorTag::Absent,
            span: ByteSpan { start: Offset::from(0_u32), end: Offset::from(0_u32) },
        }
    }
    fn operator(&self, _: Self::Node) -> NodeOperator { NodeOperator::Absent }
    fn children(&self, _: Self::Node, _: &mut Vec<Self::Node>) {}
    fn field_children(&self, _: Self::Node, _: FieldCode, _: &mut Vec<Self::Node>) {}
    fn tokens(&self, _: Self::Node, _: TokenSelection, _: &mut Vec<SyntaxToken>) {}
    fn fact(&self, _: Self::Node, _: SyntaxProperty) -> Result<SyntaxValue, WalkError> { Err(WalkError::Unsupported) }
    fn with_fact_bytes<R>(&self, _: Self::Node, _: SyntaxProperty, _: impl FnMut(&[u8]) -> R) -> Result<FactBytesMatch<R>, WalkError> { Err(WalkError::Unsupported) }
    fn comments(&self) -> &[RawComment] { &[] }
    fn logical_line_end(&self, offset: Offset) -> Offset { offset }
    fn node_kind(&self, _: Self::Node) -> KindBits { KindBits::from(0_u16) }
    fn span_tokens(&self, _: Self::Node, _: ByteSpan, _: TokenSelection, _: &mut Vec<SyntaxToken>) {}
    fn file_tokens(&self, _: TokenSelection, _: &mut Vec<SyntaxToken>) {}
    fn absent_node_mask(&self) -> AbsentNodeMask { AbsentNodeMask::Unsupported }
    fn token_kind_masks(&self) -> TokenKindMasks { TokenKindMasks::UNSUPPORTED }
    fn semantic_edge(&self, _: Self::Node, _: SemanticEdge) -> NodeLookup<Self::Node> { NodeLookup::Absent }
    fn semantic_edge_with_ancestors(&self, _: Self::Node, _: SemanticEdge, _: &mut Vec<Self::Node>) -> NodeLookup<Self::Node> { NodeLookup::Absent }
    fn has_semantic_edge(&self, _: Self::Node, _: SemanticEdge) -> Flag { Flag::Lowered }
    fn scoped_directives(&self, _: &mut Vec<ScopedDirective>) {}
    fn semantic_summary(&self) -> FileSemanticSummary { FileSemanticSummary::Unsupported }
    fn binding_nodes(&self, _: BindingNodeFilter, _: &mut Vec<Self::Node>) {}
    fn token_fact(&self, _: Self::Node, _: SyntaxToken, _: SyntaxProperty) -> Result<SyntaxValue, WalkError> { Err(WalkError::Unsupported) }
    fn semantic_diagnostics(&self, _: &mut Vec<ByteSpan>) {}
    fn has_token_kind(&self, _: KindBits) -> Flag { Flag::Lowered }
    fn flow_region(&self, _: Self::Node) -> Result<FlowRegion, WalkError> { Err(WalkError::Unsupported) }
}

struct EmptyProvider;
struct EmptySession<'a, C>(&'a mut C);
impl<'a, C> From<(&'a EmptyProvider, &'a mut C, &'a mut ())> for EmptySession<'a, C> {
    fn from((_, consumer, ()): (&'a EmptyProvider, &'a mut C, &'a mut ())) -> Self { Self(consumer) }
}
impl<C: TreeConsumerServicePort> SyntaxTreeSessionServicePort for EmptySession<'_, C> {
    fn open_tree(&mut self, _: NameText<'_>, _: ByteSlice<'_>) -> Result<SyntaxAcceptance, WalkError> {
        C::Walk::from((&mut *self.0, &EmptyTree)).run()?;
        Ok(SyntaxAcceptance::Accepted)
    }
}
impl SyntaxTreeProviderServicePort for EmptyProvider {
    type Storage = ();
    type Session<'a, C: TreeConsumerServicePort + 'a> = EmptySession<'a, C> where Self: 'a;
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
    fn provider_identity(&self) -> String { String::from("doc:empty") }
}

let sealed = SealedQuery::compile(EmptyProvider, "empty", &[], &[], &[], Off)
    .expect("empty sealed query compiles");
let workflow = ryo_query::factory::new(sealed, Off);
let report = workflow
    .query(QueryRequest {
        files: vec![SourceFile {
            path: BatchPath(String::from("sample.txt")),
            source: BatchBytes(b"body".to_vec()),
        }],
        recording: ProfileRecording::Off,
    })
    .expect("batch query succeeds");
assert!(report.files.is_empty());
assert_eq!(report.profile, RecordedProfile::Off);
```
