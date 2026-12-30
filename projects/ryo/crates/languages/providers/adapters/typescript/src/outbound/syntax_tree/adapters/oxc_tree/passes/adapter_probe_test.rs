//! Deterministic laziness, bounded-storage telemetry probe, and shared helpers for `oxc_tree` tests.

use super::super::adapter::SyntaxTreeOxcTreeAdapter;
use super::super::constants::{
    ACCESS_COUNTS_RETAIN_CAP, ALLOCATOR_RETAIN_BYTES, FLOW_REGIONS_RETAIN_CAP,
    PURE_CACHE_RETAIN_CAP, REGEX_CACHE_RETAIN_CAP, TEXT_SCRATCH_RETAIN_BYTES,
    TOKEN_SCRATCH_RETAIN_CAP,
};
use super::super::types::{
    AccessCount, CachedPattern, ContextRange, NodeIdx, NodeKey, OxcExpressionEffect, OxcSpanBounds,
    TriviaEntry,
};
use super::scratch::OxcTreeStorage;
use crate::cases::{self, Case, CaseName, Expect, Word};
use crate::outbound::syntax_tree::interface::SyntaxTreeOutboundPort;
use crate::outbound::syntax_tree::types::SessionState;
use core::sync::atomic::{AtomicUsize, Ordering};
use oxc_allocator::Address;
use ryo_language::ProviderCapabilities;
use ryo_language::author::concepts::decoded::interface::DecodedServicePort;
use ryo_language::author::concepts::decoded::types::{DecodedText, FloatBits, FloatBuffer};
use ryo_language::author::concepts::element_reads::types::Elements;
use ryo_language::author::types::ByteSlice;
use ryo_language::connection::concepts::vocabulary::types::WalkVocabulary;
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::lexical_file::interface::LexicalFileServicePort;
use ryo_language::walk::concepts::syntax_stream::schema::{BindingState, FlowRegion, SyntaxValue};
use ryo_language::walk::concepts::syntax_tree::interface::SyntaxTreeServicePort;
use ryo_language::walk::concepts::syntax_tree::schema::{
    BindingNodeFilter, FileSemanticSummary, NodeFacts, NodeList,
    SEMANTIC_SUMMARY_HAS_ALT_DECL_BINDING, SEMANTIC_SUMMARY_HAS_IMPLICIT_RETURN,
    SEMANTIC_SUMMARY_HAS_SHADOWED_BINDING, SEMANTIC_SUMMARY_HAS_SINGLE_READ_BINDING,
    SEMANTIC_SUMMARY_HAS_UNBOUND_NAME, SEMANTIC_SUMMARY_HAS_UNREACHABLE_FLOW,
    SEMANTIC_SUMMARY_HAS_WRITE_WITHOUT_READ, SEMANTIC_SUMMARY_HAS_ZERO_READ_BINDING,
    SEMANTIC_SUMMARY_HAS_ZERO_VALUE_READ_BINDING, SemanticEdge, SemanticSummaryMask,
};
use ryo_language::walk::concepts::syntax_tree_provider::interface::{
    SyntaxTreeProviderServicePort, SyntaxTreeSessionServicePort,
};
use ryo_language::walk::concepts::syntax_tree_provider::schema_test::{
    self as provider_contract, ProviderContractSpec, ProviderTelemetryProbe, StorageTelemetry,
};
use ryo_language::walk::concepts::syntax_tree_provider::types::{
    ProviderIdentity, TreeSessionContext,
};
use ryo_language::walk::concepts::tree_consumer::interface::{
    TreeConsumerServicePort, TreeWalkServicePort,
};
use ryo_language::{
    ByteSpan, Flag, Instruments, MeasurementCount, NameText, OutcomeName, PointName, Position,
    PropertyId, SyntaxAcceptance, SyntaxProperty,
};
use std::sync::{Arc, Mutex};

/// Shared case input type for `oxc_tree` adapter test tables.
type Input = fn() -> Result<&'static str, WalkError>;
/// Shared case value type for `oxc_tree` adapter test tables.
type Value = &'static str;
/// Shared case failure type for `oxc_tree` adapter test tables.
type Failure = WalkError;

/// Simple numeric exactness decoder for unit tests.
#[derive(Clone, Copy)]
pub(in super::super) struct UnitDecoder;

impl DecodedServicePort for UnitDecoder {
    fn exact_digits(&self, _written: NameText<'_>, _bits: FloatBits) -> Flag {
        Flag::Raised
    }

