//! Behavioral unit tests for `Client` and `Program` covering single-file, disk, multi-language, and cross-file queries.

use crate::cases::{self, Case, CaseName, Expect, Word};
use crate::public::query::client::{Client, Program as _};
use crate::public::query::errors::Error;
use crate::public::query::types::{
    ByteOffset, ByteSpan, Cache, CacheOutcome, CompileErrorDetail, Diagnostic, DiskFile, Field,
    FieldName, FieldText, FieldValue, FileBytes, FileCount, FileExecutable, FileMeta, FilePath,
    FileReadability, Files, ModulePath, QueryResult, RejectedFile, Report, Rule, RuleCount, RuleId,
    Settings, SourceFile, Span, Stats, StreamItem, StreamReport, Workers,
};
#[cfg(feature = "instrumentation")]
use crate::public::query::types::{DispatchCount, Instrumented, NodeCount};
use instrumentation::Off;
#[cfg(feature = "instrumentation")]
use instrumentation::recording::Recorder;
use ryo_engine::inbound::use_cases::query::interface::{
    LanguageSetServicePort, LanguageWorkersServicePort, QueryUseCase as _,
};
use ryo_engine::inbound::use_cases::query::types::{
    BatchCache as CoreBatchCache, BatchTransportService, CompilePackRequest, CompiledPack,
    ExecutionWorkers as CoreExecutionWorkers, LanguageEvalInput, LanguageEvalOutput, LanguageSpec,
    LanguageSpecs, RuntimeSettings, ScreeningPolicy as CoreScreeningPolicy,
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
    BindingRootSupport, BindingTargetSource, ByteSpan as CoreByteSpan, Count, DirectiveSupport,
    EscapeIntroducers, FieldCode, Flag, KindBits, LanguageName, MultiValuedFields, NameText,
    Offset, ProviderCapabilities, RawNameNormalization, StringDecodedSource, SyntaxAcceptance,
    SyntaxProperty, SyntaxPropertyMask,
};
use ryo_operators::direct_match::interface::DirectMatchServicePort;
use ryo_plan::select::types::{
    Arm, BoundBranch, BoundSelector, Branch, CountPred, CountSelector, CrossSelector, EmitValue,
    Expr, MatchKey, NodeVar, PropRef, Property, Query, Selector, SpanPoint,
};
use std::collections::HashMap;
use std::fs::{self, File, Permissions};
use std::io::ErrorKind;
use std::num::NonZeroUsize;
#[cfg(unix)]
use std::os::unix::fs::{self as unix_fs, PermissionsExt as _};
use std::path::PathBuf;
use std::sync::Arc;
use std::thread;
use std::thread::Builder;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(super) struct TestNode(usize);

pub(super) struct TestTree {
    len: u32,
    emit_diag: Flag,
}

pub(super) struct TestWalk<'a, V>(&'a TestTree, &'a mut V);

impl<'a, V> From<(&'a TestTree, &'a mut V)> for TestWalk<'a, V> {
    fn from((tree, visitor): (&'a TestTree, &'a mut V)) -> Self {
        Self(tree, visitor)
    }
}

impl<V: PreorderVisitorServicePort<TestNode>> PreorderWalkServicePort for TestWalk<'_, V> {
    fn run(self) -> Result<(), WalkError> {
        let facts = self.0.node(TestNode(0_usize));
        match self.1.interest(facts.kind) {
            NodeInterest::Visit => self.1.visit_leaf(TestNode(0_usize), facts),
            NodeInterest::SkipSubtree | NodeInterest::DescendOnly | NodeInterest::AncestorsOnly => {
                Ok(())
            }
        }
    }
}

impl SyntaxTreeServicePort for TestTree {
    type Node = TestNode;
    type Preorder<'a, V: PreorderVisitorServicePort<Self::Node> + 'a>
        = TestWalk<'a, V>
    where
        Self: 'a;

    fn root(&self) -> Self::Node {
        TestNode(0_usize)
    }
    fn is_leaf(&self, _: Self::Node) -> Flag {
        Flag::Raised
    }
    fn sibling_edges(&self, _: Self::Node) -> SiblingEdges {
        SiblingEdges::Both
    }
    fn field_child(&self, _: Self::Node, _: FieldCode) -> FieldChild<Self::Node> {
        FieldChild::Absent
    }
    fn node(&self, _: Self::Node) -> NodeFacts {
        NodeFacts {
            kind: KindBits::from(0_u16),
            field: FieldCode::from(0_u16),
            tag: OperatorTag::Absent,
            span: CoreByteSpan {
                start: Offset::from(0_u32),
                end: Offset::from(self.len),
            },
        }
    }
    fn operator(&self, _: Self::Node) -> NodeOperator {
        NodeOperator::Absent
    }
    fn children(&self, _: Self::Node, _: &mut NodeList<Self::Node>) {}
    fn field_children(&self, _: Self::Node, _: FieldCode, _: &mut NodeList<Self::Node>) {}
    fn tokens(&self, _: Self::Node, _: TokenSelection, _: &mut SyntaxTokenList) {}
    fn fact(&self, _: Self::Node, _: SyntaxProperty) -> Result<SyntaxValue, WalkError> {
        Err(WalkError::Unsupported)
    }
    fn fact_bytes(
        &self,
        _: Self::Node,
        _: SyntaxProperty,
    ) -> Result<SyntaxFactBytes<'_>, WalkError> {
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
        _: Self::Node,
        _: CoreByteSpan,
        _: TokenSelection,
        _: &mut SyntaxTokenList,
    ) {
    }
    fn file_tokens(&self, _: TokenSelection, _: &mut SyntaxTokenList) {}
    fn absent_node_mask(&self) -> AbsentNodeMask {
        AbsentNodeMask::Unsupported
    }
    fn token_kind_masks(&self) -> TokenKindMasks {
        TokenKindMasks::UNSUPPORTED
    }
    fn semantic_edge(&self, _: Self::Node, _: SemanticEdge) -> NodeLookup<Self::Node> {
        NodeLookup::Absent
    }
    fn semantic_edge_with_ancestors(
        &self,
        _: Self::Node,
        _: SemanticEdge,
        _: &mut NodeList<Self::Node>,
    ) -> NodeLookup<Self::Node> {
        NodeLookup::Absent
    }
    fn has_semantic_edge(&self, _: Self::Node, _: SemanticEdge) -> Flag {
        Flag::Lowered
    }
    fn scoped_directives(&self, _: &mut ScopedDirectiveList) {}
    fn semantic_summary(&self) -> FileSemanticSummary {
        FileSemanticSummary::Unsupported
    }
    fn binding_nodes(&self, _: BindingNodeFilter, _: &mut NodeList<Self::Node>) {}
    fn token_fact(
        &self,
        _: Self::Node,
        _: SyntaxToken,
        _: SyntaxProperty,
    ) -> Result<SyntaxValue, WalkError> {
        Err(WalkError::Unsupported)
    }
    fn semantic_diagnostics(&self, out: &mut DiagnosticSpanList) {
        if self.emit_diag == Flag::Raised {
            out.0.push(CoreByteSpan {
                start: Offset::from(1_u32),
                end: Offset::from(5_u32),
            });
        }
    }
    fn has_token_kind(&self, _: KindBits) -> Flag {
        Flag::Lowered
    }
    fn flow_region(&self, _: Self::Node) -> Result<FlowRegion, WalkError> {
        Err(WalkError::Unsupported)
    }
}

pub(super) struct TestProvider {
    identity: &'static str,
    kind: &'static str,
}

pub(super) struct TestSession<'a, C>(&'a mut C);

impl<'a, C> From<(&'a TestProvider, TreeSessionContext<'a, C, ()>)> for TestSession<'a, C> {
    fn from((_, ctx): (&'a TestProvider, TreeSessionContext<'a, C, ()>)) -> Self {
        Self(ctx.consumer)
    }
}

impl<C: TreeConsumerServicePort> SyntaxTreeSessionServicePort for TestSession<'_, C> {
    fn open_tree(
        &mut self,
        _: NameText<'_>,
        source: ByteSlice<'_>,
    ) -> Result<SyntaxAcceptance, WalkError> {
        let raw: &[u8] = source.into();
        if raw == b"__fail__" {
            return Err(WalkError::Library);
        }
        if raw == b"__rej_diag__" {
            self.0.syntax_diagnostic(CoreByteSpan {
                start: Offset::from(0_u32),
                end: Offset::from(4_u32),
            });
            return Ok(SyntaxAcceptance::Rejected);
        }
        if raw.is_empty() {
            return Ok(SyntaxAcceptance::Rejected);
        }
        let emit_diag = if raw == b"__diag__" {
            Flag::Raised
        } else {
            Flag::Lowered
        };
        let tree = TestTree {
            len: u32::try_from(raw.len()).unwrap_or(u32::MAX),
            emit_diag,
        };
        C::Walk::from((&mut *self.0, &tree)).run()?;
        Ok(SyntaxAcceptance::Accepted)
    }
}

impl SyntaxTreeProviderServicePort for TestProvider {
    type Storage = ();
    type Session<'a, C: TreeConsumerServicePort + 'a>
        = TestSession<'a, C>
    where
        Self: 'a;

    fn storage(&self) -> Self::Storage {}

    fn grammar(&self) -> WalkVocabulary {
        WalkVocabulary {
            grammar: Vec::new(),
            roots: vec![NameText(self.kind)],
            node_kinds: Count(1_usize),
            kinds: WalkKinds(vec![NameText(self.kind)]),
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
        ProviderIdentity(Box::from(self.identity))
    }
}

static ALPHA_PROVIDER: TestProvider = TestProvider {
    identity: "alpha:v1",
    kind: "item",
};

static BETA_PROVIDER: TestProvider = TestProvider {
    identity: "beta:v1",
    kind: "entry",
};

static GAMMA_PROVIDER: TestProvider = TestProvider {
    identity: "gamma:v1",
    kind: "record",
};

pub(super) fn stub_provider() -> &'static TestProvider {
    &ALPHA_PROVIDER
}

struct EmptyPackWorkers;
impl LanguageWorkersServicePort for EmptyPackWorkers {
    fn eval_language(&mut self, _: LanguageEvalInput<'_>) -> Result<LanguageEvalOutput, WalkError> {
        Err(WalkError::Library)
    }
}

struct EmptyPackLanguagesService;
impl LanguageSetServicePort for EmptyPackLanguagesService {
    fn collect_specs(&self) -> LanguageSpecs {
        LanguageSpecs(vec![LanguageSpec {
            name: LanguageName::from("alpha"),
            provider_identity: ALPHA_PROVIDER.provider_identity(),
            vocab: ALPHA_PROVIDER.grammar(),
            capabilities: ALPHA_PROVIDER.capabilities(),
        }])
    }

    fn open_primary(&self) -> Result<impl DirectMatchServicePort + use<>, WalkError> {
        let eval = || {
            ryo_operators::direct_match::concepts::evaluator::factory::new(
                ryo_operators::direct_match::concepts::flow_reachability::factory::new(Off),
                Off,
            )
        };
        let pass = ryo_operators::walk_runner::concepts::walk_pass::factory::new(
            ryo_operators::direct_match::concepts::screener::factory::new(eval(), Off),
            ryo_operators::direct_match::concepts::token_roots::factory::new(Off),
            Off,
        );
        let runner = ryo_operators::walk_runner::factory::new(
            pass,
            ryo_operators::direct_match::concepts::matcher::factory::new(Off),
            ryo_operators::direct_match::concepts::decision_dag::factory::new(Off),
            eval(),
            Off,
        );
        Ok(ryo_operators::factory::new(&ALPHA_PROVIDER, runner, Off))
    }

    fn open_workers(&self) -> impl LanguageWorkersServicePort + use<> {
        EmptyPackWorkers
    }
}

pub(super) fn compile_empty_pack() -> CompiledPack {
    let wf = ryo_engine::factory::new(
        RuntimeSettings {
            workers: CoreExecutionWorkers::Single,
            cache: CoreBatchCache::Off,
            screening: CoreScreeningPolicy::Screened,
        },
        EmptyPackLanguagesService,
        BatchTransportService,
        Off,
    );
    wf.compile(CompilePackRequest::FromPlans {
        plans: Vec::new(),
        rule_names: Vec::new(),
        settings: Vec::new(),
    })
    .expect("compile empty pack")
}

fn default_settings() -> Settings {
    Settings {
        workers: Workers(NonZeroUsize::MIN),
        cache: Cache::Off,
    }
}

macro_rules! expect_stats {
    ($eval:expr, $rep:expr, $rules:expr, $nodes:expr, $disp:expr) => {{
        expect_stats!(
            $eval,
            $rep,
            Vec::<&str>::new(),
            CacheOutcome::Disabled,
            $rules,
            0_usize,
            0_usize
        )
    }};
    ($eval:expr, $rep:expr, $unreadable:expr, $cache:expr, $rules:expr, $nodes:expr, $disp:expr) => {{
        let evaluated_files: Vec<FilePath> = $eval.into_iter().map(FilePath::from).collect();
        let replayed_files: Vec<FilePath> = $rep.into_iter().map(FilePath::from).collect();
        let unreadable_files: Vec<FilePath> = $unreadable.into_iter().map(FilePath::from).collect();
        Stats {
            files_evaluated: FileCount(evaluated_files.len()),
            files_replayed: FileCount(replayed_files.len()),
            evaluated_files,
            replayed_files,
            unreadable_files,
            cache: $cache,
            rules_compiled: RuleCount($rules),
            #[cfg(feature = "instrumentation")]
            nodes_visited: NodeCount($nodes),
            #[cfg(feature = "instrumentation")]
            anchor_dispatches: DispatchCount($disp),
        }
    }};
}

