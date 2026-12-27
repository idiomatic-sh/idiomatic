//! Deterministic laziness and bounded-storage telemetry probe test for `ruff_tree`.

use super::adapter::SyntaxTreeRuffTreeAdapter;
use super::constants::{
    CHILD_SPANS_SOFT_CAP, TARGET_RENDER_BUF_SOFT_CAP, TEXT_SCRATCH_SOFT_CAP, TOKEN_CSR_SOFT_CAP,
    TOKEN_MERGED_SOFT_CAP,
};
use super::passes::binding_target::{BindingTargetScratch, BindingTargetTable};
use super::passes::locate::LocateScratch;
use super::passes::semantic::PySemantic;
use super::types::{MaskedTokenSpan, RuffTreeStorage};
use crate::outbound::syntax_tree::interface::SyntaxTreeOutboundPort;
use crate::settings::Settings;
use core::sync::atomic::{AtomicUsize, Ordering};
use ryo_language::author::types::ByteSlice;
use ryo_language::connection::concepts::vocabulary::types::WalkVocabulary;
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::syntax_stream::schema::{BindingState, SyntaxValue};
use ryo_language::walk::concepts::syntax_tree::interface::{
    LexicalFileServicePort, SyntaxTreeServicePort,
};
use ryo_language::walk::concepts::syntax_tree::schema::{
    BindingNodeFilter, FactBytesMatch, FileSemanticSummary, SemanticEdge, SemanticSummaryMask,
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
    ByteSpan, Flag, Instruments, MeasurementCount, NameText, OutcomeName, PointName,
    SyntaxAcceptance, SyntaxProperty,
};
use std::fmt::Write as _;
use std::sync::Arc;

#[derive(Clone)]
struct LazyCountingKit {
    lazy_total: Arc<AtomicUsize>,
    semantic_runs: Arc<AtomicUsize>,
    comment_scans: Arc<AtomicUsize>,
}

impl LazyCountingKit {
    fn new() -> Self {
        Self {
            lazy_total: Arc::new(AtomicUsize::new(0_usize)),
            semantic_runs: Arc::new(AtomicUsize::new(0_usize)),
            comment_scans: Arc::new(AtomicUsize::new(0_usize)),
        }
    }
}

impl Instruments for LazyCountingKit {
    type Start = ();

    fn enter(&self, point: PointName) -> Self::Start {
        let leaf = <&str>::from(point).rsplit('.').next();
        match leaf {
            Some("comments") => {
                let prev_c = self.comment_scans.fetch_add(1_usize, Ordering::Relaxed);
                let prev_l = self.lazy_total.fetch_add(1_usize, Ordering::Relaxed);
                assert!(prev_c < usize::MAX && prev_l < usize::MAX);
            }
            Some("semantic") => {
                let prev_s = self.semantic_runs.fetch_add(1_usize, Ordering::Relaxed);
                let prev_l = self.lazy_total.fetch_add(1_usize, Ordering::Relaxed);
                assert!(prev_s < usize::MAX && prev_l < usize::MAX);
            }
            _ => {}
        }
    }

    fn leave(&self, (): Self::Start, _: &[MeasurementCount]) {}

    fn outcome(&self, _: PointName, _: OutcomeName) {}
}

struct PythonAdapterProvider<P>(P);

struct PythonProbeSession<'a, P: SyntaxTreeOutboundPort, C: TreeConsumerServicePort + 'a>(
    P::Session<'a, C>,
);