    fn binary64_text<'b>(&self, _bits: FloatBits, _buffer: &'b mut FloatBuffer) -> NameText<'b> {
        NameText::from("0")
    }

    fn decoded_at<'e>(&self, _elements: &'e Elements, _position: Position) -> DecodedText<'e> {
        DecodedText::Unrecorded
    }

    fn property_at<'e>(
        &self,
        _elements: &'e Elements,
        _position: Position,
        _property: PropertyId,
    ) -> DecodedText<'e> {
        DecodedText::Unrecorded
    }
}

/// Recorder capturing entered instrumentation point names.
#[derive(Clone, Default)]
pub(in super::super) struct PointRecorder(pub(in super::super) Arc<Mutex<Vec<&'static str>>>);

impl Instruments for PointRecorder {
    type Start = ();

    fn enter(&self, point: PointName) -> Self::Start {
        self.0
            .lock()
            .expect("lock recorder")
            .push(<&str>::from(point));
    }

    fn leave(&self, _start: Self::Start, _counts: &[MeasurementCount]) {}

    fn outcome(&self, _point: PointName, _outcome: OutcomeName) {}
}

/// Shared no-op lexical walk for consumers that do not inspect lexical error walks.
pub(in super::super) struct NoopLex;

impl<'a, C, L> From<(&'a mut C, &'a L)> for NoopLex {
    fn from((_, _): (&'a mut C, &'a L)) -> Self {
        Self
    }
}

impl TreeWalkServicePort for NoopLex {
    fn run(&mut self) -> Result<(), WalkError> {
        Ok(())
    }
}

/// Bind a session through `SyntaxTreeOutboundPort` without naming concrete session types.
pub(in super::super) fn open_outbound<P, C>(
    adapter: &P,
    consumer: &mut C,
    storage: &mut P::Storage,
    file: NameText<'_>,
    source: ByteSlice<'_>,
) -> Result<SyntaxAcceptance, WalkError>
where
    P: SyntaxTreeOutboundPort,
    C: TreeConsumerServicePort,
{
    let mut session = P::Session::from((adapter, SessionState { consumer, storage }));
    session.open_tree(file, source)
}

/// Collect all nodes in preorder with their `NodeFacts`.
pub(in super::super) fn collect_nodes<T>(tree: &T) -> Vec<(T::Node, NodeFacts)>
where
    T: SyntaxTreeServicePort,
{
    let mut stack = vec![tree.root()];
    let mut children = NodeList(Vec::new());
    let mut seen = Vec::new();
    while let Some(node) = stack.pop() {
        let facts = tree.node(node);
        seen.push((node, facts));
        children.0.clear();
        tree.children(node, &mut children);
        for &child in children.0.iter().rev() {
            stack.push(child);
        }
    }
    seen
}

#[derive(Clone)]
struct LazyCountingKit(Arc<AtomicUsize>);

impl Instruments for LazyCountingKit {
    type Start = ();

    fn enter(&self, point: PointName) -> Self::Start {
        let leaf = <&str>::from(point).rsplit('.').next();
        if matches!(leaf, Some("semantic" | "comments" | "cfg" | "flow")) {
            let prev = self.0.fetch_add(1_usize, Ordering::Relaxed);
            assert!(prev < usize::MAX);
        }
    }

    fn leave(&self, (): Self::Start, _: &[MeasurementCount]) {}

    fn outcome(&self, _: PointName, _: OutcomeName) {}
}

struct OxcAdapterProvider<P>(P);

struct OxcProbeSession<'a, P: SyntaxTreeOutboundPort, C: TreeConsumerServicePort + 'a>(
    P::Session<'a, C>,
);

impl<'a, P: SyntaxTreeOutboundPort, C: TreeConsumerServicePort + 'a>
    From<(
        &'a OxcAdapterProvider<P>,
        TreeSessionContext<'a, C, P::Storage>,
    )> for OxcProbeSession<'a, P, C>
{
    fn from(
        (provider, context): (
            &'a OxcAdapterProvider<P>,
            TreeSessionContext<'a, C, P::Storage>,
        ),
    ) -> Self {
        Self(P::Session::from((
            &provider.0,
            SessionState {
                consumer: context.consumer,
                storage: context.storage,
            },
        )))
    }
}

impl<P: SyntaxTreeOutboundPort, C: TreeConsumerServicePort> SyntaxTreeSessionServicePort
    for OxcProbeSession<'_, P, C>
{
    fn open_tree(
        &mut self,
        file: NameText<'_>,
        source: ByteSlice<'_>,
    ) -> Result<SyntaxAcceptance, WalkError> {
        self.0.open_tree(file, source)
    }
}