enum CaseInput {
    SingleMemory {
        rules: Vec<Rule>,
        files: Files,
        settings: Settings,
    },
    SingleDisk {
        rules: Vec<Rule>,
    },
    MultiLang {
        rules: Vec<Rule>,
        files: Files,
    },
    DuplicateLang,
    CacheBlocked,
    WithFieldEmitKinds,
    WithFieldParityAndWitnessCardinality,
    UnlessAllArms,
    UnlessLineBoundsAndMixedLang,
    BoundBranchPreboundAndTwin,
    DeepExprSmallStack,
    DiskSymlinkEscape,
    WarmCacheStats,
    FileMetaAndDiskOverrides,
    EmitSpanNestedAndReversedBounds,
    ExprOnlyRootField,
    DefaultLangExclusionOrderIndependent,
    DuplicateDiskFilesWithOverride,
    StreamParityAndAbort,
    OwnedProgramAndArcLanguages,
    #[cfg(feature = "instrumentation")]
    InstrumentedRecording,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
struct PairNode(usize);

struct PairTree {
    root_end: u32,
    lhs_span: CoreByteSpan,
    rhs_span: CoreByteSpan,
}

struct PairWalk<'a, V>(&'a PairTree, &'a mut V);

impl<'a, V> From<(&'a PairTree, &'a mut V)> for PairWalk<'a, V> {
    fn from((tree, visitor): (&'a PairTree, &'a mut V)) -> Self {
        Self(tree, visitor)
    }
}

impl<V: PreorderVisitorServicePort<PairNode>> PreorderWalkServicePort for PairWalk<'_, V> {
    fn run(self) -> Result<(), WalkError> {
        let root = PairNode(0_usize);
        let root_facts = self.0.node(root);
        let interest = self.1.interest(root_facts.kind);
        if matches!(interest, NodeInterest::SkipSubtree) {
            return Ok(());
        }
        let entered = if matches!(interest, NodeInterest::Visit) {
            let decision = self.1.enter(root, root_facts)?;
            let _ = decision;
            true
        } else {
            false
        };
        for child in [PairNode(1_usize), PairNode(2_usize)] {
            let cf = self.0.node(child);
            if matches!(self.1.interest(cf.kind), NodeInterest::Visit) {
                self.1.visit_leaf(child, cf)?;
            }
        }
        if entered {
            self.1.leave(root);
        }
        Ok(())
    }
}

impl SyntaxTreeServicePort for PairTree {
    type Node = PairNode;
    type Preorder<'a, V: PreorderVisitorServicePort<Self::Node> + 'a>
        = PairWalk<'a, V>
    where
        Self: 'a;

    fn root(&self) -> Self::Node {
        PairNode(0_usize)
    }
    fn is_leaf(&self, node: Self::Node) -> Flag {
        if node.0 == 0_usize {
            Flag::Lowered
        } else {
            Flag::Raised
        }
    }
    fn sibling_edges(&self, _: Self::Node) -> SiblingEdges {
        SiblingEdges::Both
    }
    fn field_child(&self, node: Self::Node, field: FieldCode) -> FieldChild<Self::Node> {
        if node.0 != 0_usize {
            return FieldChild::Absent;
        }
        match u16::from(field) {
            1_u16 => FieldChild::Single(PairNode(1_usize)),
            2_u16 => FieldChild::Single(PairNode(2_usize)),
            _ => FieldChild::Absent,
        }
    }
    fn node(&self, node: Self::Node) -> NodeFacts {
        match node.0 {
            1_usize => NodeFacts {
                kind: KindBits::from(1_u16),
                field: FieldCode::from(1_u16),
                tag: OperatorTag::Absent,
                span: self.lhs_span,
            },
            2_usize => NodeFacts {
                kind: KindBits::from(1_u16),
                field: FieldCode::from(2_u16),
                tag: OperatorTag::Absent,
                span: self.rhs_span,
            },
            _ => NodeFacts {
                kind: KindBits::from(0_u16),
                field: FieldCode::from(0_u16),
                tag: OperatorTag::Absent,
                span: CoreByteSpan {
                    start: Offset::from(0_u32),
                    end: Offset::from(self.root_end),
                },
            },
        }
    }
    fn operator(&self, _: Self::Node) -> NodeOperator {
        NodeOperator::Absent
    }
    fn children(&self, node: Self::Node, out: &mut NodeList<Self::Node>) {
        if node.0 == 0_usize {
            out.0.push(PairNode(1_usize));
            out.0.push(PairNode(2_usize));
        }
    }
    fn field_children(&self, node: Self::Node, field: FieldCode, out: &mut NodeList<Self::Node>) {
        if let FieldChild::Single(child) = self.field_child(node, field) {
            out.0.push(child);
        }
    }
    fn tokens(&self, _: Self::Node, _: TokenSelection, _: &mut SyntaxTokenList) {}
    fn fact(&self, _: Self::Node, _: SyntaxProperty) -> Result<SyntaxValue, WalkError> {
        Err(WalkError::Unsupported)
    }
    fn fact_bytes(
        &self,
        _: Self::Node,
        _: SyntaxProperty,
    ) -> Result<SyntaxFactBytes<'_>, WalkError> {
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
        _: Self::Node,
        _: CoreByteSpan,
        _: TokenSelection,
        _: &mut SyntaxTokenList,
    ) {
    }
    fn file_tokens(&self, _: TokenSelection, _: &mut SyntaxTokenList) {}
    fn absent_node_mask(&self) -> AbsentNodeMask {
        AbsentNodeMask::Unsupported
    }
    fn token_kind_masks(&self) -> TokenKindMasks {
        TokenKindMasks::UNSUPPORTED
    }
    fn semantic_edge(&self, _: Self::Node, _: SemanticEdge) -> NodeLookup<Self::Node> {
        NodeLookup::Absent
    }
    fn semantic_edge_with_ancestors(
        &self,
        _: Self::Node,
        _: SemanticEdge,
        _: &mut NodeList<Self::Node>,
    ) -> NodeLookup<Self::Node> {
        NodeLookup::Absent
    }
    fn has_semantic_edge(&self, _: Self::Node, _: SemanticEdge) -> Flag {
        Flag::Lowered
    }
    fn scoped_directives(&self, _: &mut ScopedDirectiveList) {}
    fn semantic_summary(&self) -> FileSemanticSummary {
        FileSemanticSummary::Unsupported
    }
    fn binding_nodes(&self, _: BindingNodeFilter, _: &mut NodeList<Self::Node>) {}
    fn token_fact(
        &self,
        _: Self::Node,
        _: SyntaxToken,
        _: SyntaxProperty,
    ) -> Result<SyntaxValue, WalkError> {
        Err(WalkError::Unsupported)
    }
    fn semantic_diagnostics(&self, _: &mut DiagnosticSpanList) {}
    fn has_token_kind(&self, _: KindBits) -> Flag {
        Flag::Lowered
    }
    fn flow_region(&self, _: Self::Node) -> Result<FlowRegion, WalkError> {
        Err(WalkError::Unsupported)
    }
}

struct PairProvider;
struct PairSession<'a, C>(&'a mut C);

impl<'a, C> From<(&'a PairProvider, TreeSessionContext<'a, C, ()>)> for PairSession<'a, C> {
    fn from((_, ctx): (&'a PairProvider, TreeSessionContext<'a, C, ()>)) -> Self {
        Self(ctx.consumer)
    }
}

impl<C: TreeConsumerServicePort> SyntaxTreeSessionServicePort for PairSession<'_, C> {
    fn open_tree(
        &mut self,
        _: NameText<'_>,
        source: ByteSlice<'_>,
    ) -> Result<SyntaxAcceptance, WalkError> {
        let raw: &[u8] = source.into();
        let line_end = raw.iter().position(|&b| b == b'\n').unwrap_or(raw.len());
        let split = raw[..line_end]
            .iter()
            .position(|&b| b == b' ')
            .unwrap_or(line_end);
        let root_end = u32::try_from(raw.len()).unwrap_or(u32::MAX);
        let lhs_end = u32::try_from(split).unwrap_or(u32::MAX);
        let rhs_start = u32::try_from((split + 1_usize).min(line_end)).unwrap_or(u32::MAX);
        let rhs_end = u32::try_from(line_end).unwrap_or(u32::MAX);
        let tree = PairTree {
            root_end,
            lhs_span: CoreByteSpan {
                start: Offset::from(0_u32),
                end: Offset::from(lhs_end),
            },
            rhs_span: CoreByteSpan {
                start: Offset::from(rhs_start),
                end: Offset::from(rhs_end),
            },
        };
        C::Walk::from((&mut *self.0, &tree)).run()?;
        Ok(SyntaxAcceptance::Accepted)
    }
}

impl SyntaxTreeProviderServicePort for PairProvider {
    type Storage = ();
    type Session<'a, C: TreeConsumerServicePort + 'a>
        = PairSession<'a, C>
    where
        Self: 'a;

    fn storage(&self) -> Self::Storage {}