impl<'a, P: SyntaxTreeOutboundPort, C: TreeConsumerServicePort + 'a>
    From<(&'a PythonAdapterProvider<P>, &'a mut C, &'a mut P::Storage)>
    for PythonProbeSession<'a, P, C>
{
    fn from(
        (provider, consumer, storage): (
            &'a PythonAdapterProvider<P>,
            &'a mut C,
            &'a mut P::Storage,
        ),
    ) -> Self {
        Self(P::Session::from((&provider.0, consumer, storage)))
    }
}

impl<P: SyntaxTreeOutboundPort, C: TreeConsumerServicePort> SyntaxTreeSessionServicePort
    for PythonProbeSession<'_, P, C>
{
    fn open_tree(
        &mut self,
        file: NameText<'_>,
        source: ByteSlice<'_>,
    ) -> Result<SyntaxAcceptance, WalkError> {
        self.0.open_tree(file, source)
    }
}

impl<P: SyntaxTreeOutboundPort> SyntaxTreeProviderServicePort for PythonAdapterProvider<P> {
    type Storage = P::Storage;

    fn storage(&self) -> Self::Storage {
        self.0.storage()
    }

    fn grammar(&self) -> WalkVocabulary {
        let mut vocab = WalkVocabulary::empty();
        vocab.kinds.0.push(NameText::from("module"));
        vocab
    }

    fn capabilities(&self) -> ProviderCapabilities {
        self.0.capabilities()
    }

    fn provider_identity(&self) -> String {
        self.0.provider_identity()
    }

    type Session<'a, C: TreeConsumerServicePort + 'a>
        = PythonProbeSession<'a, P, C>
    where
        Self: 'a;
}

/// Measure retained heap capacity across all reusable buffers in [`RuffTreeStorage`].
fn measure_storage_bytes(storage: &RuffTreeStorage) -> usize {
    let tok = &storage.token_scratch;
    tok.child_spans
        .capacity()
        .saturating_mul(size_of::<ByteSpan>())
        .saturating_add(
            tok.merged_spans
                .capacity()
                .saturating_mul(size_of::<MaskedTokenSpan>()),
        )
        .saturating_add(tok.csr_offsets.capacity().saturating_mul(size_of::<u32>()))
        .saturating_add(
            tok.csr_spans
                .capacity()
                .saturating_mul(size_of::<MaskedTokenSpan>()),
        )
        .saturating_add(storage.semantic.retained_capacity_bytes())
        .saturating_add(storage.binding_targets.retained_capacity_bytes())
        .saturating_add(storage.binding_target_scratch.retained_capacity_bytes())
        .saturating_add(storage.locate_scratch.retained_capacity_bytes())
        .saturating_add(storage.target_render_buf.capacity())
        .saturating_add(storage.text_scratch.capacity())
}

/// Upper bound on retained [`RuffTreeStorage`] bytes derived directly from the adapter's soft caps.
const fn storage_cap_bytes() -> usize {
    CHILD_SPANS_SOFT_CAP
        .saturating_mul(size_of::<ByteSpan>())
        .saturating_add(TOKEN_MERGED_SOFT_CAP.saturating_mul(size_of::<MaskedTokenSpan>()))
        .saturating_add(257_usize.saturating_mul(size_of::<u32>()))
        .saturating_add(TOKEN_CSR_SOFT_CAP.saturating_mul(size_of::<MaskedTokenSpan>()))
        .saturating_add(PySemantic::soft_cap_bytes())
        .saturating_add(BindingTargetTable::soft_cap_bytes())
        .saturating_add(BindingTargetScratch::soft_cap_bytes())
        .saturating_add(LocateScratch::soft_cap_bytes())
        .saturating_add(TARGET_RENDER_BUF_SOFT_CAP)
        .saturating_add(TEXT_SCRATCH_SOFT_CAP)
}

struct PythonStorageProbe {
    lazy_calls: Arc<AtomicUsize>,
    cap_bytes: usize,
}

impl ProviderTelemetryProbe<RuffTreeStorage> for PythonStorageProbe {
    fn sample(&self, storage: &RuffTreeStorage) -> StorageTelemetry {
        StorageTelemetry {
            retained_bytes: measure_storage_bytes(storage),
            lazy_pass_calls: self.lazy_calls.load(Ordering::Relaxed),
        }
    }

    fn max_retained_after_tiny(&self) -> usize {
        self.cap_bytes
    }
}

struct SemanticQueryConsumer {
    hits: usize,
}

struct SemanticQueryWalk<'a, T>(&'a mut SemanticQueryConsumer, &'a T);

impl<'a, T> From<(&'a mut SemanticQueryConsumer, &'a T)> for SemanticQueryWalk<'a, T> {
    fn from((consumer, tree): (&'a mut SemanticQueryConsumer, &'a T)) -> Self {
        Self(consumer, tree)
    }
}

struct NoopLex;

impl<'a, C, L> From<(&'a mut C, &'a L)> for NoopLex {
    fn from((_consumer, _lexical): (&'a mut C, &'a L)) -> Self {
        Self
    }
}

