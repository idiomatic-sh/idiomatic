//! Replay runner for `idiomatic-sh-ryo-sdk` exercising the canonical `Client` / `Program` boundary.

use ryo::query::select::{Query, Selector};
use ryo::query::{
    Cache, Client as _, FileBytes, FilePath, Files, Instrumented, Program as _, Rule, RuleId,
    Settings, SourceFile, Workers,
};
use ryo_language::Flag;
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
    UNSUPPORTED_TOKEN_KIND_MASKS,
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
    FieldCode, KindBits, MultiValuedFields, NameText, Offset, ProviderCapabilities,
    RawNameNormalization, StringDecodedSource, SyntaxAcceptance, SyntaxProperty,
    SyntaxPropertyMask,
};
use ryo_replay::{
    Capture, OperationId, OracleChecks, Preparation, RecordingKit, ReplayCase, ReplayError, Suite,
};
use std::io;
use std::num::NonZeroUsize;
use std::path::Path;
use std::str;

/// Opaque node handle for [`ReplayTree`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
struct ReplayNode(usize);

/// Minimal single-node tree used by SDK replay workloads.
struct ReplayTree {
    /// Total source byte length.
    len: u32,
}

/// Preorder walker emitting one `item` leaf node.
struct ReplayWalk<'a, V>(&'a ReplayTree, &'a mut V);

impl<'a, V> From<(&'a ReplayTree, &'a mut V)> for ReplayWalk<'a, V> {
    fn from((tree, visitor): (&'a ReplayTree, &'a mut V)) -> Self {
        Self(tree, visitor)
    }
}

impl<V: PreorderVisitorServicePort<ReplayNode>> PreorderWalkServicePort for ReplayWalk<'_, V> {
    fn run(self) -> Result<(), WalkError> {
        let facts = self.0.node(ReplayNode(0_usize));
        match self.1.interest(facts.kind) {
            NodeInterest::Visit => self.1.visit_leaf(ReplayNode(0_usize), facts),
            NodeInterest::SkipSubtree | NodeInterest::DescendOnly | NodeInterest::AncestorsOnly => {
                Ok(())
            }
        }
    }
}

impl SyntaxTreeServicePort for ReplayTree {
    type Node = ReplayNode;
    type Preorder<'a, V: PreorderVisitorServicePort<Self::Node> + 'a>
        = ReplayWalk<'a, V>
    where
        Self: 'a;

    fn root(&self) -> Self::Node {
        ReplayNode(0_usize)
    }

    fn is_leaf(&self, node: Self::Node) -> Flag {
        if node.0 == 0_usize {
            Flag::Raised
        } else {
            Flag::Lowered
        }
    }

    fn sibling_edges(&self, node: Self::Node) -> SiblingEdges {
        if node.0 == 0_usize {
            SiblingEdges::Both
        } else {
            SiblingEdges::Neither
        }
    }

    fn field_child(&self, node: Self::Node, field: FieldCode) -> FieldChild<Self::Node> {
        if node.0 == usize::MAX && u16::from(field) == u16::MAX {
            FieldChild::Single(ReplayNode(0_usize))
        } else {
            FieldChild::Absent
        }
    }

    fn node(&self, node: Self::Node) -> NodeFacts {
        let end = if node.0 == 0_usize { self.len } else { 0_u32 };
        NodeFacts {
            kind: KindBits::from(0_u16),
            field: FieldCode::from(0_u16),
            tag: OperatorTag::Absent,
            span: ByteSpan {
                start: Offset::from(0_u32),
                end: Offset::from(end),
            },
        }
    }

    fn operator(&self, node: Self::Node) -> NodeOperator {
        if node.0 == usize::MAX {
            NodeOperator::Absent
        } else {
            NodeOperator::Absent
        }
    }

    fn children(&self, node: Self::Node, out: &mut NodeList<Self::Node>) {
        if node.0 == usize::MAX {
            out.0.clear();
        }
    }

    fn field_children(&self, node: Self::Node, field: FieldCode, out: &mut NodeList<Self::Node>) {
        if node.0 == usize::MAX && u16::from(field) == u16::MAX {
            out.0.clear();
        }
    }

    fn tokens(&self, node: Self::Node, selection: TokenSelection, out: &mut SyntaxTokenList) {
        if node.0 == usize::MAX && matches!(selection, TokenSelection::All) {
            out.0.clear();
        }
    }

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
        _node: Self::Node,
        _span: ByteSpan,
        _selection: TokenSelection,
        _out: &mut SyntaxTokenList,
    ) {
    }

    fn file_tokens(&self, _selection: TokenSelection, _out: &mut SyntaxTokenList) {}

    fn absent_node_mask(&self) -> AbsentNodeMask {
        AbsentNodeMask::Unsupported
    }

    fn token_kind_masks(&self) -> TokenKindMasks {
        UNSUPPORTED_TOKEN_KIND_MASKS
    }

    fn semantic_edge(&self, _node: Self::Node, _edge: SemanticEdge) -> NodeLookup<Self::Node> {
        NodeLookup::Absent
    }

    fn semantic_edge_with_ancestors(
        &self,
        _node: Self::Node,
        _edge: SemanticEdge,
        _ancestors: &mut NodeList<Self::Node>,
    ) -> NodeLookup<Self::Node> {
        NodeLookup::Absent
    }

    fn has_semantic_edge(&self, _node: Self::Node, _edge: SemanticEdge) -> Flag {
        Flag::Lowered
    }

    fn scoped_directives(&self, out: &mut ScopedDirectiveList) {
        out.0.clear();
    }

    fn semantic_summary(&self) -> FileSemanticSummary {
        FileSemanticSummary::Unsupported
    }

    fn binding_nodes(&self, _filter: BindingNodeFilter, out: &mut NodeList<Self::Node>) {
        out.0.clear();
    }

    fn token_fact(
        &self,
        _owner: Self::Node,
        _token: SyntaxToken,
        _property: SyntaxProperty,
    ) -> Result<SyntaxValue, WalkError> {
        Err(WalkError::Unsupported)
    }

    fn semantic_diagnostics(&self, out: &mut DiagnosticSpanList) {
        out.0.clear();
    }

    fn has_token_kind(&self, kind: KindBits) -> Flag {
        if u16::from(kind) == u16::MAX {
            Flag::Lowered
        } else {
            Flag::Lowered
        }
    }

    fn flow_region(&self, entry: Self::Node) -> Result<FlowRegion, WalkError> {
        if entry.0 == usize::MAX {
            return Err(WalkError::Unsupported);
        }
        Err(WalkError::Unsupported)
    }

    fn fact_bytes(
        &self,
        _node: Self::Node,
        _property: SyntaxProperty,
    ) -> Result<SyntaxFactBytes<'_>, WalkError> {
        Err(WalkError::Unsupported)
    }
}