    fn grammar(&self) -> WalkVocabulary {
        WalkVocabulary {
            grammar: Vec::new(),
            roots: vec![NameText("root")],
            node_kinds: Count(2_usize),
            kinds: WalkKinds(vec![NameText("root"), NameText("ident")]),
            fields: FieldNames(vec![NameText(""), NameText("lhs"), NameText("rhs")]),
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
        ProviderIdentity(Box::from("pair:v1"))
    }
}

static PAIR_PROVIDER: PairProvider = PairProvider;

fn run_with_field_emit_kinds_case() -> Result<Report, Error> {
    let client = crate::factory::new(default_settings(), &PAIR_PROVIDER);
    let files = Files::Memory(vec![SourceFile::from((
        "pair.txt",
        b"alpha beta\n".as_slice(),
    ))]);
    let make_var_sel = || {
        let BoundBranch { branch, var } =
            BoundBranch::bind_cursor(Branch::field("rhs", Selector::ast("ident")));
        Selector::ast("root").has(branch).emit(var)
    };
    let make_line_var_sel = || {
        let BoundBranch { branch, var } =
            BoundBranch::bind_cursor(Branch::field("rhs", Selector::ast("ident")));
        Selector::ast("root").has(branch).emit_line_var(var)
    };
    let make_first_var_sel = || {
        let BoundBranch { branch, var } =
            BoundBranch::bind_cursor(Branch::field("rhs", Selector::ast("ident")));
        Selector::ast("root").has(branch).emit_first_var(var)
    };
    let make_span_sel = || {
        let BoundBranch {
            branch: lhs_b,
            var: lhs,
        } = BoundBranch::bind_cursor(Branch::field("lhs", Selector::ast("ident")));
        let BoundBranch {
            branch: rhs_b,
            var: rhs,
        } = BoundBranch::bind_cursor(Branch::field("rhs", Selector::ast("ident")));
        Selector::ast("root").has(lhs_b).has(rhs_b).span(lhs, rhs)
    };
    let make_bounds_sel = || {
        let BoundBranch {
            branch: lhs_b,
            var: lhs,
        } = BoundBranch::bind_cursor(Branch::field("lhs", Selector::ast("ident")));
        let BoundBranch {
            branch: rhs_b,
            var: rhs,
        } = BoundBranch::bind_cursor(Branch::field("rhs", Selector::ast("ident")));
        Selector::ast("root").has(lhs_b).has(rhs_b).emit_range(
            rhs,
            SpanPoint::Start(lhs),
            SpanPoint::End(rhs),
        )
    };
    let make_keyed_sel = || {
        let BoundBranch {
            branch: lhs_b,
            var: lhs,
        } = BoundBranch::bind_cursor(Branch::field("lhs", Selector::ast("ident")));
        let BoundBranch {
            branch: rhs_b,
            var: rhs,
        } = BoundBranch::bind_cursor(Branch::field("rhs", Selector::ast("ident")));
        Selector::ast("root").has(lhs_b).has(rhs_b).keyed(rhs, lhs)
    };
    let cases: [(&str, Selector); 9] = [
        ("root", Selector::ast("root")),
        ("var", make_var_sel()),
        ("full_line", Selector::line().matches("alpha").emit_line()),
        ("line_var", make_line_var_sel()),
        ("first", Selector::ast("root").emit_first()),
        ("first_var", make_first_var_sel()),
        ("span", make_span_sel()),
        ("bounds", make_bounds_sel()),
        ("keyed", make_keyed_sel()),
    ];
    for (label, sel) in cases {
        let plain = client
            .compile(vec![Rule {
                id: RuleId::from("r"),
                query: Query::of(sel.clone()),
            }])?
            .query(files.clone())?;
        let with_fields = client
            .compile(vec![Rule {
                id: RuleId::from("r"),
                query: Query::of(sel.with_field("tag", Expr::text("ok"))),
            }])?
            .query(files.clone())?;
        assert!(!plain.results.is_empty(), "{label}: plain empty");
        let plain_spans: Vec<(FilePath, Span)> = plain
            .results
            .iter()
            .map(|r| (r.file.clone(), r.span))
            .collect();
        let field_spans: Vec<(FilePath, Span)> = with_fields
            .results
            .iter()
            .map(|r| (r.file.clone(), r.span))
            .collect();
        assert_eq!(field_spans, plain_spans, "{label}: span mismatch");
        assert_eq!(
            with_fields.results[0].fields,
            vec![Field {
                name: FieldName::from("tag"),
                value: FieldValue::Text(FieldText::from("ok")),
            }],
            "{label}: field mismatch"
        );
    }
    client
        .compile(vec![Rule {
            id: RuleId::from("child-var"),
            query: Query::of(make_var_sel()),
        }])?
        .query(files)
}

fn run_with_field_parity_and_witness_cardinality_case() -> Result<Report, Error> {
    let client = crate::factory::new(default_settings(), &PAIR_PROVIDER);
    let files = Files::Memory(vec![SourceFile::from((
        "pair.txt",
        b"alpha beta\n".as_slice(),
    ))]);

    // 1A: Contents & GlobOnly preserve Span::Range identically with or without with_field.
    let contents_sel = Selector::contents().text("alpha beta\n");
    let glob_sel = Selector::glob("*.txt").into_selector();
    for (label, sel) in [("contents", contents_sel), ("glob", glob_sel)] {
        let plain = client
            .compile(vec![Rule {
                id: RuleId::from("r"),
                query: Query::of(sel.clone()),
            }])?
            .query(files.clone())?;
        let projected = client
            .compile(vec![Rule {
                id: RuleId::from("r"),
                query: Query::of(sel.with_field("tag", Expr::text("ok"))),
            }])?
            .query(files.clone())?;
        let plain_spans: Vec<(FilePath, Span)> = plain
            .results
            .iter()
            .map(|r| (r.file.clone(), r.span))
            .collect();
        let proj_spans: Vec<(FilePath, Span)> = projected
            .results
            .iter()
            .map(|r| (r.file.clone(), r.span))
            .collect();
        assert_eq!(
            plain_spans,
            vec![(
                FilePath::from("pair.txt"),
                Span::Range(ByteSpan {
                    start: ByteOffset(0_u32),
                    end: ByteOffset(11_u32),
                }),
            )],
            "{label}: plain must emit Span::Range"
        );
        assert_eq!(
            proj_spans, plain_spans,
            "{label}: with_field must preserve exact Span::Range"
        );
    }

    // 1B (i): Cardinality-2 keyed witnesses sharing identical emitted span [0..11).
    let make_keyed_two = || {
        let BoundSelector {
            selector: root_sel,
            var: root_var,
        } = BoundSelector::bind_root(Selector::ast("root"));
        let BoundBranch {
            branch: child_br,
            var: child_var,
        } = BoundBranch::bind_cursor(Branch::child(Selector::ast("ident")));
        root_sel.has(child_br).keyed(root_var, child_var)
    };
    let keyed_plain = client
        .compile(vec![Rule {
            id: RuleId::from("k"),
            query: Query::of(make_keyed_two()),
        }])?
        .query(files.clone())?;
    let keyed_field = client
        .compile(vec![Rule {
            id: RuleId::from("k"),
            query: Query::of(make_keyed_two().with_field("tag", Expr::text("ok"))),
        }])?
        .query(files.clone())?;
    assert_eq!(
        keyed_plain.results.len(),
        2_usize,
        "plain keyed cardinality 2"
    );
    assert_eq!(
        keyed_field.results.len(),
        2_usize,
        "with_field keyed cardinality must preserve both distinct witnesses"
    );
    assert_eq!(
        keyed_field.results[0].fields,
        vec![Field {
            name: FieldName::from("tag"),
            value: FieldValue::Text(FieldText::from("ok")),
        }]
    );

    // 1B (ii): Cardinality-2 same-line multi-node emit_line witnesses sharing line span [0..10).
    let line_sel = Selector::ast("ident").emit_line();
    let line_plain = client
        .compile(vec![Rule {
            id: RuleId::from("l"),
            query: Query::of(line_sel.clone()),
        }])?
        .query(files.clone())?;
    let line_field = client
        .compile(vec![Rule {
            id: RuleId::from("l"),
            query: Query::of(line_sel.with_field("tag", Expr::text("ok"))),
        }])?
        .query(files.clone())?;
    assert_eq!(
        line_plain.results.len(),
        2_usize,
        "plain emit_line cardinality 2"
    );
    assert_eq!(
        line_field.results.len(),
        2_usize,
        "with_field emit_line cardinality must preserve both distinct same-line witnesses"
    );

    // 1B (iii): Keyed unless exclusion removing only 1 of 2 witnesses sharing root span.
    let make_keyed_excl = || {
        let BoundSelector {
            selector: root_sel,
            var: root_var,
        } = BoundSelector::bind_root(Selector::ast("root"));
        let BoundBranch {
            branch: child_br,
            var: child_var,
        } = BoundBranch::bind_cursor(Branch::child(Selector::ast("ident").text("alpha")));
        root_sel.has(child_br).keyed(root_var, child_var)
    };
    let excl_plain = client
        .compile(vec![Rule {
            id: RuleId::from("ke"),
            query: Query::of(make_keyed_two()).unless(make_keyed_excl()),
        }])?
        .query(files.clone())?;
    let excl_field = client
        .compile(vec![Rule {
            id: RuleId::from("ke"),
            query: Query::of(make_keyed_two().with_field("tag", Expr::text("ok")))
                .unless(make_keyed_excl()),
        }])?
        .query(files)?;
    assert_eq!(
        excl_plain.results.len(),
        1_usize,
        "plain keyed unless must keep the non-excluded witness"
    );
    assert_eq!(
        excl_field.results.len(),
        1_usize,
        "with_field keyed unless must subtract only the matching witness identity"
    );
    Ok(excl_field)
}

fn run_unless_all_arms_case() -> Result<Report, Error> {
    let client = crate::factory::new(default_settings(), &PAIR_PROVIDER);
    let files = Files::Memory(vec![
        SourceFile::from(("keep.txt", b"keep target\n".as_slice())),
        SourceFile::from(("skip.txt", b"skip target\n".as_slice())),
    ]);
    let excl = Selector::ast("root").field("lhs").text("skip");
    let plain_q = Query::of(Selector::ast("root").field("lhs")).unless(excl.clone());
    let field_q = Query::of(
        Selector::ast("root")
            .field("lhs")
            .with_field("k", Expr::text("v")),
    )
    .unless(excl.clone());
    let cross_q = Query::of(CrossSelector::matching(
        Selector::ast("root").field("lhs"),
        Selector::ast("root").field("lhs"),
        MatchKey::same_prop(Property::Text),
    ))
    .unless(excl);
    let mut last = Report {
        results: Vec::new(),
        rejected_files: Vec::new(),
        diagnostics: Vec::new(),
        stats: expect_stats!(
            Vec::<&str>::new(),
            Vec::<&str>::new(),
            0_usize,
            0_usize,
            0_usize
        ),
    };
    for (name, query) in [("plain", plain_q), ("field", field_q), ("cross", cross_q)] {
        let rep = client
            .compile(vec![Rule {
                id: RuleId::from(name),
                query,
            }])?
            .query(files.clone())?;
        let hit_files: Vec<FilePath> = rep.results.iter().map(|r| r.file.clone()).collect();
        assert_eq!(hit_files, vec![FilePath::from("keep.txt")], "{name}");
        last = rep;
    }
    Ok(last)
}

fn run_unless_line_bounds_and_mixed_lang_case() -> Result<Report, Error> {
    let pair_client = crate::factory::new(default_settings(), &PAIR_PROVIDER);
    let pair_files = Files::Memory(vec![SourceFile::from((
        "pair.txt",
        b"alpha beta\n".as_slice(),
    ))]);

    // 2A (i): emit_line self-exclusion yields 0 results (both plain and with_field).
    let line_sel = Selector::ast("ident").text("alpha").emit_line();
    let plain_line = pair_client
        .compile(vec![Rule {
            id: RuleId::from("line-self"),
            query: Query::of(line_sel.clone()).unless(line_sel.clone()),
        }])?
        .query(pair_files.clone())?;
    assert!(
        plain_line.results.is_empty(),
        "ordinary emit_line self-exclusion must produce 0 results, got {:?}",
        plain_line.results
    );
    let field_line = pair_client
        .compile(vec![Rule {
            id: RuleId::from("line-self-f"),
            query: Query::of(line_sel.clone().with_field("k", Expr::text("v"))).unless(line_sel),
        }])?
        .query(pair_files.clone())?;
    assert!(
        field_line.results.is_empty(),
        "with_field emit_line self-exclusion must produce 0 results"
    );

    // 2A (ii): emit_line_range bounds self-exclusion yields 0 results.
    let make_bounded = || {
        let BoundSelector { selector, var } =
            BoundSelector::bind_root(Selector::ast("ident").text("alpha"));
        selector.emit_line_range(var, var, var)
    };
    let bounded_self = pair_client
        .compile(vec![Rule {
            id: RuleId::from("bounds-self"),
            query: Query::of(make_bounded()).unless(make_bounded()),
        }])?
        .query(pair_files.clone())?;
    assert!(
        bounded_self.results.is_empty(),
        "ordinary emit_line_range self-exclusion must produce 0 results"
    );

    // 2A (iii): emit_range(rhs, Start(lhs), End(rhs)) where primary != start_cap self-excludes
    // identically in BOTH plain and with_field modes (witness identity parity).
    let make_bounds_sel = || {
        let BoundBranch {
            branch: lhs_b,
            var: lhs,
        } = BoundBranch::bind_cursor(Branch::field("lhs", Selector::ast("ident")));
        let BoundBranch {
            branch: rhs_b,
            var: rhs,
        } = BoundBranch::bind_cursor(Branch::field("rhs", Selector::ast("ident")));
        Selector::ast("root").has(lhs_b).has(rhs_b).emit_range(
            rhs,
            SpanPoint::Start(lhs),
            SpanPoint::End(rhs),
        )
    };
    let bounds_plain_self = pair_client
        .compile(vec![Rule {
            id: RuleId::from("bounds-witness-plain"),
            query: Query::of(make_bounds_sel()).unless(make_bounds_sel()),
        }])?
        .query(pair_files.clone())?;
    assert!(
        bounds_plain_self.results.is_empty(),
        "plain emit_range(rhs, Start(lhs), End(rhs)) self-exclusion must produce 0 results"
    );
    let bounds_field_self = pair_client
        .compile(vec![Rule {
            id: RuleId::from("bounds-witness-field"),
            query: Query::of(make_bounds_sel().with_field("k", Expr::text("v")))
                .unless(make_bounds_sel()),
        }])?
        .query(pair_files)?;
    assert!(
        bounds_field_self.results.is_empty(),
        "with_field emit_range(rhs, Start(lhs), End(rhs)) self-exclusion must produce 0 results"
    );

    // 2B: Mixed-language query with ordinary alpha arm + projected beta arm + beta exclusion,
    // plus non-overlapping registered exclusion (Case A) and unregistered exclusion (Case B).
    let dual_client = crate::factory::new(
        default_settings(),
        crate::languages![&ALPHA_PROVIDER, &BETA_PROVIDER],
    );
    let non_overlapping_plain = dual_client
        .compile(vec![Rule {
            id: RuleId::from("alpha-unless-beta"),
            query: Query::of(Selector::lang("alpha").ast("item"))
                .unless(Selector::lang("beta").ast("entry")),
        }])?
        .query(Files::Memory(vec![SourceFile::from((
            "both.txt",
            b"body".as_slice(),
        ))]))?;
    assert_eq!(
        non_overlapping_plain.results.len(),
        1_usize,
        "registered cross-language exclusion must not fail with MissingEmitArm"
    );
    match dual_client.compile(vec![Rule {
        id: RuleId::from("alpha-proj-unless-missing"),
        query: Query::of(
            Selector::lang("alpha")
                .ast("item")
                .with_field("k", Expr::text("v")),
        )
        .unless(Selector::lang("missing").ast("entry")),
    }]) {
        Err(Error::Compile(detail)) => assert!(
            detail.0.contains("missing"),
            "expected UnknownLanguage error mentioning 'missing', got: {}",
            detail.0
        ),
        Err(other) => panic!("expected Compile error for unregistered exclusion, got {other:?}"),
        Ok(program) => {
            drop(program);
            panic!("unregistered exclusion language on projected arm must fail loudly");
        }
    }
    let mixed = Query::all([
        Arm::from(Selector::lang("alpha").ast("item")),
        Arm::from(
            Selector::lang("beta")
                .ast("entry")
                .with_field("k", Expr::text("v")),
        ),
    ])
    .unless(Selector::lang("beta").ast("entry"));
    dual_client
        .compile(vec![Rule {
            id: RuleId::from("mixed-unless"),
            query: mixed,
        }])?
        .query(Files::Memory(vec![SourceFile::from((
            "both.txt",
            b"body".as_slice(),
        ))]))
}

fn run_bound_branch_prebound_and_twin_case() -> Result<Report, Error> {
    let client = crate::factory::new(default_settings(), &PAIR_PROVIDER);
    let files = Files::Memory(vec![SourceFile::from((
        "pair.txt",
        b"alpha beta\n".as_slice(),
    ))]);

    // 3A: Pre-bound parent + pre-bound child wrapped in BoundBranch::bind_root emits CHILD span.
    let BoundSelector {
        selector: parent_sel,
        ..
    } = BoundSelector::bind_root(Selector::ast("root"));
    let BoundSelector {
        selector: child_sel,
        ..
    } = BoundSelector::bind_root(Selector::ast("ident").text("beta"));
    let BoundBranch {
        branch: child_br,
        var: child_var,
    } = BoundBranch::bind_root(Branch::child(child_sel));
    let prebound_rep = client
        .compile(vec![Rule {
            id: RuleId::from("prebound"),
            query: Query::of(parent_sel.has(child_br).emit(child_var)),
        }])?
        .query(files.clone())?;
    assert_eq!(
        prebound_rep.results,
        vec![QueryResult {
            rule: RuleId::from("prebound"),
            file: FilePath::from("pair.txt"),
            span: Span::Range(ByteSpan {
                start: ByteOffset(6_u32),
                end: ByteOffset(10_u32),
            }),
            fields: Vec::new(),
        }],
        "pre-bound child wrapped in BoundBranch::bind_root must emit child span [6..10)"
    );

    // 3B: Two identical unbound BoundBranch::bind_cursor handles grafted onto one parent.
    let BoundBranch {
        branch: br_a,
        var: var_a,
    } = BoundBranch::bind_cursor(Branch::child(Selector::ast("ident")).first());
    let BoundBranch {
        branch: br_b,
        var: var_b,
    } = BoundBranch::bind_cursor(Branch::child(Selector::ast("ident")).first());
    client
        .compile(vec![Rule {
            id: RuleId::from("twin"),
            query: Query::of(
                Selector::ast("root")
                    .has(br_a.text("alpha"))
                    .has(br_b.text("beta"))
                    .check(Expr::prop(var_a, Property::Text).ne(Expr::prop(var_b, Property::Text)))
                    .emit(var_b),
            ),
        }])?
        .query(files)
}

fn run_deep_expr_small_stack_case() -> Result<Report, Error> {
    let handle = Builder::new()
        .stack_size(512_usize * 1024_usize)
        .spawn(|| {
            let mut expr = Expr::text("x");
            for _ in 0_usize..500_usize {
                expr = expr.lower();
            }
            let client = crate::factory::new(default_settings(), &PAIR_PROVIDER);
            let program = client.compile(vec![Rule {
                id: RuleId::from("deep-expr"),
                query: Query::of(Selector::ast("root").with_field("deep", expr)),
            }])?;
            program.query(Files::Memory(vec![SourceFile::from((
                "a.txt",
                b"alpha beta\n".as_slice(),
            ))]))
        })
        .expect("spawn 512 KiB thread");
    handle.join().expect("512 KiB thread panicked")
}

fn run_disk_symlink_escape_case() -> Result<Report, Error> {
    let client = crate::factory::new(default_settings(), &PAIR_PROVIDER);
    let unreadable_prog = client.compile(vec![Rule {
        id: RuleId::from("unreadable"),
        query: Query::of(Selector::contents().forbid_readable()),
    }])?;
    let root_dir = tempfile::tempdir().expect("root tempdir");
    let missing_report = unreadable_prog.query(Files::Disk {
        root: root_dir.path().to_path_buf(),
        files: vec![DiskFile::from("missing.txt")],
        overrides: Vec::new(),
    })?;
    assert_eq!(
        missing_report.stats.unreadable_files,
        vec![FilePath::from("missing.txt")]
    );
    assert_eq!(missing_report.results.len(), 1_usize);
    assert_eq!(
        missing_report.results[0].file,
        FilePath::from("missing.txt")
    );

    let program = client.compile(vec![Rule {
        id: RuleId::from("r"),
        query: Query::of(Selector::ast("root")),
    }])?;
    let outside_dir = tempfile::tempdir().expect("outside tempdir");
    let secret = outside_dir.path().join("secret.txt");
    fs::write(&secret, b"top secret\n").expect("write outside secret");
    #[cfg(unix)]
    {
        let link = root_dir.path().join("escape_link.txt");
        unix_fs::symlink(&secret, &link).expect("create symlink");
        return program.query(Files::Disk {
            root: root_dir.path().to_path_buf(),
            files: vec![DiskFile::from("escape_link.txt")],
            overrides: Vec::new(),
        });
    }
    #[cfg(not(unix))]
    Err(Error::Io)
}

fn run_warm_cache_stats_case() -> Result<Report, Error> {
    let cache_dir = tempfile::tempdir().expect("cache tempdir");
    let client = crate::factory::new(
        Settings {
            workers: Workers(NonZeroUsize::MIN),
            cache: Cache::Directory(cache_dir.path().to_path_buf()),
        },
        &PAIR_PROVIDER,
    );
    let program = client.compile(vec![Rule {
        id: RuleId::from("r"),
        query: Query::of(Selector::ast("root")),
    }])?;
    let initial = Files::Memory(vec![
        SourceFile::from(("a.txt", b"alpha beta\n".as_slice())),
        SourceFile::from(("b.txt", b"gamma delta\n".as_slice())),
    ]);
    let cold = program.query(initial)?;
    assert_eq!(cold.stats.files_evaluated, FileCount(2_usize));
    assert_eq!(cold.stats.files_replayed, FileCount(0_usize));
    assert_eq!(cold.stats.cache, CacheOutcome::Created);
    assert_eq!(
        cold.stats.evaluated_files,
        vec![FilePath::from("a.txt"), FilePath::from("b.txt")]
    );
    assert!(cold.stats.replayed_files.is_empty());
    assert_eq!(cold.stats.rules_compiled, RuleCount(1_usize));
    #[cfg(feature = "instrumentation")]
    {
        assert_eq!(cold.stats.nodes_visited, NodeCount(0_usize));
        assert_eq!(cold.stats.anchor_dispatches, DispatchCount(0_usize));
    }

    // Incremental edit of b.txt while a.txt is unchanged -> evaluated=[b.txt], replayed=[a.txt].
    let edit_b = Files::Memory(vec![
        SourceFile::from(("a.txt", b"alpha beta\n".as_slice())),
        SourceFile::from(("b.txt", b"edited zeta\n".as_slice())),
    ]);
    let inc_b = program.query(edit_b)?;
    assert_eq!(inc_b.stats.cache, CacheOutcome::Loaded);
    assert_eq!(inc_b.stats.evaluated_files, vec![FilePath::from("b.txt")]);
    assert_eq!(inc_b.stats.replayed_files, vec![FilePath::from("a.txt")]);

    // Incremental edit of a.txt while b.txt stays at edited content -> evaluated=[a.txt], replayed=[b.txt].
    let edit_a = Files::Memory(vec![
        SourceFile::from(("a.txt", b"changed one\n".as_slice())),
        SourceFile::from(("b.txt", b"edited zeta\n".as_slice())),
    ]);
    let inc_a = program.query(edit_a)?;
    assert_eq!(inc_a.stats.evaluated_files, vec![FilePath::from("a.txt")]);
    assert_eq!(inc_a.stats.replayed_files, vec![FilePath::from("b.txt")]);

    // Full warm replay of edit_a -> evaluated=[], replayed=[a.txt, b.txt].
    program.query(Files::Memory(vec![
        SourceFile::from(("a.txt", b"changed one\n".as_slice())),
        SourceFile::from(("b.txt", b"edited zeta\n".as_slice())),
    ]))
}

fn run_file_meta_and_disk_overrides_case() -> Result<Report, Error> {
    // Part 1: Files::Memory preserves executable, unreadable, and module_path metadata.
    let mem_client = crate::factory::new(default_settings(), &PAIR_PROVIDER);
    let meta_rules = vec![
        Rule {
            id: RuleId::from("exec"),
            query: Query::of(Selector::glob("*").require_executable()),
        },
        Rule {
            id: RuleId::from("unreadable"),
            query: Query::of(Selector::glob("*").forbid_readable()),
        },
        Rule {
            id: RuleId::from("mod-pkg"),
            query: Query::of(Selector::glob("*").module_glob("pkg.*")),
        },
    ];
    let mem_prog = mem_client.compile(meta_rules.clone())?;
    let mem_rep = mem_prog.query(Files::Memory(vec![
        SourceFile {
            path: FilePath::from("run.sh"),
            bytes: FileBytes::from(b"alpha beta\n".as_slice()),
            meta: FileMeta::from(FileExecutable::Executable),
        },
        SourceFile {
            path: FilePath::from("secret.txt"),
            bytes: FileBytes::from(Vec::new()),
            meta: FileMeta::from(FileReadability::Unreadable),
        },
        SourceFile {
            path: FilePath::from("mod.txt"),
            bytes: FileBytes::from(b"alpha beta\n".as_slice()),
            meta: FileMeta::from(ModulePath::from("pkg.alpha")),
        },
    ]))?;
    let mem_hits: Vec<(&str, &str)> = mem_rep
        .results
        .iter()
        .map(|r| (r.rule.0.as_ref(), r.file.0.as_ref()))
        .collect();
    assert_eq!(
        mem_hits,
        vec![
            ("exec", "run.sh"),
            ("unreadable", "secret.txt"),
            ("mod-pkg", "mod.txt"),
        ],
        "Files::Memory must forward executable, readable, and module metadata into FileContext in publication order"
    );

    // Part 2: Files::Disk preserves OS executable/unreadable permissions, DiskFile.module,
    // and incremental overrides while replaying unchanged disk files from warm cache.
    let root_dir = tempfile::tempdir().expect("disk root tempdir");
    let cache_dir = tempfile::tempdir().expect("disk cache tempdir");
    let exec_path = root_dir.path().join("exec.sh");
    let edit_path = root_dir.path().join("edit.txt");
    fs::write(&exec_path, b"alpha beta\n").expect("write exec.sh");
    fs::write(&edit_path, b"alpha beta\n").expect("write edit.txt");
    #[cfg(unix)]
    fs::set_permissions(&exec_path, Permissions::from_mode(0o755_u32)).expect("chmod exec");

    let mut disk_files = vec![
        DiskFile::from("exec.sh"),
        DiskFile::from((FilePath::from("edit.txt"), ModulePath::from("pkg.sub"))),
    ];
    #[cfg(unix)]
    let no_read_path = root_dir.path().join("no_read.txt");
    #[cfg(unix)]
    let mut tested_unreadable = Flag::Lowered;
    #[cfg(unix)]
    {
        fs::write(&no_read_path, b"alpha beta\n").expect("write no_read.txt");
        fs::set_permissions(&no_read_path, Permissions::from_mode(0o000_u32)).expect("chmod 000");
        match File::open(&no_read_path) {
            Err(err) if err.kind() == ErrorKind::PermissionDenied => {
                tested_unreadable = Flag::Raised;
                disk_files.push(DiskFile::from("no_read.txt"));
            }
            Err(err) => panic!("unexpected open error: {err}"),
            Ok(opened) => {
                drop(opened);
                fs::set_permissions(&no_read_path, Permissions::from_mode(0o644_u32))
                    .expect("restore perms");
            }
        }
    }

    let disk_client = crate::factory::new(
        Settings {
            workers: Workers(NonZeroUsize::MIN),
            cache: Cache::Directory(cache_dir.path().to_path_buf()),
        },
        &PAIR_PROVIDER,
    );
    let disk_prog = disk_client.compile(meta_rules)?;
    let cold_disk = disk_prog.query(Files::Disk {
        root: root_dir.path().to_path_buf(),
        files: disk_files.clone(),
        overrides: Vec::new(),
    })?;
    let cold_hits: Vec<(&str, &str)> = cold_disk
        .results
        .iter()
        .map(|r| (r.rule.0.as_ref(), r.file.0.as_ref()))
        .collect();
    #[cfg(unix)]
    if tested_unreadable == Flag::Raised {
        assert_eq!(
            cold_hits,
            vec![
                ("exec", "exec.sh"),
                ("mod-pkg", "edit.txt"),
                ("unreadable", "no_read.txt"),
            ]
        );
    } else {
        assert_eq!(
            cold_hits,
            vec![("exec", "exec.sh"), ("mod-pkg", "edit.txt")]
        );
    }
    #[cfg(not(unix))]
    assert_eq!(cold_hits, vec![("mod-pkg", "edit.txt")]);

    // Incremental warm run with in-memory override on edit.txt: unchanged disk files replay from cache!
    let warm_override = disk_prog.query(Files::Disk {
        root: root_dir.path().to_path_buf(),
        files: disk_files,
        overrides: vec![SourceFile {
            path: FilePath::from("edit.txt"),
            bytes: FileBytes::from(b"gamma delta\n".as_slice()),
            meta: FileMeta::from(ModulePath::from("pkg.override")),
        }],
    })?;
    assert_eq!(
        warm_override.stats.evaluated_files,
        vec![FilePath::from("edit.txt")]
    );
    #[cfg(unix)]
    if tested_unreadable == Flag::Raised {
        assert_eq!(
            warm_override.stats.replayed_files,
            vec![FilePath::from("exec.sh"), FilePath::from("no_read.txt")]
        );
        fs::set_permissions(&no_read_path, Permissions::from_mode(0o644_u32))
            .expect("restore no_read perms for cleanup");
    }
    // Duplicate override paths in Files::Disk must fail loudly with DuplicateFilePath.
    assert_eq!(
        disk_prog.query(Files::Disk {
            root: root_dir.path().to_path_buf(),
            files: vec![DiskFile::from("edit.txt")],
            overrides: vec![
                SourceFile::from(("edit.txt", b"one\n".as_slice())),
                SourceFile::from(("edit.txt", b"two\n".as_slice())),
            ],
        }),
        Err(Error::DuplicateFilePath)
    );
    assert_eq!(
        mem_rep.stats.unreadable_files,
        vec![FilePath::from("secret.txt")]
    );
    Ok(mem_rep)
}

fn run_emit_span_nested_and_reversed_bounds_case() -> Result<Report, Error> {
    let client = crate::factory::new(default_settings(), &PAIR_PROVIDER);
    let root = NodeVar::of(1_usize);
    let lhs = NodeVar::of(2_usize);
    let rhs = NodeVar::of(3_usize);
    // Nested: root is [0, 10), lhs is [0, 5). emit_span(root, root, lhs) MUST emit [0, 5), NOT hull [0, 10)!
    let nested = Selector::ast("root")
        .bind(root)
        .has(Branch::field("lhs", Selector::ast("ident").bind(lhs)))
        .emit_span(root, root, lhs);
    // Reversed: rhs is [6, 10), lhs is [0, 5). start(rhs)=6 > end(lhs)=5 -> MUST emit 0 hits (NOT hull)!
    let reversed = Selector::ast("root")
        .bind(root)
        .has(Branch::field("lhs", Selector::ast("ident").bind(lhs)))
        .has(Branch::field("rhs", Selector::ast("ident").bind(rhs)))
        .emit_span(root, rhs, lhs);
    // ExcludeBounds: positive emits [0, 5); .unless with matching [0, 5) ExcludeBounds suppresses it.
    let excluded_pos = Selector::ast("root")
        .bind(root)
        .has(Branch::field("lhs", Selector::ast("ident").bind(lhs)))
        .emit_span(root, root, lhs);
    let excluded_neg = Selector::ast("root")
        .bind(root)
        .has(Branch::field("lhs", Selector::ast("ident").bind(lhs)))
        .emit_span(root, root, lhs);
    // Reversed ExcludeBounds does NOT suppress valid [0, 5) positive hit.
    let kept_pos = Selector::ast("root")
        .bind(root)
        .has(Branch::field("lhs", Selector::ast("ident").bind(lhs)))
        .emit_span(root, root, lhs);
    let rev_excl_neg = Selector::ast("root")
        .bind(root)
        .has(Branch::field("lhs", Selector::ast("ident").bind(lhs)))
        .has(Branch::field("rhs", Selector::ast("ident").bind(rhs)))
        .emit_span(root, rhs, lhs);

    let program = client.compile(vec![
        Rule {
            id: RuleId::from("nested"),
            query: Query::of(nested),
        },
        Rule {
            id: RuleId::from("reversed"),
            query: Query::of(reversed),
        },
        Rule {
            id: RuleId::from("excluded"),
            query: Query::of(excluded_pos).unless(excluded_neg),
        },
        Rule {
            id: RuleId::from("kept"),
            query: Query::of(kept_pos).unless(rev_excl_neg),
        },
    ])?;
    program.query(Files::Memory(vec![SourceFile::from((
        "pair.txt",
        b"alpha beta".as_slice(),
    ))]))
}

fn run_expr_only_root_field_case() -> Result<Report, Error> {
    let client = crate::factory::new(default_settings(), &PAIR_PROVIDER);
    let check_prog = client.compile(vec![
        Rule {
            id: RuleId::from("root-check-foldable"),
            query: Query::of(
                Selector::ast("ident")
                    .check(Expr::text_of(NodeVar::root()).eq(Expr::text("alpha"))),
            ),
        },
        Rule {
            id: RuleId::from("root-check-residual"),
            query: Query::of(
                Selector::ast("ident").check(
                    Expr::text_of(NodeVar::root())
                        .lower()
                        .eq(Expr::text("beta")),
                ),
            ),
        },
    ])?;
    let check_report = check_prog.query(Files::Memory(vec![SourceFile::from((
        "pair.txt",
        b"alpha beta".as_slice(),
    ))]))?;
    assert_eq!(check_report.results.len(), 2_usize);
    assert_eq!(
        check_report.results[0].rule,
        RuleId::from("root-check-foldable")
    );
    assert_eq!(
        check_report.results[0].span,
        Span::Range(ByteSpan {
            start: ByteOffset(0_u32),
            end: ByteOffset(5_u32),
        })
    );
    assert_eq!(
        check_report.results[1].rule,
        RuleId::from("root-check-residual")
    );
    assert_eq!(
        check_report.results[1].span,
        Span::Range(ByteSpan {
            start: ByteOffset(6_u32),
            end: ByteOffset(10_u32),
        })
    );

    let explicit = NodeVar::of(7_usize);
    let bound_span_prog = client.compile(vec![
        Rule {
            id: RuleId::from("bound-root-span-pos"),
            query: Query::of(Selector::ast("ident").bind(explicit).emit_span(
                explicit,
                NodeVar::root(),
                explicit,
            )),
        },
        Rule {
            id: RuleId::from("bound-root-span-excl"),
            query: Query::of(Selector::ast("ident")).unless(
                Selector::ast("ident")
                    .bind(explicit)
                    .text("alpha")
                    .emit_span(explicit, NodeVar::root(), explicit),
            ),
        },
        Rule {
            id: RuleId::from("bound-root-span-proj"),
            query: Query::of(
                Selector::ast("ident")
                    .bind(explicit)
                    .emit_span(explicit, NodeVar::root(), explicit)
                    .with_field("k", Expr::text_of(NodeVar::root())),
            ),
        },
    ])?;
    let bound_span_report = bound_span_prog.query(Files::Memory(vec![SourceFile::from((
        "pair.txt",
        b"alpha beta".as_slice(),
    ))]))?;
    assert_eq!(bound_span_report.results.len(), 5_usize);
    let excl_hits: Vec<&QueryResult> = bound_span_report
        .results
        .iter()
        .filter(|r| r.rule == RuleId::from("bound-root-span-excl"))
        .collect();
    assert_eq!(excl_hits.len(), 1_usize);
    assert_eq!(
        excl_hits[0].span,
        Span::Range(ByteSpan {
            start: ByteOffset(6_u32),
            end: ByteOffset(10_u32),
        })
    );

    let bad_child =
        Selector::ast("root").has(Branch::child(Selector::ast("ident").bind(NodeVar::root())));
    assert!(matches!(
        client.compile(vec![Rule {
            id: RuleId::from("bad-plain"),
            query: Query::of(bad_child.clone()),
        }]),
        Err(Error::Compile(_))
    ));
    assert!(matches!(
        client.compile(vec![Rule {
            id: RuleId::from("bad-proj"),
            query: Query::of(bad_child.with_field("k", Expr::text("v"))),
        }]),
        Err(Error::Compile(_))
    ));

    let program = client.compile(vec![Rule {
        id: RuleId::from("root-expr"),
        query: Query::of(Selector::ast("ident").with_field("text", Expr::text_of(NodeVar::root()))),
    }])?;
    program.query(Files::Memory(vec![SourceFile::from((
        "pair.txt",
        b"alpha beta".as_slice(),
    ))]))
}

fn run_default_lang_exclusion_order_independent_case() -> Result<Report, Error> {
    let rules = || {
        vec![
            Rule {
                id: RuleId::from("plain"),
                query: Query::of(Selector::lang("beta").contents()).unless(Selector::contents()),
            },
            Rule {
                id: RuleId::from("projected"),
                query: Query::of(
                    Selector::lang("beta")
                        .contents()
                        .with_field("k", Expr::text("v")),
                )
                .unless(Selector::contents()),
            },
            Rule {
                id: RuleId::from("reversed-plain"),
                query: Query::of(Selector::contents()).unless(Selector::lang("beta").contents()),
            },
            Rule {
                id: RuleId::from("reversed-projected"),
                query: Query::of(Selector::contents().with_field("k", Expr::text("v")))
                    .unless(Selector::lang("beta").contents()),
            },
        ]
    };
    let files = || Files::Memory(vec![SourceFile::from(("b.txt", b"hello".as_slice()))]);
    let ab = crate::factory::new(
        default_settings(),
        crate::languages![&ALPHA_PROVIDER, &BETA_PROVIDER],
    )
    .compile(rules())?
    .query(files())?;
    let ba = crate::factory::new(
        default_settings(),
        crate::languages![&BETA_PROVIDER, &ALPHA_PROVIDER],
    )
    .compile(rules())?
    .query(files())?;
    assert_eq!(
        ab, ba,
        "provider registration order must not change default-language exclusion in either orientation"
    );
    assert!(
        ab.results.is_empty(),
        "both default-exclude and reversed default-positive orientations must suppress matching contents"
    );

    // Partial exclusion: non-matching file survives while matching file is suppressed in BOTH orders and modes.
    let partial_rules = || {
        vec![
            Rule {
                id: RuleId::from("rev-partial-plain"),
                query: Query::of(Selector::contents())
                    .unless(Selector::lang("beta").contents().matches("skip_me")),
            },
            Rule {
                id: RuleId::from("rev-partial-proj"),
                query: Query::of(Selector::contents().with_field("k", Expr::text("v")))
                    .unless(Selector::lang("beta").contents().matches("skip_me")),
            },
        ]
    };
    let mixed_files = || {
        Files::Memory(vec![
            SourceFile::from(("keep.txt", b"keep_me".as_slice())),
            SourceFile::from(("drop.txt", b"skip_me".as_slice())),
        ])
    };
    let pab = crate::factory::new(
        default_settings(),
        crate::languages![&ALPHA_PROVIDER, &BETA_PROVIDER],
    )
    .compile(partial_rules())?
    .query(mixed_files())?;
    let pba = crate::factory::new(
        default_settings(),
        crate::languages![&BETA_PROVIDER, &ALPHA_PROVIDER],
    )
    .compile(partial_rules())?
    .query(mixed_files())?;
    assert_eq!(pab, pba);
    assert_eq!(pab.results.len(), 2_usize);
    assert!(
        pab.results
            .iter()
            .all(|r| r.file == FilePath::from("keep.txt"))
    );

    // Multi-named exclusions across 3 registered providers in BOTH registration orders, plain AND projected.
    let multi_excl_rules = || {
        vec![
            Rule {
                id: RuleId::from("multi-excl-plain"),
                query: Query::of(Selector::contents())
                    .unless(Selector::lang("alpha").contents().matches("one"))
                    .unless(Selector::lang("beta").contents().matches("two")),
            },
            Rule {
                id: RuleId::from("multi-excl-proj"),
                query: Query::of(Selector::contents().with_field("k", Expr::text("v")))
                    .unless(Selector::lang("alpha").contents().matches("one"))
                    .unless(Selector::lang("beta").contents().matches("two")),
            },
        ]
    };
    let tri_files = || {
        Files::Memory(vec![
            SourceFile::from(("a.txt", b"one".as_slice())),
            SourceFile::from(("b.txt", b"two".as_slice())),
            SourceFile::from(("c.txt", b"three".as_slice())),
        ])
    };
    let abg = crate::factory::new(
        default_settings(),
        crate::languages![&ALPHA_PROVIDER, &BETA_PROVIDER, &GAMMA_PROVIDER],
    )
    .compile(multi_excl_rules())?
    .query(tri_files())?;
    let gba = crate::factory::new(
        default_settings(),
        crate::languages![&GAMMA_PROVIDER, &BETA_PROVIDER, &ALPHA_PROVIDER],
    )
    .compile(multi_excl_rules())?
    .query(tri_files())?;
    assert_eq!(abg, gba);
    assert_eq!(abg.results.len(), 2_usize);
    assert!(
        abg.results
            .iter()
            .all(|r| r.file == FilePath::from("c.txt"))
    );

    // Mixed-stage alternatives for the same rule MUST deduplicate to exact 1 finding in BOTH query() and query_stream().
    let mixed_count_client = crate::factory::new(default_settings(), &ALPHA_PROVIDER);
    let mixed_count_prog = mixed_count_client.compile(vec![Rule {
        id: RuleId::from("mixed-count"),
        query: Query::all([
            Arm::from(Selector::contents()),
            Arm::from(CountSelector::count_by(
                Selector::contents(),
                PropRef::of(NodeVar::root(), Property::File),
                CountPred::gt(0_usize),
            )),
        ]),
    }])?;
    let single_file = || Files::Memory(vec![SourceFile::from(("only.txt", b"hello".as_slice()))]);
    let mixed_count_batch = mixed_count_prog.query(single_file())?;
    let (mixed_count_stream, _) = collect_stream(mixed_count_prog.query_stream(single_file())?)?;
    assert_eq!(mixed_count_batch.results.len(), 1_usize);
    assert_eq!(mixed_count_stream, mixed_count_batch.results);

    let mixed_lang_client = crate::factory::new(
        default_settings(),
        crate::languages![&ALPHA_PROVIDER, &BETA_PROVIDER, &GAMMA_PROVIDER],
    );
    let mixed_lang_prog = mixed_lang_client.compile(vec![Rule {
        id: RuleId::from("mixed-lang-multi-excl"),
        query: Query::all([
            Arm::from(Selector::contents()),
            Arm::from(Selector::lang("alpha").contents()),
        ])
        .unless(Selector::lang("alpha").contents().matches("one"))
        .unless(Selector::lang("beta").contents().matches("two")),
    }])?;
    let surviving_only = || Files::Memory(vec![SourceFile::from(("c.txt", b"three".as_slice()))]);
    let mixed_lang_batch = mixed_lang_prog.query(surviving_only())?;
    let (mixed_lang_stream, _) = collect_stream(mixed_lang_prog.query_stream(surviving_only())?)?;
    assert_eq!(mixed_lang_batch.results.len(), 1_usize);
    assert_eq!(mixed_lang_batch.results[0].file, FilePath::from("c.txt"));
    assert_eq!(mixed_lang_stream, mixed_lang_batch.results);

    // 200x identical positives + grouped arm with 200x identical exclusions collapses cleanly and runs fast.
    let dup_sel = Selector::contents();
    let make_200_query = |excl: Selector| {
        let mut arms: Vec<Arm> = (0_usize..200_usize)
            .map(|_| Arm::from(dup_sel.clone()))
            .collect();
        arms.push(Arm::from(CountSelector::count_by(
            dup_sel.clone(),
            PropRef::of(NodeVar::root(), Property::File),
            CountPred::gt(0_usize),
        )));
        let mut q = Query::all(arms);
        for _ in 0_usize..200_usize {
            q = q.unless(excl.clone());
        }
        q
    };
    let dedup_prog = mixed_count_client.compile(vec![
        Rule {
            id: RuleId::from("dedup-200-excluded"),
            query: make_200_query(Selector::contents()),
        },
        Rule {
            id: RuleId::from("dedup-200-surviving"),
            query: make_200_query(Selector::contents().matches("never_matches")),
        },
    ])?;
    let dedup_rep = dedup_prog.query(single_file())?;
    assert_eq!(dedup_rep.results.len(), 1_usize);
    assert_eq!(
        dedup_rep.results[0].rule,
        RuleId::from("dedup-200-surviving")
    );
    Ok(ab)
}

fn run_duplicate_disk_files_with_override_case() -> Result<Report, Error> {
    let root_dir = tempfile::tempdir().expect("dup disk root");
    fs::write(root_dir.path().join("dup.txt"), b"alpha beta\n").expect("write dup.txt");
    let client = crate::factory::new(default_settings(), &PAIR_PROVIDER);
    let program = client.compile(vec![Rule {
        id: RuleId::from("r"),
        query: Query::of(Selector::ast("root")),
    }])?;
    program.query(Files::Disk {
        root: root_dir.path().to_path_buf(),
        files: vec![DiskFile::from("dup.txt"), DiskFile::from("dup.txt")],
        overrides: vec![SourceFile::from(("dup.txt", b"override x\n".as_slice()))],
    })
}

fn collect_stream(
    iter: impl Iterator<Item = Result<StreamItem, Error>>,
) -> Result<(Vec<QueryResult>, StreamReport), Error> {
    let mut results = Vec::new();
    let mut done = None;
    for item in iter {
        match item? {
            StreamItem::Result(res) => results.push(res),
            StreamItem::Done(summary) => done = Some(summary),
        }
    }
    Ok((results, done.expect("stream must emit terminal Done")))
}

fn run_stream_parity_and_abort_case() -> Result<Report, Error> {
    let cache_dir = tempfile::tempdir().expect("stream cache dir");
    let client = crate::factory::new(
        Settings {
            workers: Workers(NonZeroUsize::MIN),
            cache: Cache::Directory(cache_dir.path().to_path_buf()),
        },
        &PAIR_PROVIDER,
    );
    let program = client.compile(vec![Rule {
        id: RuleId::from("r"),
        query: Query::of(Selector::ast("ident")),
    }])?;
    let batch = || {
        Files::Memory(vec![
            SourceFile::from(("z.txt", b"alpha beta".as_slice())),
            SourceFile::from(("a.txt", b"gamma delta".as_slice())),
        ])
    };
    let (cold_streamed, cold_summary) = collect_stream(program.query_stream(batch())?)?;
    assert_eq!(cold_summary.stats.cache, CacheOutcome::Created);
    assert_eq!(cold_summary.stats.files_evaluated, FileCount(2_usize));
    assert_eq!(cold_summary.stats.files_replayed, FileCount(0_usize));

    let (warm_streamed, warm_summary) = collect_stream(program.query_stream(batch())?)?;
    assert_eq!(warm_summary.stats.cache, CacheOutcome::Loaded);
    assert_eq!(warm_summary.stats.files_evaluated, FileCount(0_usize));
    assert_eq!(warm_summary.stats.files_replayed, FileCount(2_usize));
    assert_eq!(cold_streamed, warm_streamed);

    // Verify early drop cancels cleanly and discards uncommitted cache sessions without hanging.
    let cancel_dir = tempfile::tempdir().expect("cancel cache dir");
    let cancel_client = crate::factory::new(
        Settings {
            workers: Workers(NonZeroUsize::MIN),
            cache: Cache::Directory(cancel_dir.path().to_path_buf()),
        },
        &PAIR_PROVIDER,
    );
    let cancel_prog = cancel_client.compile(vec![Rule {
        id: RuleId::from("r"),
        query: Query::of(Selector::ast("ident")),
    }])?;
    {
        let mut iter = cancel_prog.query_stream(batch())?;
        let first = iter.next().expect("first streamed item")?;
        assert!(matches!(first, StreamItem::Result(_)));
        // Dropping `iter` early must discard the open cache session rather than commit partial state.
    }
    let (_, after_drop_summary) = collect_stream(cancel_prog.query_stream(batch())?)?;
    assert_eq!(after_drop_summary.stats.cache, CacheOutcome::Created);

    // Verify Stage-2 projected streaming emits identical results and fields as query().
    let proj_client = crate::factory::new(default_settings(), &PAIR_PROVIDER);
    let proj_prog = proj_client.compile(vec![Rule {
        id: RuleId::from("proj"),
        query: Query::of(Selector::ast("ident").with_field("text", Expr::text_of(NodeVar::root()))),
    }])?;
    let batch_report = proj_prog.query(batch())?;
    let (proj_streamed, proj_summary) = collect_stream(proj_prog.query_stream(batch())?)?;
    assert_eq!(proj_streamed, batch_report.results);
    assert_eq!(proj_summary.stats, batch_report.stats);
    Ok(Report {
        results: warm_streamed,
        rejected_files: warm_summary.rejected_files,
        diagnostics: warm_summary.diagnostics,
        stats: warm_summary.stats,
    })
}

#[cfg(feature = "instrumentation")]
fn run_instrumented_recording_case() -> Result<Report, Error> {
    let recorder = Recorder::default();
    let client = crate::factory::new(
        default_settings(),
        Instrumented {
            languages: &PAIR_PROVIDER,
            instruments: recorder.clone(),
        },
    );
    let program = client.compile(vec![Rule {
        id: RuleId::from("r"),
        query: Query::of(Selector::ast("root")),
    }])?;
    let quiet = program.query(Files::Memory(vec![SourceFile::from((
        "a.txt",
        b"alpha beta\n".as_slice(),
    ))]))?;
    assert_eq!(quiet.stats.nodes_visited, NodeCount(0_usize));
    assert_eq!(quiet.stats.anchor_dispatches, DispatchCount(0_usize));

    let report = program.query_profiled(Files::Memory(vec![SourceFile::from((
        "a.txt",
        b"alpha beta\n".as_slice(),
    ))]))?;
    let (streamed, stream_prof) = collect_stream(program.query_stream_profiled(Files::Memory(
        vec![SourceFile::from(("a.txt", b"alpha beta\n".as_slice()))],
    ))?)?;
    assert_eq!(streamed, report.results);
    assert_eq!(stream_prof.stats.nodes_visited, report.stats.nodes_visited);
    assert_eq!(
        stream_prof.stats.anchor_dispatches,
        report.stats.anchor_dispatches
    );
    // Interleaved overlapping streams dropped out of LIFO order must NEVER trigger OutOfOrder!
    let mut stream_a = program.query_stream_profiled(Files::Memory(vec![SourceFile::from((
        "a.txt",
        b"alpha beta\n".as_slice(),
    ))]))?;
    let mut stream_b = program.query_stream_profiled(Files::Memory(vec![SourceFile::from((
        "b.txt",
        b"alpha beta\n".as_slice(),
    ))]))?;
    assert!(matches!(stream_a.next(), Some(Ok(StreamItem::Result(_)))));
    assert!(matches!(stream_b.next(), Some(Ok(StreamItem::Result(_)))));
    drop(stream_a);
    let mut b_done = 0_usize;
    for item in stream_b {
        if matches!(item?, StreamItem::Done(_)) {
            b_done += 1_usize;
        }
    }
    assert_eq!(b_done, 1_usize);

    let snapshot = recorder.snapshot().expect("snapshot");
    let points = &snapshot.threads[&thread::current().id()].points;
    assert!(points["sdk.query"].calls >= 5_u64);
    assert!(points["query.run"].calls >= 5_u64);
    assert!(
        points
            .keys()
            .any(|k| k.contains("walk") || k.contains("match"))
    );
    assert!(report.stats.nodes_visited.0 > 0_usize);
    assert!(report.stats.anchor_dispatches.0 > 0_usize);
    Ok(report)
}

fn assert_static_send_sync<T: Send + Sync + 'static>(_: &T) {}

struct CachedProgramStore<C: Client + 'static> {
    client: C,
    programs: HashMap<u64, C::Program>,
}