impl TreeWalkServicePort for NoopLex {
    fn run(&mut self) -> Result<(), WalkError> {
        Ok(())
    }
}

impl TreeConsumerServicePort for SemanticQueryConsumer {
    fn finish_unreported(&mut self) {}
    fn syntax_diagnostic(&mut self, _span: ByteSpan) {}
    type Walk<'a, T: SyntaxTreeServicePort + 'a>
        = SemanticQueryWalk<'a, T>
    where
        Self: 'a;
    type LexicalWalk<'a, L: LexicalFileServicePort + 'a>
        = NoopLex
    where
        Self: 'a;
}

impl<T: SyntaxTreeServicePort> TreeWalkServicePort for SemanticQueryWalk<'_, T> {
    fn run(&mut self) -> Result<(), WalkError> {
        let mut stack = vec![self.1.root()];
        let mut kids = Vec::new();
        while let Some(node) = stack.pop() {
            let val = self.1.fact(node, SyntaxProperty::BindingState)?;
            if !matches!(val, SyntaxValue::Absent) {
                self.0.hits += 1_usize;
            }
            kids.clear();
            self.1.children(node, &mut kids);
            for &ch in kids.iter().rev() {
                stack.push(ch);
            }
        }
        Ok(())
    }
}

#[test]
fn provider_invariants_with_probe() {
    let kit = LazyCountingKit::new();
    let lazy_calls = Arc::clone(&kit.lazy_total);
    let semantic_calls = Arc::clone(&kit.semantic_runs);
    let nodes = crate::domain::node::factory::new(kit.clone());
    let adapter = SyntaxTreeRuffTreeAdapter::new(Settings::latest(), kit, nodes);
    let provider = PythonAdapterProvider(adapter);
    let cap_bytes = storage_cap_bytes();
    let probe = PythonStorageProbe {
        lazy_calls,
        cap_bytes,
    };
    check_provider_invariants_with_probe(
        &provider,
        ProviderContractSpec {
            file: "app.py",
            tiny: "x = 1\n",
            prefix: "",
            unit: "# note\nx = [1, 2, 3]\ny = len(x)\n",
            separator: "\n",
            suffix: "",
        },
        &probe,
    );
    // The standard contract runs lazy/dormancy checks (asserted dormant inside the harness), then
    // finishes with exhaustive capability consistency (1 semantic build + 1 binding_target build).
    assert_eq!(
        semantic_calls.load(Ordering::Relaxed),
        2_usize,
        "ruff_tree capability consistency runs semantic + binding_target once after dormancy checks"
    );

    // Now trigger semantic analysis on a large file (~6,000 bindings), then reuse storage on a tiny
    // file and verify lazy materialization + bounded shrink-back.
    let mut big_src = String::with_capacity(64_000_usize);
    for idx in 0_usize..2_000_usize {
        writeln!(big_src, "v{idx} = {idx}").expect("write assignment");
        writeln!(big_src, "u{idx} = v{idx}").expect("write read");
    }
    let mut storage = provider.storage();
    let mut sem_consumer = SemanticQueryConsumer { hits: 0_usize };
    let big_status = PythonProbeSession::from((&provider, &mut sem_consumer, &mut storage))
        .open_tree(
            NameText::from("big.py"),
            ByteSlice::from(big_src.as_bytes()),
        );
    assert_eq!(big_status, Ok(SyntaxAcceptance::Accepted));
    assert!(sem_consumer.hits >= 6_000_usize);
    assert_eq!(semantic_calls.load(Ordering::Relaxed), 3_usize);
    let peak_semantic = storage.semantic.retained_capacity_bytes();
    assert!(
        peak_semantic > PySemantic::soft_cap_bytes(),
        "expected large semantic file to exceed semantic soft cap before shrink (peak={peak_semantic}, cap={})",
        PySemantic::soft_cap_bytes()
    );

    // Reusing the same storage on a tiny file must reset and shrink retained capacity back <= cap.
    let mut tiny_consumer = SemanticQueryConsumer { hits: 0_usize };
    let tiny_status = PythonProbeSession::from((&provider, &mut tiny_consumer, &mut storage))
        .open_tree(
            NameText::from("tiny.py"),
            ByteSlice::from(b"x = 1\n".as_slice()),
        );
    assert_eq!(tiny_status, Ok(SyntaxAcceptance::Accepted));
    assert_eq!(semantic_calls.load(Ordering::Relaxed), 4_usize);
    let after_tiny = probe.sample(&storage).retained_bytes;
    assert!(
        after_tiny <= cap_bytes,
        "ruff_tree retained {after_tiny} bytes after large->tiny semantic reuse, exceeding cap {cap_bytes}"
    );
}

