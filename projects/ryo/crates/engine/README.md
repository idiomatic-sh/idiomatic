# idiomatic-sh-ryo-engine

Executes compiled structural query packs across batches of source files on a single canonical LPT work-stealing scheduler with bounded 96 MiB in-flight byte admission, optional warm caching, and streaming or collected reporting.

## Usage example

```rust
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
    AbsentNodeMask, BindingNodeFilter, DiagnosticSpanList, FieldChild, FileSemanticSummary,
    NodeFacts, NodeList, NodeLookup, NodeOperator, OperatorTag, ScopedDirectiveList, SemanticEdge,
    SiblingEdges, SyntaxFactBytes, SyntaxToken, SyntaxTokenList, TokenKindMasks, TokenSelection,
    UNSUPPORTED_TOKEN_KIND_MASKS,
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
use ryo_engine::inbound::use_cases::query::interface::{
    LanguageSetServicePort, LanguageWorkersServicePort, QueryUseCase as _,
};
use ryo_engine::inbound::use_cases::query::types::{
    BatchBytes, BatchCache, BatchFiles, BatchPath, BatchRequest, BatchTransportService,
    CompilePackRequest, ExecutionWorkers, FileContextMeta, FileModulePath, LanguageEvalInput,
    LanguageEvalOutput, LanguageSpec, LanguageSpecs, ProfileRecording, RecordedProfile,
    RejectedFilePolicy, RuntimeSettings, ScreeningPolicy, SourceFile,
};
use ryo_operators::direct_match::concepts::{
    decision_dag, evaluator, flow_reachability, matcher, screener, token_roots,
};
use ryo_operators::direct_match::interface::DirectMatchServicePort;
use ryo_operators::walk_runner;
use ryo_relations::description::types::LanguageName;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
struct EmptyNode(usize);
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
    type Node = EmptyNode;
    type Preorder<'a, V: PreorderVisitorServicePort<Self::Node> + 'a> = EmptyWalk where Self: 'a;
    fn root(&self) -> Self::Node { EmptyNode(0) }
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
    fn children(&self, _: Self::Node, _: &mut NodeList<Self::Node>) {}
    fn field_children(&self, _: Self::Node, _: FieldCode, _: &mut NodeList<Self::Node>) {}
    fn tokens(&self, _: Self::Node, _: TokenSelection, _: &mut SyntaxTokenList) {}
    fn fact(&self, _: Self::Node, _: SyntaxProperty) -> Result<SyntaxValue, WalkError> { Err(WalkError::Unsupported) }
    fn fact_bytes(&self, _: Self::Node, _: SyntaxProperty) -> Result<SyntaxFactBytes<'_>, WalkError> { Err(WalkError::Unsupported) }
    fn comments(&self) -> &[RawComment] { &[] }
    fn logical_line_end(&self, offset: Offset) -> Offset { offset }
    fn node_kind(&self, _: Self::Node) -> KindBits { KindBits::from(0_u16) }
    fn span_tokens(&self, _: Self::Node, _: ByteSpan, _: TokenSelection, _: &mut SyntaxTokenList) {}
    fn file_tokens(&self, _: TokenSelection, _: &mut SyntaxTokenList) {}
    fn absent_node_mask(&self) -> AbsentNodeMask { AbsentNodeMask::Unsupported }
    fn token_kind_masks(&self) -> TokenKindMasks { UNSUPPORTED_TOKEN_KIND_MASKS }
    fn semantic_edge(&self, _: Self::Node, _: SemanticEdge) -> NodeLookup<Self::Node> { NodeLookup::Absent }
    fn semantic_edge_with_ancestors(&self, _: Self::Node, _: SemanticEdge, _: &mut NodeList<Self::Node>) -> NodeLookup<Self::Node> { NodeLookup::Absent }
    fn has_semantic_edge(&self, _: Self::Node, _: SemanticEdge) -> Flag { Flag::Lowered }
    fn scoped_directives(&self, _: &mut ScopedDirectiveList) {}
    fn semantic_summary(&self) -> FileSemanticSummary { FileSemanticSummary::Unsupported }
    fn binding_nodes(&self, _: BindingNodeFilter, _: &mut NodeList<Self::Node>) {}
    fn token_fact(&self, _: Self::Node, _: SyntaxToken, _: SyntaxProperty) -> Result<SyntaxValue, WalkError> { Err(WalkError::Unsupported) }
    fn semantic_diagnostics(&self, _: &mut DiagnosticSpanList) {}
    fn has_token_kind(&self, _: KindBits) -> Flag { Flag::Lowered }
    fn flow_region(&self, _: Self::Node) -> Result<FlowRegion, WalkError> { Err(WalkError::Unsupported) }
}

struct EmptyProvider;
struct EmptySession<'a, C>(&'a mut C);
impl<'a, C> From<(&'a EmptyProvider, TreeSessionContext<'a, C, ()>)> for EmptySession<'a, C> {
    fn from((_, ctx): (&'a EmptyProvider, TreeSessionContext<'a, C, ()>)) -> Self {
        Self(ctx.consumer)
    }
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
    fn provider_identity(&self) -> ProviderIdentity {
        ProviderIdentity(Box::from("doc:empty"))
    }
}

struct EmptyLanguageSet<'a>(&'a EmptyProvider);
impl<'a> LanguageSetServicePort for EmptyLanguageSet<'a> {
    fn collect_specs(&self) -> LanguageSpecs {
        let id = self.0.provider_identity();
        LanguageSpecs(vec![LanguageSpec { name: LanguageName::from(String::from("empty")), provider_identity: id, vocab: self.0.grammar(), capabilities: self.0.capabilities() }])
    }
    fn open_primary(&self) -> Result<impl DirectMatchServicePort + use<'a>, WalkError> {
        let eval = || evaluator::factory::new(flow_reachability::factory::new(Off), Off);
        let pass = walk_runner::concepts::walk_pass::factory::new(screener::factory::new(eval(), Off), token_roots::factory::new(Off), Off);
        let runner = walk_runner::factory::new(pass, matcher::factory::new(Off), decision_dag::factory::new(Off), eval(), ryo_operators::lexical_scope::factory::new(Off), ryo_operators::flat_tree_validator::factory::new(Off), Off);
        Ok(ryo_operators::factory::new(self.0, runner, Off))
    }
    fn open_workers(&self) -> impl LanguageWorkersServicePort + use<'a> {
        let mut dm = self.open_primary().expect("primary");
        struct W<D>(D);
        impl<D: DirectMatchServicePort> LanguageWorkersServicePort for W<D> {
            fn eval_language(&mut self, inp: LanguageEvalInput<'_>) -> Result<LanguageEvalOutput, WalkError> {
                let _ = inp; Err(WalkError::Library)
            }
        }
        W(dm)
    }
}

let provider = EmptyProvider;
let workflow = ryo_engine::factory::new(
    RuntimeSettings {
        workers: ExecutionWorkers::Single,
        cache: BatchCache::Off,
        screening: ScreeningPolicy::Screened,
    },
    EmptyLanguageSet(&provider),
    BatchTransportService,
    Off,
);
let pack = workflow
    .compile(CompilePackRequest::FromPlans {
        rule_names: Vec::new(),
        settings: Vec::new(),
        plans: Vec::new(),
    })
    .expect("empty pack compiles");
let report = workflow
    .query(BatchRequest {
        program: pack,
        files: BatchFiles::Memory(vec![SourceFile {
            path: BatchPath(String::from("sample.txt")),
            source: BatchBytes(b"body".to_vec()),
            meta: FileContextMeta {
                executable: Flag::Lowered,
                readable: Flag::Raised,
                module: FileModulePath(Box::from("")),
            },
        }]),
        additional_files: Vec::new(),
        recording: ProfileRecording::Off,
        rejected_policy: RejectedFilePolicy::ExcludeFromComparison,
    })
    .expect("batch query succeeds");
assert_eq!(report.files.len(), 1);
assert_eq!(report.profile, RecordedProfile::Off);
```