impl<C: Client + 'static> CachedProgramStore<C> {
    fn compile_cached(&mut self, digest: u64, rules: Vec<Rule>) -> Result<(), Error> {
        let program = self.client.compile(rules)?;
        assert_static_send_sync(&program);
        drop(self.programs.insert(digest, program));
        Ok(())
    }

    fn execute_cached(&self, digest: u64, files: Files) -> Result<Report, Error> {
        self.programs
            .get(&digest)
            .ok_or(Error::Evaluation)?
            .query(files)
    }
}

fn run_owned_program_and_arc_languages_case() -> Result<Report, Error> {
    // 1. Program returned by a borrowed-provider client outlives dropping the client.
    let local_provider = TestProvider {
        identity: "alpha:v1",
        kind: "item",
    };
    let borrowed_program = {
        let client = crate::factory::new(default_settings(), &local_provider);
        let program = client.compile(vec![Rule {
            id: RuleId::from("r-borrowed"),
            query: Query::from(Selector::ast("item")),
        }])?;
        drop(client);
        program
    };
    let borrowed_report = borrowed_program.query(Files::Memory(vec![SourceFile::from((
        "borrowed.txt",
        b"body".as_slice(),
    ))]))?;
    assert_eq!(borrowed_report.results.len(), 1_usize);
    assert_eq!(borrowed_report.results[0].rule, RuleId::from("r-borrowed"));

    // 2. Owned Arc<P> builds a 'static + Send + Sync client whose C::Program can be stored
    //    alongside the client in HashMap<u64, C::Program> and moved to another thread after
    //    dropping the client with zero `unsafe`.
    let owned_client = crate::factory::new(
        default_settings(),
        Arc::new(TestProvider {
            identity: "alpha:v1",
            kind: "item",
        }),
    );
    assert_static_send_sync(&owned_client);
    let mut store = CachedProgramStore {
        client: owned_client,
        programs: HashMap::new(),
    };
    store.compile_cached(
        1_u64,
        vec![Rule {
            id: RuleId::from("r-cached-1"),
            query: Query::from(Selector::ast("item")),
        }],
    )?;
    store.compile_cached(
        2_u64,
        vec![Rule {
            id: RuleId::from("r-cached-2"),
            query: Query::from(Selector::ast("item")),
        }],
    )?;
    let cached_first = store.execute_cached(
        1_u64,
        Files::Memory(vec![SourceFile::from(("cached1.txt", b"abcd".as_slice()))]),
    )?;
    assert_eq!(cached_first.results.len(), 1_usize);
    assert_eq!(cached_first.results[0].rule, RuleId::from("r-cached-1"));
    let cached_second = store.execute_cached(
        2_u64,
        Files::Memory(vec![SourceFile::from(("cached2.txt", b"efgh".as_slice()))]),
    )?;
    assert_eq!(cached_second.results.len(), 1_usize);
    assert_eq!(cached_second.results[0].rule, RuleId::from("r-cached-2"));

    let detached = Arc::new(store.programs.remove(&1_u64).ok_or(Error::Evaluation)?);
    assert_static_send_sync(&detached);
    drop(store);
    let spawned = thread::spawn(move || {
        detached.query(Files::Memory(vec![SourceFile::from((
            "spawned.txt",
            b"wxyz".as_slice(),
        ))]))
    })
    .join()
    .expect("spawned program thread panicked")?;
    assert_eq!(spawned.results.len(), 1_usize);
    assert_eq!(spawned.results[0].rule, RuleId::from("r-cached-1"));

    // 3. Homogeneous Vec<Arc<P>> builds a 'static client whose compiled program outlives the client.
    let vec_program = {
        let client = crate::factory::new(
            default_settings(),
            vec![
                Arc::new(TestProvider {
                    identity: "alpha:v1",
                    kind: "item",
                }),
                Arc::new(TestProvider {
                    identity: "beta:v1",
                    kind: "entry",
                }),
            ],
        );
        assert_static_send_sync(&client);
        let program = client.compile(vec![
            Rule {
                id: RuleId::from("vec-alpha"),
                query: Query::from(Selector::lang("alpha").ast("item")),
            },
            Rule {
                id: RuleId::from("vec-beta"),
                query: Query::from(Selector::lang("beta").ast("entry")),
            },
        ])?;
        assert_static_send_sync(&program);
        drop(client);
        program
    };
    let vec_report = vec_program.query(Files::Memory(vec![SourceFile::from((
        "vec.txt",
        b"body".as_slice(),
    ))]))?;
    assert_eq!(vec_report.results.len(), 2_usize);

    // 4. Heterogeneous ryo::languages![Arc::new(a), Arc::new(b)] builds a 'static client whose
    //    compiled program is 'static + Send + Sync and executes across threads after client drop.
    let pair_program = {
        let client = crate::factory::new(
            default_settings(),
            crate::languages![
                Arc::new(TestProvider {
                    identity: "alpha:v1",
                    kind: "item",
                }),
                Arc::new(TestProvider {
                    identity: "beta:v1",
                    kind: "entry",
                }),
            ],
        );
        assert_static_send_sync(&client);
        let program = client.compile(vec![
            Rule {
                id: RuleId::from("arc-alpha"),
                query: Query::from(Selector::lang("alpha").ast("item")),
            },
            Rule {
                id: RuleId::from("arc-beta"),
                query: Query::from(Selector::lang("beta").ast("entry")),
            },
        ])?;
        assert_static_send_sync(&program);
        drop(client);
        program
    };
    thread::spawn(move || {
        pair_program.query(Files::Memory(vec![SourceFile::from((
            "owned.txt",
            b"body".as_slice(),
        ))]))
    })
    .join()
    .expect("pair program thread panicked")
}