struct BindingTargetConsumer {
    /// Resolved `(fact_text)` values collected via `with_fact_bytes(BindingTarget)`.
    targets: Vec<String>,
}

struct BindingTargetWalk<'a, T>(&'a mut BindingTargetConsumer, &'a T);

impl<'a, T> From<(&'a mut BindingTargetConsumer, &'a T)> for BindingTargetWalk<'a, T> {
    fn from((consumer, tree): (&'a mut BindingTargetConsumer, &'a T)) -> Self {
        Self(consumer, tree)
    }
}

impl TreeConsumerServicePort for BindingTargetConsumer {
    fn finish_unreported(&mut self) {}
    fn syntax_diagnostic(&mut self, _span: ByteSpan) {}
    type Walk<'a, T: SyntaxTreeServicePort + 'a>
        = BindingTargetWalk<'a, T>
    where
        Self: 'a;
    type LexicalWalk<'a, L: LexicalFileServicePort + 'a>
        = NoopLex
    where
        Self: 'a;
}

impl<T: SyntaxTreeServicePort> TreeWalkServicePort for BindingTargetWalk<'_, T> {
    fn run(&mut self) -> Result<(), WalkError> {
        let mut stack = vec![self.1.root()];
        let mut kids = Vec::new();
        while let Some(node) = stack.pop() {
            if let FactBytesMatch::Found(text) =
                self.1
                    .with_fact_bytes(node, SyntaxProperty::BindingTarget, |bytes| {
                        core::str::from_utf8(bytes).map_or_else(|_| String::new(), str::to_owned)
                    })?
            {
                self.0.targets.push(text);
            }
            kids.clear();
            self.1.children(node, &mut kids);
            for &ch in kids.iter().rev() {
                stack.push(ch);
            }
        }
        Ok(())
    }
}

