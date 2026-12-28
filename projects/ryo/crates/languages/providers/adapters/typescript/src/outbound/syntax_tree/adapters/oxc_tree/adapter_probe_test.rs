//! Deterministic laziness and bounded-storage telemetry probe test for `oxc_tree`.

use super::constants::{
    ACCESS_COUNTS_RETAIN_CAP, ALLOCATOR_RETAIN_BYTES, FLOW_REGIONS_RETAIN_CAP,
    PURE_CACHE_RETAIN_CAP, REGEX_CACHE_RETAIN_CAP, TEXT_SCRATCH_RETAIN_BYTES,
    TOKEN_SCRATCH_RETAIN_CAP,
};
use super::types::{
    AccessCount, CachedPattern, ContextRange, NodeIdx, NodeKey, OxcExpressionEffect, OxcSpanBounds,
    OxcTreeStorage, TriviaEntry,
};
use crate::outbound::syntax_tree::interface::SyntaxTreeOutboundPort;
use core::sync::atomic::{AtomicUsize, Ordering};
use oxc_allocator::Address;
use ryo_language::author::concepts::decoded::interface::DecodedServicePort;
use ryo_language::author::concepts::decoded::types::{DecodedText, FloatBits, FloatBuffer};
use ryo_language::author::concepts::element_reads::types::Elements;
use ryo_language::author::types::ByteSlice;
use ryo_language::connection::concepts::vocabulary::types::WalkVocabulary;
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::syntax_stream::schema::{BindingState, FlowRegion, SyntaxValue};
use ryo_language::walk::concepts::syntax_tree::interface::{
    LexicalFileServicePort, SyntaxTreeServicePort,
};
use ryo_language::walk::concepts::syntax_tree::schema::{
    BindingNodeFilter, FileSemanticSummary, SemanticEdge, SemanticSummaryMask,
};
use ryo_language::walk::concepts::syntax_tree_provider::contract::{
    ProviderContractSpec, ProviderTelemetryProbe, StorageTelemetry,
    check_provider_invariants_with_probe,
};
use ryo_language::walk::concepts::syntax_tree_provider::interface::{
    ProviderCapabilities, SyntaxTreeProviderServicePort, SyntaxTreeSessionServicePort,
};
use ryo_language::walk::concepts::tree_consumer::interface::{
    TreeConsumerServicePort, TreeWalkServicePort,
};
use ryo_language::{
    ByteSpan, Flag, Instruments, MeasurementCount, NameText, OutcomeName, PointName, Position,
    PropertyId, SyntaxAcceptance, SyntaxProperty,
};
use std::sync::Arc;

#[derive(Clone, Copy)]
struct ProbeDecoder;

impl DecodedServicePort for ProbeDecoder {
    fn exact_digits(&self, _: NameText<'_>, _: FloatBits) -> Flag {
        Flag::Raised
    }

    fn binary64_text<'b>(&self, _: FloatBits, _: &'b mut FloatBuffer) -> NameText<'b> {
        NameText::from("0")
    }

    fn decoded_at<'e>(&self, _: &'e Elements, _: Position) -> DecodedText<'e> {
        DecodedText::Unrecorded
    }

    fn property_at<'e>(&self, _: &'e Elements, _: Position, _: PropertyId) -> DecodedText<'e> {
        DecodedText::Unrecorded
    }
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
    From<(&'a OxcAdapterProvider<P>, &'a mut C, &'a mut P::Storage)> for OxcProbeSession<'a, P, C>
{
    fn from(
        (provider, consumer, storage): (&'a OxcAdapterProvider<P>, &'a mut C, &'a mut P::Storage),
    ) -> Self {
        Self(P::Session::from((&provider.0, consumer, storage)))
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

    fn provider_identity(&self) -> String {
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
        .saturating_add(sc.text_scratch.capacity())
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

#[test]
fn provider_invariants_with_probe() {
    let lazy_calls = Arc::new(AtomicUsize::new(0_usize));
    let adapter = super::adapter::SyntaxTreeOxcTreeAdapter::new(
        LazyCountingKit(Arc::clone(&lazy_calls)),
        ProbeDecoder,
    );
    let provider = OxcAdapterProvider(adapter);
    let probe = OxcStorageProbe {
        lazy_calls,
        cap_bytes: storage_cap_bytes(),
    };
    check_provider_invariants_with_probe(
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

struct NoopLex;

impl<'a, T> From<(&'a mut BindingAuditConsumer, &'a T)> for BindingAuditWalk<'a, T> {
    fn from((consumer, tree): (&'a mut BindingAuditConsumer, &'a T)) -> Self {
        Self(consumer, tree)
    }
}

impl<'a, L> From<(&'a mut BindingAuditConsumer, &'a L)> for NoopLex {
    fn from((_, _): (&'a mut BindingAuditConsumer, &'a L)) -> Self {
        Self
    }
}

impl TreeWalkServicePort for NoopLex {
    fn run(&mut self) -> Result<(), WalkError> {
        Ok(())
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
        SemanticSummaryMask::HAS_ZERO_READ_BINDING,
        SemanticSummaryMask::HAS_ZERO_VALUE_READ_BINDING,
        SemanticSummaryMask::HAS_SINGLE_READ_BINDING,
        SemanticSummaryMask::HAS_UNBOUND_NAME,
        SemanticSummaryMask::HAS_ALT_DECL_BINDING,
        SemanticSummaryMask::HAS_SHADOWED_BINDING,
        SemanticSummaryMask::HAS_WRITE_WITHOUT_READ,
        SemanticSummaryMask::HAS_UNREACHABLE_FLOW,
        SemanticSummaryMask::HAS_IMPLICIT_RETURN,
    ] {
        assert_eq!(summary.contains(bit), Flag::Raised, "expected bit {bit:?}");
    }
}

impl<T: SyntaxTreeServicePort> TreeWalkServicePort for BindingAuditWalk<'_, T> {
    fn run(&mut self) -> Result<(), WalkError> {
        let mut preorder = Vec::new();
        let mut stack = vec![self.1.root()];
        let mut children = Vec::new();
        while let Some(node) = stack.pop() {
            preorder.push(node);
            children.clear();
            self.1.children(node, &mut children);
            for child in children.iter().rev().copied() {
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
        let mut indexed = Vec::new();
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
                indexed == expected,
                "mismatch for filter {filter:?}: got {} nodes, expected {}",
                indexed.len(),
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

#[test]
fn typescript_binding_nodes_and_semantic_summary_match_full_ast_scan_without_cfg() {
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
    )
    .expect("open audit.ts");
    assert_eq!(status, SyntaxAcceptance::Accepted);
    assert!(consumer.checked);
    assert_eq!(
        cfg_builds.load(Ordering::Relaxed),
        0_usize,
        "semantic_summary and binding_nodes must never eagerly construct oxc_cfg"
    );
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
    let mut session = P::Session::from((provider, consumer, storage));
    session.open_tree(file, source)
}