type Input = CaseInput;
type Value = Report;
type Failure = Error;

fn run_case(input: Input) -> Result<Value, Failure> {
    match input {
        CaseInput::SingleMemory {
            rules,
            files,
            settings,
        } => {
            let client = crate::factory::new(settings, &ALPHA_PROVIDER);
            let program = client.compile(rules)?;
            program.query(files)
        }
        CaseInput::SingleDisk { rules } => {
            let dir = std::env::temp_dir().join("ryo_sdk_disk_test");
            fs::create_dir_all(&dir).expect("create temp dir");
            let path = dir.join("sample.txt");
            fs::write(&path, b"body").expect("write sample");
            let client = crate::factory::new(default_settings(), &ALPHA_PROVIDER);
            let program = client.compile(rules)?;
            let out = program.query(Files::Disk {
                root: dir.clone(),
                files: vec![DiskFile::from("sample.txt")],
                overrides: Vec::new(),
            });
            drop(fs::remove_dir_all(&dir));
            out
        }
        CaseInput::MultiLang { rules, files } => {
            let client = crate::factory::new(
                default_settings(),
                crate::languages![&ALPHA_PROVIDER, &BETA_PROVIDER],
            );
            let program = client.compile(rules)?;
            program.query(files)
        }
        CaseInput::DuplicateLang => {
            let client = crate::factory::new(
                default_settings(),
                crate::languages![&ALPHA_PROVIDER, &ALPHA_PROVIDER],
            );
            let program = client.compile(vec![Rule {
                id: RuleId::from("r0"),
                query: Query::from(Selector::lang("alpha").ast("item")),
            }])?;
            program.query(Files::Memory(vec![SourceFile::from((
                "a.txt",
                b"body".as_slice(),
            ))]))
        }
        CaseInput::CacheBlocked => {
            let blocker = std::env::temp_dir().join("ryo_sdk_cache_blocker");
            fs::write(&blocker, b"not a directory").expect("write blocker file");
            let client = crate::factory::new(
                Settings {
                    workers: Workers(NonZeroUsize::MIN),
                    cache: Cache::Directory(blocker.clone()),
                },
                &ALPHA_PROVIDER,
            );
            let program = client.compile(vec![Rule {
                id: RuleId::from("r0"),
                query: Query::from(Selector::ast("item")),
            }])?;
            let out = program.query(Files::Memory(vec![SourceFile::from((
                "a.txt",
                b"body".as_slice(),
            ))]));
            drop(fs::remove_file(&blocker));
            out
        }
        CaseInput::WithFieldEmitKinds => run_with_field_emit_kinds_case(),
        CaseInput::WithFieldParityAndWitnessCardinality => {
            run_with_field_parity_and_witness_cardinality_case()
        }
        CaseInput::UnlessAllArms => run_unless_all_arms_case(),
        CaseInput::UnlessLineBoundsAndMixedLang => run_unless_line_bounds_and_mixed_lang_case(),
        CaseInput::BoundBranchPreboundAndTwin => run_bound_branch_prebound_and_twin_case(),
        CaseInput::DeepExprSmallStack => run_deep_expr_small_stack_case(),
        CaseInput::DiskSymlinkEscape => run_disk_symlink_escape_case(),
        CaseInput::WarmCacheStats => run_warm_cache_stats_case(),
        CaseInput::FileMetaAndDiskOverrides => run_file_meta_and_disk_overrides_case(),
        CaseInput::EmitSpanNestedAndReversedBounds => {
            run_emit_span_nested_and_reversed_bounds_case()
        }
        CaseInput::ExprOnlyRootField => run_expr_only_root_field_case(),
        CaseInput::DefaultLangExclusionOrderIndependent => {
            run_default_lang_exclusion_order_independent_case()
        }
        CaseInput::DuplicateDiskFilesWithOverride => run_duplicate_disk_files_with_override_case(),
        CaseInput::StreamParityAndAbort => run_stream_parity_and_abort_case(),
        CaseInput::OwnedProgramAndArcLanguages => run_owned_program_and_arc_languages_case(),
        #[cfg(feature = "instrumentation")]
        CaseInput::InstrumentedRecording => run_instrumented_recording_case(),
    }
}