#[test]
fn binding_target_table_reuses_worker_storage_across_files() {
    let kit = LazyCountingKit::new();
    let semantic_calls = Arc::clone(&kit.semantic_runs);
    let nodes = crate::domain::node::factory::new(kit.clone());
    let adapter = SyntaxTreeRuffTreeAdapter::new(Settings::latest(), kit, nodes);
    let provider = PythonAdapterProvider(adapter);
    let mut storage = provider.storage();

    let src_a = b"import os\np = os.path.join\nq = p\n";
    let src_b = b"import sys\nr = sys.argv\n";

    let mut consumer_a = BindingTargetConsumer {
        targets: Vec::new(),
    };
    let status_a = PythonProbeSession::from((&provider, &mut consumer_a, &mut storage))
        .open_tree(NameText::from("a.py"), ByteSlice::from(src_a.as_slice()));
    assert_eq!(status_a, Ok(SyntaxAcceptance::Accepted));
    assert!(
        consumer_a
            .targets
            .iter()
            .any(|target| target == "os.path.join"),
        "expected os.path.join binding target in file A, got {:?}",
        consumer_a.targets
    );
    // Semantic build + lazy BindingTargetTable build are both measured under TreePoint::Semantic.
    assert_eq!(semantic_calls.load(Ordering::Relaxed), 2_usize);
    let (per_sym_ptr_a, per_sym_cap_a, texts_ptr_a, texts_cap_a) =
        storage.binding_targets.buffer_ptrs_and_caps();
    assert!(per_sym_cap_a >= 3_usize);
    assert!(texts_cap_a >= 1_usize);

    let mut consumer_b = BindingTargetConsumer {
        targets: Vec::new(),
    };
    let status_b = PythonProbeSession::from((&provider, &mut consumer_b, &mut storage))
        .open_tree(NameText::from("b.py"), ByteSlice::from(src_b.as_slice()));
    assert_eq!(status_b, Ok(SyntaxAcceptance::Accepted));
    assert!(
        consumer_b.targets.iter().any(|target| target == "sys.argv"),
        "expected sys.argv binding target in file B, got {:?}",
        consumer_b.targets
    );
    assert_eq!(semantic_calls.load(Ordering::Relaxed), 4_usize);
    // Steady-state reuse across files keeps the exact same backing heap buffers for BindingTargetTable.
    let (per_sym_ptr_b, per_sym_cap_b, texts_ptr_b, texts_cap_b) =
        storage.binding_targets.buffer_ptrs_and_caps();
    assert_eq!(per_sym_ptr_b, per_sym_ptr_a);
    assert_eq!(per_sym_cap_b, per_sym_cap_a);
    assert_eq!(texts_ptr_b, texts_ptr_a);
    assert_eq!(texts_cap_b, texts_cap_a);
    assert!(measure_storage_bytes(&storage) <= storage_cap_bytes());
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

fn assert_python_summary_bits(summary: SemanticSummaryMask) {
    for bit in [
        SemanticSummaryMask::HAS_ZERO_READ_BINDING,
        SemanticSummaryMask::HAS_ZERO_VALUE_READ_BINDING,
        SemanticSummaryMask::HAS_SINGLE_READ_BINDING,
        SemanticSummaryMask::HAS_UNBOUND_NAME,
        SemanticSummaryMask::HAS_ALT_DECL_BINDING,
        SemanticSummaryMask::HAS_SHADOWED_BINDING,
        SemanticSummaryMask::HAS_WRITE_WITHOUT_READ,
    ] {
        assert_eq!(summary.contains(bit), Flag::Raised, "expected bit {bit:?}");
    }
    assert_eq!(
        summary.contains(SemanticSummaryMask::HAS_UNREACHABLE_FLOW),
        Flag::Lowered
    );
    assert_eq!(
        summary.contains(SemanticSummaryMask::HAS_IMPLICIT_RETURN),
        Flag::Lowered
    );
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
            panic!("Python must support semantic_summary");
        };
        assert_python_summary_bits(summary);
        self.0.checked = true;
        Ok(())
    }
}

#[test]
fn python_binding_nodes_and_semantic_summary_match_full_ast_scan() {
    let src = concat!(
        "outer = 1\n",
        "def f(unused, single):\n",
        "    if single:\n",
        "        alt = 1\n",
        "    else:\n",
        "        alt = 2\n",
        "    del_only = 10\n",
        "    del del_only\n",
        "    written_only = 1\n",
        "    written_only = 2\n",
        "    outer = 9\n",
        "    return outer + alt + unknown_global\n",
    );
    let provider = crate::factory::new(crate::fixtures::contract::QuietKit, Settings::latest());
    let mut storage = provider.storage();
    let mut consumer = BindingAuditConsumer { checked: false };
    let status = open_audit(
        &provider,
        &mut consumer,
        &mut storage,
        NameText::from("audit.py"),
        ByteSlice::from(src.as_bytes()),
    )
    .expect("open audit.py");
    assert_eq!(status, SyntaxAcceptance::Accepted);
    assert!(consumer.checked);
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