impl<P: SyntaxTreeOutboundPort> SyntaxTreeProviderServicePort for OxcAdapterProvider<P> {
    type Storage = P::Storage;

    fn storage(&self) -> Self::Storage {
        self.0.storage()
    }

    fn grammar(&self) -> WalkVocabulary {
        let mut vocab = WalkVocabulary::empty();
        vocab.kinds.0.push(NameText::from("program"));
        vocab
    }

    fn capabilities(&self) -> ProviderCapabilities {
        self.0.capabilities()
    }

    fn provider_identity(&self) -> ProviderIdentity {
        self.0.provider_identity()
    }

    type Session<'a, C: TreeConsumerServicePort + 'a>
        = OxcProbeSession<'a, P, C>
    where
        Self: 'a;
}

struct OxcStorageProbe {
    lazy_calls: Arc<AtomicUsize>,
    cap_bytes: usize,
}

fn measure_storage_bytes(storage: &OxcTreeStorage) -> usize {
    let sc = &storage.scratch;
    storage
        .allocator
        .capacity()
        .saturating_add(sc.text_scratch.0.capacity())
        .saturating_add(
            sc.access_counts
                .reads
                .capacity()
                .saturating_mul(size_of::<AccessCount>()),
        )
        .saturating_add(
            sc.access_counts
                .writes
                .capacity()
                .saturating_mul(size_of::<AccessCount>()),
        )
        .saturating_add(
            sc.child_spans
                .capacity()
                .saturating_mul(size_of::<OxcSpanBounds>()),
        )
        .saturating_add(
            sc.contexts
                .capacity()
                .saturating_mul(size_of::<ContextRange>()),
        )
        .saturating_add(
            sc.trivia
                .capacity()
                .saturating_mul(size_of::<TriviaEntry>()),
        )
        .saturating_add(
            sc.pure_cache
                .capacity()
                .saturating_mul(size_of::<(Address, OxcExpressionEffect)>()),
        )
        .saturating_add(
            sc.regex_cache
                .capacity()
                .saturating_mul(size_of::<(NodeKey, CachedPattern)>()),
        )
        .saturating_add(
            sc.flow_regions
                .capacity()
                .saturating_mul(size_of::<(NodeIdx, FlowRegion)>()),
        )
}

const fn storage_cap_bytes() -> usize {
    ALLOCATOR_RETAIN_BYTES
        .saturating_add(TEXT_SCRATCH_RETAIN_BYTES)
        .saturating_add(
            ACCESS_COUNTS_RETAIN_CAP
                .saturating_mul(2_usize)
                .saturating_mul(size_of::<AccessCount>()),
        )
        .saturating_add(TOKEN_SCRATCH_RETAIN_CAP.saturating_mul(size_of::<OxcSpanBounds>()))
        .saturating_add(TOKEN_SCRATCH_RETAIN_CAP.saturating_mul(size_of::<ContextRange>()))
        .saturating_add(TOKEN_SCRATCH_RETAIN_CAP.saturating_mul(size_of::<TriviaEntry>()))
        .saturating_add(
            PURE_CACHE_RETAIN_CAP
                .saturating_mul(2_usize)
                .saturating_mul(size_of::<(Address, OxcExpressionEffect)>()),
        )
        .saturating_add(
            REGEX_CACHE_RETAIN_CAP
                .saturating_mul(2_usize)
                .saturating_mul(size_of::<(NodeKey, CachedPattern)>()),
        )
        .saturating_add(
            FLOW_REGIONS_RETAIN_CAP
                .saturating_mul(2_usize)
                .saturating_mul(size_of::<(NodeIdx, FlowRegion)>()),
        )
}

impl ProviderTelemetryProbe<OxcTreeStorage> for OxcStorageProbe {
    fn sample(&self, storage: &OxcTreeStorage) -> StorageTelemetry {
        StorageTelemetry {
            retained_bytes: measure_storage_bytes(storage),
            lazy_pass_calls: self.lazy_calls.load(Ordering::Relaxed),
        }
    }

    fn max_retained_after_tiny(&self) -> usize {
        self.cap_bytes
    }
}