const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("single_file_memory_match"),
        word: Word::Succeeds,
        input: || CaseInput::SingleMemory {
            rules: vec![Rule {
                id: RuleId::from("find-item"),
                query: Query::from(Selector::ast("item")),
            }],
            files: Files::Memory(vec![SourceFile::from(("sample.txt", b"body".as_slice()))]),
            settings: default_settings(),
        },
        expect: Expect::Value(|| Report {
            results: vec![QueryResult {
                rule: RuleId::from("find-item"),
                file: FilePath::from("sample.txt"),
                span: Span::Range(ByteSpan {
                    start: ByteOffset(0_u32),
                    end: ByteOffset(4_u32),
                }),
                fields: Vec::new(),
            }],
            rejected_files: Vec::new(),
            diagnostics: Vec::new(),
            stats: expect_stats!(
                ["sample.txt"],
                Vec::<&str>::new(),
                1_usize,
                1_usize,
                1_usize
            ),
        }),
    },
    Case {
        name: CaseName(
            "accepted_file_with_diagnostics_surfaces_in_report_diagnostics_not_rejected_files",
        ),
        word: Word::Succeeds,
        input: || CaseInput::SingleMemory {
            rules: vec![Rule {
                id: RuleId::from("find-item"),
                query: Query::from(Selector::ast("item")),
            }],
            files: Files::Memory(vec![
                SourceFile::from(("z_rejected.txt", b"__rej_diag__".as_slice())),
                SourceFile::from(("a_diag.txt", b"__diag__".as_slice())),
            ]),
            settings: default_settings(),
        },
        expect: Expect::Value(|| Report {
            results: vec![QueryResult {
                rule: RuleId::from("find-item"),
                file: FilePath::from("a_diag.txt"),
                span: Span::Range(ByteSpan {
                    start: ByteOffset(0_u32),
                    end: ByteOffset(8_u32),
                }),
                fields: Vec::new(),
            }],
            rejected_files: vec![RejectedFile {
                path: FilePath::from("z_rejected.txt"),
                spans: vec![ByteSpan {
                    start: ByteOffset(0_u32),
                    end: ByteOffset(4_u32),
                }],
            }],
            diagnostics: vec![
                Diagnostic {
                    file: FilePath::from("a_diag.txt"),
                    span: ByteSpan {
                        start: ByteOffset(1_u32),
                        end: ByteOffset(5_u32),
                    },
                },
                Diagnostic {
                    file: FilePath::from("z_rejected.txt"),
                    span: ByteSpan {
                        start: ByteOffset(0_u32),
                        end: ByteOffset(4_u32),
                    },
                },
            ],
            stats: expect_stats!(
                ["a_diag.txt", "z_rejected.txt"],
                Vec::<&str>::new(),
                1_usize,
                1_usize,
                1_usize
            ),
        }),
    },
    Case {
        name: CaseName("single_file_disk_lazy_load"),
        word: Word::Succeeds,
        input: || CaseInput::SingleDisk {
            rules: vec![Rule {
                id: RuleId::from("disk-item"),
                query: Query::from(Selector::ast("item")),
            }],
        },
        expect: Expect::Value(|| Report {
            results: vec![QueryResult {
                rule: RuleId::from("disk-item"),
                file: FilePath::from("sample.txt"),
                span: Span::Range(ByteSpan {
                    start: ByteOffset(0_u32),
                    end: ByteOffset(4_u32),
                }),
                fields: Vec::new(),
            }],
            rejected_files: Vec::new(),
            diagnostics: Vec::new(),
            stats: expect_stats!(
                ["sample.txt"],
                Vec::<&str>::new(),
                1_usize,
                1_usize,
                1_usize
            ),
        }),
    },
    Case {
        name: CaseName("syntax_rejected_file_reported"),
        word: Word::Succeeds,
        input: || CaseInput::SingleMemory {
            rules: vec![Rule {
                id: RuleId::from("r0"),
                query: Query::from(Selector::ast("item")),
            }],
            files: Files::Memory(vec![SourceFile::from(("empty.txt", Vec::new()))]),
            settings: default_settings(),
        },
        expect: Expect::Value(|| Report {
            results: Vec::new(),
            rejected_files: vec![RejectedFile {
                path: FilePath::from("empty.txt"),
                spans: Vec::new(),
            }],
            diagnostics: Vec::new(),
            stats: expect_stats!(["empty.txt"], Vec::<&str>::new(), 1_usize, 0_usize, 0_usize),
        }),
    },
    Case {
        name: CaseName("single_file_with_field_payload"),
        word: Word::Succeeds,
        input: || {
            let BoundSelector { selector, var } = BoundSelector::bind_root(Selector::ast("item"));
            CaseInput::SingleMemory {
                rules: vec![Rule {
                    id: RuleId::from("payload-rule"),
                    query: Query::from(
                        selector.with_field("raw", EmitValue::prop(PropRef::text(var))),
                    ),
                }],
                files: Files::Memory(vec![SourceFile::from(("p.txt", b"body".as_slice()))]),
                settings: default_settings(),
            }
        },
        expect: Expect::Value(|| Report {
            results: vec![QueryResult {
                rule: RuleId::from("payload-rule"),
                file: FilePath::from("p.txt"),
                span: Span::Range(ByteSpan {
                    start: ByteOffset(0_u32),
                    end: ByteOffset(4_u32),
                }),
                fields: vec![Field {
                    name: FieldName(String::from("raw")),
                    value: FieldValue::Text(FieldText(String::from("body"))),
                }],
            }],
            rejected_files: Vec::new(),
            diagnostics: Vec::new(),
            stats: expect_stats!(["p.txt"], Vec::<&str>::new(), 1_usize, 1_usize, 1_usize),
        }),
    },
    Case {
        name: CaseName("cross_file_without_with_fields"),
        word: Word::Succeeds,
        input: || {
            let left = Selector::ast("item").text("orphan");
            let right = Selector::ast("item").text("used");
            let cross = CrossSelector::without(left, right, MatchKey::same_prop(Property::Text))
                .with_field("sym", EmitValue::prop(PropRef::text(NodeVar::root())));
            CaseInput::SingleMemory {
                rules: vec![Rule {
                    id: RuleId::from("unused-item"),
                    query: Query::from(cross),
                }],
                files: Files::Memory(vec![
                    SourceFile::from(("a.txt", b"orphan".as_slice())),
                    SourceFile::from(("b.txt", b"used".as_slice())),
                ]),
                settings: default_settings(),
            }
        },
        expect: Expect::Value(|| Report {
            results: vec![QueryResult {
                rule: RuleId::from("unused-item"),
                file: FilePath::from("a.txt"),
                span: Span::Range(ByteSpan {
                    start: ByteOffset(0_u32),
                    end: ByteOffset(6_u32),
                }),
                fields: vec![Field {
                    name: FieldName(String::from("sym")),
                    value: FieldValue::Text(FieldText(String::from("orphan"))),
                }],
            }],
            rejected_files: Vec::new(),
            diagnostics: Vec::new(),
            stats: expect_stats!(
                ["a.txt", "b.txt"],
                Vec::<&str>::new(),
                1_usize,
                2_usize,
                2_usize
            ),
        }),
    },
    Case {
        name: CaseName("multi_language_explicit_lang"),
        word: Word::Succeeds,
        input: || CaseInput::MultiLang {
            rules: vec![
                Rule {
                    id: RuleId::from("alpha-rule"),
                    query: Query::from(Selector::lang("alpha").ast("item")),
                },
                Rule {
                    id: RuleId::from("beta-rule"),
                    query: Query::from(Selector::lang("beta").ast("entry")),
                },
            ],
            files: Files::Memory(vec![SourceFile::from(("both.txt", b"body".as_slice()))]),
        },
        expect: Expect::Value(|| Report {
            results: vec![
                QueryResult {
                    rule: RuleId::from("alpha-rule"),
                    file: FilePath::from("both.txt"),
                    span: Span::Range(ByteSpan {
                        start: ByteOffset(0_u32),
                        end: ByteOffset(4_u32),
                    }),
                    fields: Vec::new(),
                },
                QueryResult {
                    rule: RuleId::from("beta-rule"),
                    file: FilePath::from("both.txt"),
                    span: Span::Range(ByteSpan {
                        start: ByteOffset(0_u32),
                        end: ByteOffset(4_u32),
                    }),
                    fields: Vec::new(),
                },
            ],
            rejected_files: Vec::new(),
            diagnostics: Vec::new(),
            stats: expect_stats!(["both.txt"], Vec::<&str>::new(), 2_usize, 2_usize, 2_usize),
        }),
    },
    Case {
        name: CaseName("empty_rules_rejected"),
        word: Word::Refuses,
        input: || CaseInput::SingleMemory {
            rules: Vec::new(),
            files: Files::Memory(vec![SourceFile::from(("a.txt", b"body".as_slice()))]),
            settings: default_settings(),
        },
        expect: Expect::Error(|| Error::InvalidSpec),
    },
    Case {
        name: CaseName("duplicate_rule_id_rejected"),
        word: Word::Refuses,
        input: || CaseInput::SingleMemory {
            rules: vec![
                Rule {
                    id: RuleId::from("dup"),
                    query: Query::from(Selector::ast("item")),
                },
                Rule {
                    id: RuleId::from("dup"),
                    query: Query::from(Selector::ast("item")),
                },
            ],
            files: Files::Memory(vec![SourceFile::from(("a.txt", b"body".as_slice()))]),
            settings: default_settings(),
        },
        expect: Expect::Error(|| Error::InvalidSpec),
    },
    Case {
        name: CaseName("duplicate_language_rejected"),
        word: Word::Refuses,
        input: || CaseInput::DuplicateLang,
        expect: Expect::Error(|| Error::InvalidSpec),
    },
    Case {
        name: CaseName("empty_files_rejected"),
        word: Word::Refuses,
        input: || CaseInput::SingleMemory {
            rules: vec![Rule {
                id: RuleId::from("r0"),
                query: Query::from(Selector::ast("item")),
            }],
            files: Files::Memory(Vec::new()),
            settings: default_settings(),
        },
        expect: Expect::Error(|| Error::EmptyFiles),
    },
    Case {
        name: CaseName("blank_file_path_rejected"),
        word: Word::Refuses,
        input: || CaseInput::SingleMemory {
            rules: vec![Rule {
                id: RuleId::from("r0"),
                query: Query::from(Selector::ast("item")),
            }],
            files: Files::Memory(vec![SourceFile::from(("   ", b"body".as_slice()))]),
            settings: default_settings(),
        },
        expect: Expect::Error(|| Error::BlankPath),
    },
    Case {
        name: CaseName("parent_traversal_disk_path_rejected"),
        word: Word::Refuses,
        input: || CaseInput::SingleMemory {
            rules: vec![Rule {
                id: RuleId::from("r0"),
                query: Query::from(Selector::ast("item")),
            }],
            files: Files::Disk {
                root: PathBuf::from("/tmp/ryo-root"),
                files: vec![DiskFile::from("../escape.txt")],
                overrides: Vec::new(),
            },
            settings: default_settings(),
        },
        expect: Expect::Error(|| Error::InvalidPath),
    },
    Case {
        name: CaseName("missing_disk_file_io_error"),
        word: Word::Fails,
        input: || CaseInput::SingleMemory {
            rules: vec![Rule {
                id: RuleId::from("r0"),
                query: Query::from(Selector::ast("item")),
            }],
            files: Files::Disk {
                root: PathBuf::from("/nonexistent/ryo-sdk-test-dir"),
                files: vec![DiskFile::from("missing.txt")],
                overrides: Vec::new(),
            },
            settings: default_settings(),
        },
        expect: Expect::Error(|| Error::Io),
    },
    Case {
        name: CaseName("duplicate_file_path_cross_file_rejected"),
        word: Word::Refuses,
        input: || {
            let cross = CrossSelector::without(
                Selector::ast("item"),
                Selector::ast("item"),
                MatchKey::same_prop(Property::Text),
            );
            CaseInput::SingleMemory {
                rules: vec![Rule {
                    id: RuleId::from("dup-file"),
                    query: Query::from(cross),
                }],
                files: Files::Memory(vec![
                    SourceFile::from(("same.txt", b"body".as_slice())),
                    SourceFile::from(("same.txt", b"body".as_slice())),
                ]),
                settings: default_settings(),
            }
        },
        expect: Expect::Error(|| Error::DuplicateFilePath),
    },
    Case {
        name: CaseName("blocked_cache_dir_returns_cache_error"),
        word: Word::Fails,
        input: || CaseInput::CacheBlocked,
        expect: Expect::Error(|| Error::Cache),
    },
    Case {
        name: CaseName("walk_failure_returns_evaluation_error"),
        word: Word::Fails,
        input: || CaseInput::SingleMemory {
            rules: vec![Rule {
                id: RuleId::from("r0"),
                query: Query::from(Selector::ast("item")),
            }],
            files: Files::Memory(vec![SourceFile::from(("fail.txt", b"__fail__".as_slice()))]),
            settings: default_settings(),
        },
        expect: Expect::Error(|| Error::Evaluation),
    },
    Case {
        name: CaseName("multi_language_ambiguous_default_rejected"),
        word: Word::Refuses,
        input: || CaseInput::MultiLang {
            rules: vec![Rule {
                id: RuleId::from("ambiguous"),
                query: Query::from(Selector::ast("item")),
            }],
            files: Files::Memory(vec![SourceFile::from(("a.txt", b"body".as_slice()))]),
        },
        expect: Expect::Error(|| {
            Error::Compile(CompileErrorDetail(Box::from(
                "rule 'ambiguous' uses AST syntax without explicit Selector::lang(...) on a multi-language engine",
            )))
        }),
    },
    Case {
        name: CaseName("unknown_kind_compile_error"),
        word: Word::Refuses,
        input: || CaseInput::SingleMemory {
            rules: vec![Rule {
                id: RuleId::from("bad-kind"),
                query: Query::from(
                    Selector::ast("item").has(Branch::child(Selector::ast("missing_kind"))),
                ),
            }],
            files: Files::Memory(vec![SourceFile::from(("a.txt", b"body".as_slice()))]),
            settings: default_settings(),
        },
        expect: Expect::Error(|| {
            Error::Compile(CompileErrorDetail(Box::from(
                "stage-1 query pattern planning failed: rule 'bad-kind': unknown syntax kind: missing_kind",
            )))
        }),
    },
    Case {
        name: CaseName("with_field_preserves_all_emit_kinds"),
        word: Word::Succeeds,
        input: || CaseInput::WithFieldEmitKinds,
        expect: Expect::Value(|| Report {
            results: vec![QueryResult {
                rule: RuleId::from("child-var"),
                file: FilePath::from("pair.txt"),
                span: Span::Range(ByteSpan {
                    start: ByteOffset(6_u32),
                    end: ByteOffset(10_u32),
                }),
                fields: Vec::new(),
            }],
            rejected_files: Vec::new(),
            diagnostics: Vec::new(),
            stats: expect_stats!(["pair.txt"], Vec::<&str>::new(), 1_usize, 3_usize, 1_usize),
        }),
    },
    Case {
        name: CaseName("with_field_contents_glob_and_witness_cardinality_parity"),
        word: Word::Succeeds,
        input: || CaseInput::WithFieldParityAndWitnessCardinality,
        expect: Expect::Value(|| Report {
            results: vec![QueryResult {
                rule: RuleId::from("ke"),
                file: FilePath::from("pair.txt"),
                span: Span::Range(ByteSpan {
                    start: ByteOffset(0_u32),
                    end: ByteOffset(11_u32),
                }),
                fields: vec![Field {
                    name: FieldName::from("tag"),
                    value: FieldValue::Text(FieldText::from("ok")),
                }],
            }],
            rejected_files: Vec::new(),
            diagnostics: Vec::new(),
            stats: expect_stats!(["pair.txt"], Vec::<&str>::new(), 1_usize, 3_usize, 2_usize),
        }),
    },
    Case {
        name: CaseName("unless_subtracts_plain_field_and_cross_arms"),
        word: Word::Succeeds,
        input: || CaseInput::UnlessAllArms,
        expect: Expect::Value(|| Report {
            results: vec![QueryResult {
                rule: RuleId::from("cross"),
                file: FilePath::from("keep.txt"),
                span: Span::Range(ByteSpan {
                    start: ByteOffset(0_u32),
                    end: ByteOffset(12_u32),
                }),
                fields: Vec::new(),
            }],
            rejected_files: Vec::new(),
            diagnostics: Vec::new(),
            stats: expect_stats!(
                ["keep.txt", "skip.txt"],
                Vec::<&str>::new(),
                1_usize,
                6_usize,
                5_usize
            ),
        }),
    },
    Case {
        name: CaseName("unless_full_line_bounds_and_mixed_language_routing"),
        word: Word::Succeeds,
        input: || CaseInput::UnlessLineBoundsAndMixedLang,
        expect: Expect::Value(|| Report {
            results: vec![QueryResult {
                rule: RuleId::from("mixed-unless"),
                file: FilePath::from("both.txt"),
                span: Span::Range(ByteSpan {
                    start: ByteOffset(0_u32),
                    end: ByteOffset(4_u32),
                }),
                fields: Vec::new(),
            }],
            rejected_files: Vec::new(),
            diagnostics: Vec::new(),
            stats: expect_stats!(["both.txt"], Vec::<&str>::new(), 1_usize, 2_usize, 3_usize),
        }),
    },
    Case {
        name: CaseName("bound_branch_prebound_child_and_twin_identical_branches_execute"),
        word: Word::Succeeds,
        input: || CaseInput::BoundBranchPreboundAndTwin,
        expect: Expect::Value(|| Report {
            results: vec![QueryResult {
                rule: RuleId::from("twin"),
                file: FilePath::from("pair.txt"),
                span: Span::Range(ByteSpan {
                    start: ByteOffset(6_u32),
                    end: ByteOffset(10_u32),
                }),
                fields: Vec::new(),
            }],
            rejected_files: Vec::new(),
            diagnostics: Vec::new(),
            stats: expect_stats!(["pair.txt"], Vec::<&str>::new(), 1_usize, 3_usize, 1_usize),
        }),
    },
    Case {
        name: CaseName("deep_expr_chain_compiles_on_512kib_stack"),
        word: Word::Succeeds,
        input: || CaseInput::DeepExprSmallStack,
        expect: Expect::Value(|| Report {
            results: vec![QueryResult {
                rule: RuleId::from("deep-expr"),
                file: FilePath::from("a.txt"),
                span: Span::Range(ByteSpan {
                    start: ByteOffset(0_u32),
                    end: ByteOffset(11_u32),
                }),
                fields: vec![Field {
                    name: FieldName::from("deep"),
                    value: FieldValue::Text(FieldText::from("x")),
                }],
            }],
            rejected_files: Vec::new(),
            diagnostics: Vec::new(),
            stats: expect_stats!(["a.txt"], Vec::<&str>::new(), 1_usize, 3_usize, 1_usize),
        }),
    },
    Case {
        name: CaseName("disk_symlink_escape_fails_closed"),
        word: Word::Fails,
        input: || CaseInput::DiskSymlinkEscape,
        expect: Expect::Error(|| Error::Io),
    },
    Case {
        name: CaseName("warm_cache_stats_reports_replayed_files"),
        word: Word::Succeeds,
        input: || CaseInput::WarmCacheStats,
        expect: Expect::Value(|| Report {
            results: vec![
                QueryResult {
                    rule: RuleId::from("r"),
                    file: FilePath::from("a.txt"),
                    span: Span::Range(ByteSpan {
                        start: ByteOffset(0_u32),
                        end: ByteOffset(12_u32),
                    }),
                    fields: Vec::new(),
                },
                QueryResult {
                    rule: RuleId::from("r"),
                    file: FilePath::from("b.txt"),
                    span: Span::Range(ByteSpan {
                        start: ByteOffset(0_u32),
                        end: ByteOffset(12_u32),
                    }),
                    fields: Vec::new(),
                },
            ],
            rejected_files: Vec::new(),
            diagnostics: Vec::new(),
            stats: expect_stats!(
                Vec::<&str>::new(),
                ["a.txt", "b.txt"],
                Vec::<&str>::new(),
                CacheOutcome::Loaded,
                1_usize,
                0_usize,
                0_usize
            ),
        }),
    },
    Case {
        name: CaseName("file_metadata_and_disk_overrides_preserve_permissions_and_cache"),
        word: Word::Succeeds,
        input: || CaseInput::FileMetaAndDiskOverrides,
        expect: Expect::Value(|| Report {
            results: vec![
                QueryResult {
                    rule: RuleId::from("exec"),
                    file: FilePath::from("run.sh"),
                    span: Span::Range(ByteSpan {
                        start: ByteOffset(0_u32),
                        end: ByteOffset(11_u32),
                    }),
                    fields: Vec::new(),
                },
                QueryResult {
                    rule: RuleId::from("unreadable"),
                    file: FilePath::from("secret.txt"),
                    span: Span::Range(ByteSpan {
                        start: ByteOffset(0_u32),
                        end: ByteOffset(0_u32),
                    }),
                    fields: Vec::new(),
                },
                QueryResult {
                    rule: RuleId::from("mod-pkg"),
                    file: FilePath::from("mod.txt"),
                    span: Span::Range(ByteSpan {
                        start: ByteOffset(0_u32),
                        end: ByteOffset(11_u32),
                    }),
                    fields: Vec::new(),
                },
            ],
            rejected_files: Vec::new(),
            diagnostics: Vec::new(),
            stats: expect_stats!(
                ["mod.txt", "run.sh", "secret.txt"],
                Vec::<&str>::new(),
                ["secret.txt"],
                CacheOutcome::Disabled,
                3_usize,
                0_usize,
                0_usize
            ),
        }),
    },
    Case {
        name: CaseName("emit_span_preserves_nested_and_reversed_bounds_on_positive_and_exclude"),
        word: Word::Succeeds,
        input: || CaseInput::EmitSpanNestedAndReversedBounds,
        expect: Expect::Value(|| Report {
            results: vec![
                QueryResult {
                    rule: RuleId::from("nested"),
                    file: FilePath::from("pair.txt"),
                    span: Span::Range(ByteSpan {
                        start: ByteOffset(0_u32),
                        end: ByteOffset(5_u32),
                    }),
                    fields: Vec::new(),
                },
                QueryResult {
                    rule: RuleId::from("kept"),
                    file: FilePath::from("pair.txt"),
                    span: Span::Range(ByteSpan {
                        start: ByteOffset(0_u32),
                        end: ByteOffset(5_u32),
                    }),
                    fields: Vec::new(),
                },
            ],
            rejected_files: Vec::new(),
            diagnostics: Vec::new(),
            stats: expect_stats!(["pair.txt"], Vec::<&str>::new(), 4_usize, 0_usize, 0_usize),
        }),
    },
    Case {
        name: CaseName("expr_only_root_field_evaluates_root_capture_text"),
        word: Word::Succeeds,
        input: || CaseInput::ExprOnlyRootField,
        expect: Expect::Value(|| Report {
            results: vec![
                QueryResult {
                    rule: RuleId::from("root-expr"),
                    file: FilePath::from("pair.txt"),
                    span: Span::Range(ByteSpan {
                        start: ByteOffset(0_u32),
                        end: ByteOffset(5_u32),
                    }),
                    fields: vec![Field {
                        name: FieldName::from("text"),
                        value: FieldValue::Text(FieldText::from("alpha")),
                    }],
                },
                QueryResult {
                    rule: RuleId::from("root-expr"),
                    file: FilePath::from("pair.txt"),
                    span: Span::Range(ByteSpan {
                        start: ByteOffset(6_u32),
                        end: ByteOffset(10_u32),
                    }),
                    fields: vec![Field {
                        name: FieldName::from("text"),
                        value: FieldValue::Text(FieldText::from("beta")),
                    }],
                },
            ],
            rejected_files: Vec::new(),
            diagnostics: Vec::new(),
            stats: expect_stats!(["pair.txt"], Vec::<&str>::new(), 1_usize, 0_usize, 0_usize),
        }),
    },
    Case {
        name: CaseName("default_language_exclusion_independent_of_provider_order"),
        word: Word::Succeeds,
        input: || CaseInput::DefaultLangExclusionOrderIndependent,
        expect: Expect::Value(|| Report {
            results: Vec::new(),
            rejected_files: Vec::new(),
            diagnostics: Vec::new(),
            stats: expect_stats!(["b.txt"], Vec::<&str>::new(), 4_usize, 0_usize, 0_usize),
        }),
    },
    Case {
        name: CaseName("duplicate_memory_paths_single_file_refused"),
        word: Word::Refuses,
        input: || CaseInput::SingleMemory {
            rules: vec![Rule {
                id: RuleId::from("r"),
                query: Query::of(Selector::ast("item")),
            }],
            files: Files::Memory(vec![
                SourceFile::from(("dup.txt", b"a".as_slice())),
                SourceFile::from(("dup.txt", b"b".as_slice())),
            ]),
            settings: default_settings(),
        },
        expect: Expect::Error(|| Error::DuplicateFilePath),
    },
    Case {
        name: CaseName("duplicate_disk_files_with_override_refused"),
        word: Word::Refuses,
        input: || CaseInput::DuplicateDiskFilesWithOverride,
        expect: Expect::Error(|| Error::DuplicateFilePath),
    },
    Case {
        name: CaseName("query_stream_matches_batch_warm_cache_and_early_abort"),
        word: Word::Succeeds,
        input: || CaseInput::StreamParityAndAbort,
        expect: Expect::Value(|| Report {
            results: vec![
                QueryResult {
                    rule: RuleId::from("r"),
                    file: FilePath::from("z.txt"),
                    span: Span::Range(ByteSpan {
                        start: ByteOffset(0_u32),
                        end: ByteOffset(5_u32),
                    }),
                    fields: Vec::new(),
                },
                QueryResult {
                    rule: RuleId::from("r"),
                    file: FilePath::from("z.txt"),
                    span: Span::Range(ByteSpan {
                        start: ByteOffset(6_u32),
                        end: ByteOffset(10_u32),
                    }),
                    fields: Vec::new(),
                },
                QueryResult {
                    rule: RuleId::from("r"),
                    file: FilePath::from("a.txt"),
                    span: Span::Range(ByteSpan {
                        start: ByteOffset(0_u32),
                        end: ByteOffset(5_u32),
                    }),
                    fields: Vec::new(),
                },
                QueryResult {
                    rule: RuleId::from("r"),
                    file: FilePath::from("a.txt"),
                    span: Span::Range(ByteSpan {
                        start: ByteOffset(6_u32),
                        end: ByteOffset(11_u32),
                    }),
                    fields: Vec::new(),
                },
            ],
            rejected_files: Vec::new(),
            diagnostics: Vec::new(),
            stats: expect_stats!(
                Vec::<&str>::new(),
                ["a.txt", "z.txt"],
                Vec::<&str>::new(),
                CacheOutcome::Loaded,
                1_usize,
                0_usize,
                0_usize
            ),
        }),
    },
    Case {
        name: CaseName("owned_program_outlives_client_and_supports_arc_language_sets"),
        word: Word::Succeeds,
        input: || CaseInput::OwnedProgramAndArcLanguages,
        expect: Expect::Value(|| Report {
            results: vec![
                QueryResult {
                    rule: RuleId::from("arc-alpha"),
                    file: FilePath::from("owned.txt"),
                    span: Span::Range(ByteSpan {
                        start: ByteOffset(0_u32),
                        end: ByteOffset(4_u32),
                    }),
                    fields: Vec::new(),
                },
                QueryResult {
                    rule: RuleId::from("arc-beta"),
                    file: FilePath::from("owned.txt"),
                    span: Span::Range(ByteSpan {
                        start: ByteOffset(0_u32),
                        end: ByteOffset(4_u32),
                    }),
                    fields: Vec::new(),
                },
            ],
            rejected_files: Vec::new(),
            diagnostics: Vec::new(),
            stats: expect_stats!(["owned.txt"], Vec::<&str>::new(), 2_usize, 0_usize, 0_usize),
        }),
    },
    #[cfg(feature = "instrumentation")]
    Case {
        name: CaseName("instrumented_language_set_records_points"),
        word: Word::Succeeds,
        input: || CaseInput::InstrumentedRecording,
        expect: Expect::Value(|| Report {
            results: vec![QueryResult {
                rule: RuleId::from("r"),
                file: FilePath::from("a.txt"),
                span: Span::Range(ByteSpan {
                    start: ByteOffset(0_u32),
                    end: ByteOffset(11_u32),
                }),
                fields: Vec::new(),
            }],
            rejected_files: Vec::new(),
            diagnostics: Vec::new(),
            stats: expect_stats!(
                ["a.txt"],
                Vec::<&str>::new(),
                Vec::<&str>::new(),
                CacheOutcome::Disabled,
                1_usize,
                3_usize,
                1_usize
            ),
        }),
    },
];

fn subject(input: Input) -> Result<Value, Failure> {
    run_case(input)
}

#[test]
fn succeeds() {
    cases::run(CASES, Word::Succeeds, subject);
}

#[test]
fn refuses() {
    cases::run(CASES, Word::Refuses, subject);
}

#[test]
fn fails() {
    cases::run(CASES, Word::Fails, subject);
}
