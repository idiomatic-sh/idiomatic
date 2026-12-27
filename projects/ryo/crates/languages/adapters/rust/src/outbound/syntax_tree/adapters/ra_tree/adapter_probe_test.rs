//! Deterministic laziness and bounded-storage telemetry probe test for Rust `ra_tree`.

use super::constants::REPAIRED_SOFT_CAP;
use super::types::RaTreeStorage;
use crate::outbound::syntax_tree::interface::SyntaxTreeOutboundPort;
use core::sync::atomic::{AtomicUsize, Ordering};
use ryo_language::author::types::ByteSlice;
use ryo_language::connection::concepts::vocabulary::types::WalkVocabulary;
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::lexical_scope::factory as lexical_scope_factory;
use ryo_language::walk::concepts::syntax_stream::schema::{BindingState, SyntaxValue};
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
    ByteSpan, Flag, Instruments, MeasurementCount, NameText, OutcomeName, PointName,
    SyntaxAcceptance, SyntaxProperty,
};
use std::sync::Arc;

#[derive(Clone)]
struct LazyCountingKit(Arc<AtomicUsize>);

impl Instruments for LazyCountingKit {
    type Start = ();

    fn enter(&self, point: PointName) -> Self::Start {
        let leaf = <&str>::from(point).rsplit('.').next();
        if matches!(leaf, Some("comments" | "bindings" | "directives")) {
            let prev = self.0.fetch_add(1_usize, Ordering::Relaxed);
            assert!(prev < usize::MAX);
        }
    }

    fn leave(&self, (): Self::Start, _: &[MeasurementCount]) {}

    fn outcome(&self, _: PointName, _: OutcomeName) {}
}

struct RustAdapterProvider<P>(P);

struct RustProbeSession<'a, P: SyntaxTreeOutboundPort, C: TreeConsumerServicePort + 'a>(
    P::Session<'a, C>,
);

impl<'a, P: SyntaxTreeOutboundPort, C: TreeConsumerServicePort + 'a>
    From<(&'a RustAdapterProvider<P>, &'a mut C, &'a mut P::Storage)>
    for RustProbeSession<'a, P, C>
{
    fn from(
        (provider, consumer, storage): (&'a RustAdapterProvider<P>, &'a mut C, &'a mut P::Storage),
    ) -> Self {
        Self(P::Session::from((&provider.0, consumer, storage)))
    }
}

impl<P: SyntaxTreeOutboundPort, C: TreeConsumerServicePort> SyntaxTreeSessionServicePort
    for RustProbeSession<'_, P, C>
{
    fn open_tree(
        &mut self,
        file: NameText<'_>,
        source: ByteSlice<'_>,
    ) -> Result<SyntaxAcceptance, WalkError> {
        self.0.open_tree(file, source)
    }
}

impl<P: SyntaxTreeOutboundPort> SyntaxTreeProviderServicePort for RustAdapterProvider<P> {
    type Storage = P::Storage;

    fn storage(&self) -> Self::Storage {
        self.0.storage()
    }

    fn grammar(&self) -> WalkVocabulary {
        let mut vocab = WalkVocabulary::empty();
        vocab.kinds.0.push(NameText::from("source-file"));
        vocab
    }

    fn capabilities(&self) -> ProviderCapabilities {
        self.0.capabilities()
    }

    fn provider_identity(&self) -> String {
        self.0.provider_identity()
    }

    type Session<'a, C: TreeConsumerServicePort + 'a>
        = RustProbeSession<'a, P, C>
    where
        Self: 'a;
}

struct RustStorageProbe {
    lazy_calls: Arc<AtomicUsize>,
}

impl ProviderTelemetryProbe<RaTreeStorage> for RustStorageProbe {
    fn sample(&self, storage: &RaTreeStorage) -> StorageTelemetry {
        StorageTelemetry {
            retained_bytes: storage.repaired.0.capacity(),
            lazy_pass_calls: self.lazy_calls.load(Ordering::Relaxed),
        }
    }

    fn max_retained_after_tiny(&self) -> usize {
        REPAIRED_SOFT_CAP
    }
}

#[test]
fn rust_adapter_satisfies_probed_laziness_and_bounded_storage() {
    let lazy_calls = Arc::new(AtomicUsize::new(0_usize));
    let kit = LazyCountingKit(Arc::clone(&lazy_calls));
    let labels = crate::domain::labels::factory::new(kit.clone());
    let fields = crate::domain::fields::factory::new(kit.clone(), labels);
    let adapter = super::adapter::SyntaxTreeRaTreeAdapter::new(
        kit,
        fields,
        |scope_kit: LazyCountingKit, root_span: ByteSpan| {
            lexical_scope_factory::new(scope_kit, root_span)
        },
    );
    let provider = RustAdapterProvider(adapter);
    let probe = RustStorageProbe { lazy_calls };
    check_provider_invariants_with_probe(
        &provider,
        ProviderContractSpec {
            file: "main.rs",
            tiny: "fn main() {}\n",
            prefix: "fn main() {\n",
            unit: "    // note\n    { let x = 42; let _y = x + 1; }\n",
            separator: "\n",
            suffix: "}\n",
        },
        &probe,
    );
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
    fn from((_consumer, _lexical): (&'a mut BindingAuditConsumer, &'a L)) -> Self {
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
            panic!("Rust must support semantic_summary");
        };
        for bit in [
            SemanticSummaryMask::HAS_ZERO_READ_BINDING,
            SemanticSummaryMask::HAS_ZERO_VALUE_READ_BINDING,
            SemanticSummaryMask::HAS_SINGLE_READ_BINDING,
            SemanticSummaryMask::HAS_UNBOUND_NAME,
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
        self.0.checked = true;
        Ok(())
    }
}

#[test]
fn rust_binding_nodes_and_semantic_summary_match_full_ast_scan() {
    let src = concat!(
        "fn f(unused: i32, single: i32) -> i32 {\n",
        "    let mut written_only = 1;\n",
        "    written_only = 2;\n",
        "    let single = single + 1;\n",
        "    single + external_sym\n",
        "}\n",
    );
    let provider = crate::factory::new(crate::fixtures::contract::QuietKit);
    let mut storage = provider.storage();
    let mut consumer = BindingAuditConsumer { checked: false };
    let status = open_audit(
        &provider,
        &mut consumer,
        &mut storage,
        NameText::from("audit.rs"),
        ByteSlice::from(src.as_bytes()),
    )
    .expect("open audit.rs");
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