fn run_provider_invariants_with_probe() -> Result<Value, Failure> {
    let lazy_calls = Arc::new(AtomicUsize::new(0_usize));
    let adapter =
        SyntaxTreeOxcTreeAdapter::new(LazyCountingKit(Arc::clone(&lazy_calls)), UnitDecoder);
    let provider = OxcAdapterProvider(adapter);
    let probe = OxcStorageProbe {
        lazy_calls,
        cap_bytes: storage_cap_bytes(),
    };
    provider_contract::check_provider_invariants_with_probe(
        &provider,
        ProviderContractSpec {
            file: "sample.ts",
            tiny: "const a = 1;\n",
            prefix: "export const items = [\n",
            unit: "  /* note */ (() => { const x = 1; return x + 2; })()",
            separator: ",\n",
            suffix: "\n];\n",
        },
        &probe,
    );
    Ok("probe_ok")
}

#[derive(Clone)]
struct CfgCountingKit {
    cfg_builds: Arc<AtomicUsize>,
}

impl Instruments for CfgCountingKit {
    type Start = ();

    fn enter(&self, point: PointName) -> Self::Start {
        let leaf = <&str>::from(point).rsplit('.').next();
        if matches!(leaf, Some("cfg" | "flow")) {
            let prev = self.cfg_builds.fetch_add(1_usize, Ordering::Relaxed);
            assert!(prev < usize::MAX);
        }
    }

    fn leave(&self, (): Self::Start, _: &[MeasurementCount]) {}

    fn outcome(&self, _: PointName, _: OutcomeName) {}
}

struct BindingAuditConsumer {
    checked: bool,
}

struct BindingAuditWalk<'a, T>(&'a mut BindingAuditConsumer, &'a T);

impl<'a, T> From<(&'a mut BindingAuditConsumer, &'a T)> for BindingAuditWalk<'a, T> {
    fn from((consumer, tree): (&'a mut BindingAuditConsumer, &'a T)) -> Self {
        Self(consumer, tree)
    }
}

impl TreeConsumerServicePort for BindingAuditConsumer {
    fn finish_unreported(&mut self) {}
    fn syntax_diagnostic(&mut self, _span: ByteSpan) {}
    type Walk<'a, T: SyntaxTreeServicePort + 'a>
        = BindingAuditWalk<'a, T>
    where
        Self: 'a;
    type LexicalWalk<'a, L: LexicalFileServicePort + 'a>
        = NoopLex
    where
        Self: 'a;
}

fn node_matches_filter<T>(
    tree: &T,
    node: T::Node,
    filter: BindingNodeFilter,
) -> Result<bool, WalkError>
where
    T: SyntaxTreeServicePort,
{
    Ok(match filter {
        BindingNodeFilter::ZeroRead => {
            tree.fact(node, SyntaxProperty::BindingReads)? == SyntaxValue::Number(0_i64.into())
        }
        BindingNodeFilter::ZeroValueRead => {
            tree.fact(node, SyntaxProperty::BindingValueReads)? == SyntaxValue::Number(0_i64.into())
        }
        BindingNodeFilter::SingleRead => {
            tree.fact(node, SyntaxProperty::BindingReads)? == SyntaxValue::Number(1_i64.into())
        }
        BindingNodeFilter::Unbound => {
            tree.fact(node, SyntaxProperty::BindingState)?
                == SyntaxValue::BindingState(BindingState::Unbound)
        }
        BindingNodeFilter::AlternativeDeclarations => {
            tree.fact(node, SyntaxProperty::BindingState)?
                == SyntaxValue::BindingState(BindingState::AlternativeDeclarations)
        }
        BindingNodeFilter::Shadowed => {
            tree.has_semantic_edge(node, SemanticEdge::Shadowed) == Flag::Raised
        }
        BindingNodeFilter::WriteWithoutRead => matches!(
            (
                tree.fact(node, SyntaxProperty::BindingWrites)?,
                tree.fact(node, SyntaxProperty::BindingReads)?,
            ),
            (SyntaxValue::Number(writes), SyntaxValue::Number(reads))
                if i64::from(writes) > 0_i64 && i64::from(reads) == 0_i64
        ),
        BindingNodeFilter::AllBindings => {
            tree.fact(node, SyntaxProperty::BindingAccess)? != SyntaxValue::Absent
        }
    })
}

fn assert_ts_summary_bits(summary: SemanticSummaryMask) {
    for bit in [
        SEMANTIC_SUMMARY_HAS_ZERO_READ_BINDING,
        SEMANTIC_SUMMARY_HAS_ZERO_VALUE_READ_BINDING,
        SEMANTIC_SUMMARY_HAS_SINGLE_READ_BINDING,
        SEMANTIC_SUMMARY_HAS_UNBOUND_NAME,
        SEMANTIC_SUMMARY_HAS_ALT_DECL_BINDING,
        SEMANTIC_SUMMARY_HAS_SHADOWED_BINDING,
        SEMANTIC_SUMMARY_HAS_WRITE_WITHOUT_READ,
        SEMANTIC_SUMMARY_HAS_UNREACHABLE_FLOW,
        SEMANTIC_SUMMARY_HAS_IMPLICIT_RETURN,
    ] {
        assert_eq!(summary & bit, bit, "expected bit {bit:?}");
    }
}