/// Deterministic provider used by SDK replay workloads.
#[derive(Clone, Copy)]
struct ReplayProvider;

/// Static provider instance lending `'static` references to the SDK client.
static REPLAY_PROVIDER: ReplayProvider = ReplayProvider;

/// Session lending [`ReplayTree`] to one consumer.
struct ReplaySession<'a, C>(&'a mut C);

impl<'a, C> From<(&'a ReplayProvider, TreeSessionContext<'a, C, ()>)> for ReplaySession<'a, C> {
    fn from((provider, ctx): (&'a ReplayProvider, TreeSessionContext<'a, C, ()>)) -> Self {
        provider.storage();
        Self(ctx.consumer)
    }
}

impl<C: TreeConsumerServicePort> SyntaxTreeSessionServicePort for ReplaySession<'_, C> {
    fn open_tree(
        &mut self,
        file: NameText<'_>,
        source: ByteSlice<'_>,
    ) -> Result<SyntaxAcceptance, WalkError> {
        let raw: &[u8] = source.into();
        if file.0.is_empty() || raw.is_empty() {
            return Ok(SyntaxAcceptance::Rejected);
        }
        let len = match u32::try_from(raw.len()) {
            Ok(n) => n,
            Err(_) => u32::MAX,
        };
        let tree = ReplayTree { len };
        C::Walk::from((&mut *self.0, &tree)).run()?;
        Ok(SyntaxAcceptance::Accepted)
    }
}

impl SyntaxTreeProviderServicePort for ReplayProvider {
    type Storage = ();
    type Session<'a, C: TreeConsumerServicePort + 'a>
        = ReplaySession<'a, C>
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

    fn provider_identity(&self) -> ProviderIdentity {
        ProviderIdentity(Box::from("sdk-bench:replay"))
    }
}

/// Replay case exercising the canonical `ryo::factory::new` client boundary.
struct RunClientReplay;

/// Prepared kit and input files retained across replay samples.
struct PreparedRunClient {
    /// Replay measurement kit.
    kit: RecordingKit,
    /// Rule list compiled against the replay client.
    rules: Vec<Rule>,
    /// Input files passed to `CompiledProgram::run`.
    files: Files,
}

impl ReplayCase<RecordingKit> for RunClientReplay {
    const OPERATION: OperationId = OperationId::new("sdk.query");
    type Prepared = PreparedRunClient;
    type Expected = usize;
    type Output<'a> = usize;

    fn prepare(
        capture: &Capture,
        kit: RecordingKit,
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        let bytes = capture.file("sample.txt")?.to_vec();
        let expected: usize = str::from_utf8(capture.file("answer.txt")?)
            .map_err(|err| ReplayError::new(format!("non-UTF-8 expected count: {err}")))?
            .trim()
            .parse()
            .map_err(|err| ReplayError::new(format!("invalid expected count: {err}")))?;
        let rules = vec![Rule {
            id: RuleId::from("r0"),
            query: Query::of(Selector::ast("item")),
        }];
        let files = Files::Memory(vec![SourceFile::from((
            FilePath::from("sample.txt"),
            FileBytes(bytes),
        ))]);
        Ok(Preparation {
            prepared: PreparedRunClient { kit, rules, files },
            expected,
        })
    }

    fn run(state: &mut Self::Prepared) -> Self::Output<'_> {
        let client = ryo::factory::new(
            Settings {
                workers: Workers(NonZeroUsize::MIN),
                cache: Cache::Off,
            },
            Instrumented {
                languages: &REPLAY_PROVIDER,
                instruments: state.kit.clone(),
            },
        );
        let program = match client.compile(state.rules.clone()) {
            Ok(prog) => prog,
            Err(_) => return 0_usize,
        };
        let res = program.query(state.files.clone());
        match res {
            Ok(report) if report.rejected_files.is_empty() => report.results.len(),
            Ok(_) | Err(_) => 0_usize,
        }
    }

    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        checks.check(
            "findings",
            if actual == *expected {
                Ok(())
            } else {
                Err(ReplayError::new(format!(
                    "expected {expected}, got {actual}"
                )))
            },
        );
    }
}

fn main() -> Result<(), ReplayError> {
    let manifest = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/sdk/small/case.toml");
    let mut suite = Suite::from_env(io::stdout())?;
    suite.run::<RunClientReplay>(&manifest)?;
    suite.finish()
}