impl<T: SyntaxTreeServicePort> TreeWalkServicePort for BindingAuditWalk<'_, T> {
    fn run(&mut self) -> Result<(), WalkError> {
        let mut preorder = Vec::new();
        let mut stack = vec![self.1.root()];
        let mut children = NodeList(Vec::new());
        while let Some(node) = stack.pop() {
            preorder.push(node);
            children.0.clear();
            self.1.children(node, &mut children);
            for child in children.0.iter().rev().copied() {
                stack.push(child);
            }
        }
        let filters = [
            BindingNodeFilter::ZeroRead,
            BindingNodeFilter::ZeroValueRead,
            BindingNodeFilter::SingleRead,
            BindingNodeFilter::Unbound,
            BindingNodeFilter::AlternativeDeclarations,
            BindingNodeFilter::Shadowed,
            BindingNodeFilter::WriteWithoutRead,
            BindingNodeFilter::AllBindings,
        ];
        let mut indexed = NodeList(Vec::new());
        let mut expected = Vec::new();
        for filter in filters {
            expected.clear();
            for &node in &preorder {
                if node_matches_filter(self.1, node, filter)? {
                    expected.push(node);
                }
            }
            self.1.binding_nodes(filter, &mut indexed);
            assert!(
                indexed.0 == expected,
                "mismatch for filter {filter:?}: got {} nodes, expected {}",
                indexed.0.len(),
                expected.len()
            );
        }
        let FileSemanticSummary::Supported(summary) = self.1.semantic_summary() else {
            panic!("TypeScript must support semantic_summary");
        };
        assert_ts_summary_bits(summary);
        self.0.checked = true;
        Ok(())
    }
}

fn open_audit<P, C>(
    provider: &P,
    consumer: &mut C,
    storage: &mut P::Storage,
    file: NameText<'_>,
    source: ByteSlice<'_>,
) -> Result<SyntaxAcceptance, WalkError>
where
    P: SyntaxTreeProviderServicePort,
    C: TreeConsumerServicePort,
{
    let mut session = P::Session::from((
        provider,
        TreeSessionContext {
            consumer: consumer,
            storage: storage,
        },
    ));
    session.open_tree(file, source)
}

fn run_binding_nodes_and_summary_audit() -> Result<Value, Failure> {
    let cfg_builds = Arc::new(AtomicUsize::new(0_usize));
    let kit = CfgCountingKit {
        cfg_builds: Arc::clone(&cfg_builds),
    };
    let provider = crate::factory::new(kit);
    let src = concat!(
        "const outer = 1;\n",
        "const typeOnly = 10;\n",
        "type T = typeof typeOnly;\n",
        "export function f(unused: number, single: number): T {\n",
        "    var alt = 1;\n",
        "    var alt = 2;\n",
        "    let writtenOnly = 1;\n",
        "    writtenOnly = 2;\n",
        "    const outer = single + alt;\n",
        "    return outer + unknownGlobal;\n",
        "}\n",
    );
    let mut storage = provider.storage();
    let mut consumer = BindingAuditConsumer { checked: false };
    let status = open_audit(
        &provider,
        &mut consumer,
        &mut storage,
        NameText::from("audit.ts"),
        ByteSlice::from(src.as_bytes()),
    )?;
    assert_eq!(status, SyntaxAcceptance::Accepted);
    assert!(consumer.checked);
    assert_eq!(
        cfg_builds.load(Ordering::Relaxed),
        0_usize,
        "semantic_summary and binding_nodes must never eagerly construct oxc_cfg"
    );
    Ok("audit_ok")
}

/// Telemetry probe and binding-node index audit cases.
const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("provider_invariants_with_probe"),
        word: Word::Succeeds,
        input: || run_provider_invariants_with_probe,
        expect: Expect::Value("probe_ok"),
    },
    Case {
        name: CaseName(
            "typescript_binding_nodes_and_semantic_summary_match_full_ast_scan_without_cfg",
        ),
        word: Word::Succeeds,
        input: || run_binding_nodes_and_summary_audit,
        expect: Expect::Value("audit_ok"),
    },
];

#[test]
fn succeeds() {
    cases::run(CASES, Word::Succeeds, |input| input());
}
