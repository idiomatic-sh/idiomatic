//! Audit and telemetry probe tests for Go `binding_nodes`, `semantic_summary`, and bounded storage.

use super::super::super::constants::{
    BINDING_EXTRA_DECLS_RETAIN_CAP, BINDING_OCCURRENCES_RETAIN_CAP, BINDING_SCOPES_RETAIN_CAP,
    BINDING_STACK_RETAIN_CAP, BINDING_SYMBOLS_RETAIN_CAP, COMMENTS_RETAIN_CAP,
};
use super::super::super::factory as ts_go_factory;
use super::super::super::types::TsGoStorage;
use crate::cases::{self, Case, CaseName, Expect, Word};
use crate::fixtures::contract::QuietKit;
use crate::outbound::syntax_tree::interface::SyntaxTreeOutboundPort;
use core::sync::atomic::{AtomicUsize, Ordering};
use ryo_language::ProviderCapabilities;
use ryo_language::connection::concepts::vocabulary::constants::EMPTY_WALK_VOCABULARY;
use ryo_language::author::types::ByteSlice;
use ryo_language::connection::concepts::vocabulary::types::WalkVocabulary;
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::lexical_file::interface::LexicalFileServicePort;
use ryo_language::walk::concepts::syntax_stream::schema::{BindingState, SyntaxValue};
use ryo_language::walk::concepts::syntax_tree::interface::SyntaxTreeServicePort;
use ryo_language::walk::concepts::syntax_tree::interface_test::NoopLexicalWalk;
use ryo_language::walk::concepts::syntax_tree::schema::{
    BindingNodeFilter, FileSemanticSummary, NodeList, SEMANTIC_SUMMARY_HAS_ALT_DECL_BINDING,
    SEMANTIC_SUMMARY_HAS_IMPLICIT_RETURN, SEMANTIC_SUMMARY_HAS_SHADOWED_BINDING,
    SEMANTIC_SUMMARY_HAS_SINGLE_READ_BINDING, SEMANTIC_SUMMARY_HAS_UNBOUND_NAME,
    SEMANTIC_SUMMARY_HAS_UNREACHABLE_FLOW, SEMANTIC_SUMMARY_HAS_WRITE_WITHOUT_READ,
    SEMANTIC_SUMMARY_HAS_ZERO_READ_BINDING, SEMANTIC_SUMMARY_HAS_ZERO_VALUE_READ_BINDING,
    SemanticEdge, SemanticSummaryMask,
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
    ByteSpan, Flag, Instruments, MeasurementCount, NameText, OutcomeName, PointName,
    SyntaxAcceptance, SyntaxProperty,
};
use ryo_parser_go::MAX_RETAINED_CAPACITY;
use std::sync::Arc;
use ryo_language::walk::concepts::lexical_scope::interface_test::NoopLexicalScopeService;
use ryo_language::walk::concepts::tree_consumer::interface_test::TestFlatTreeValidator;

#[derive(Clone)]
struct LazyCountingKit(Arc<AtomicUsize>);

impl Instruments for LazyCountingKit {
    type Start = ();

    fn enter(&self, point: PointName) -> Self::Start {
        let leaf = <&str>::from(point).rsplit('.').next();
        if matches!(leaf, Some("comments" | "bindings" | "qualified")) {
            let prev = self.0.fetch_add(1_usize, Ordering::Relaxed);
            assert!(prev < usize::MAX);
        }
    }

    fn leave(&self, (): Self::Start, _: &[MeasurementCount]) {}

    fn outcome(&self, _: PointName, _: OutcomeName) {}
}

struct GoAdapterProvider<P>(P);

struct GoProbeSession<'a, P: SyntaxTreeOutboundPort, C: TreeConsumerServicePort + 'a>(
    P::Session<'a, C>,
);

impl<'a, P: SyntaxTreeOutboundPort, C: TreeConsumerServicePort + 'a>
    From<(
        &'a GoAdapterProvider<P>,
        TreeSessionContext<'a, C, P::Storage>,
    )> for GoProbeSession<'a, P, C>
{
    fn from(
        (provider, context): (
            &'a GoAdapterProvider<P>,
            TreeSessionContext<'a, C, P::Storage>,
        ),
    ) -> Self {
        Self(P::Session::from((
            &provider.0,
            TreeSessionContext {
                consumer: context.consumer,
                storage: context.storage,
            },
        )))
    }
}

impl<P: SyntaxTreeOutboundPort, C: TreeConsumerServicePort> SyntaxTreeSessionServicePort
    for GoProbeSession<'_, P, C>
{
    fn open_tree(
        &mut self,
        file: NameText<'_>,
        source: ByteSlice<'_>,
    ) -> Result<SyntaxAcceptance, WalkError> {
        self.0.open_tree(file, source)
    }
}

impl<P: SyntaxTreeOutboundPort> SyntaxTreeProviderServicePort for GoAdapterProvider<P> {
    type Storage = P::Storage;

    fn storage(&self) -> Self::Storage {
        self.0.storage()
    }

    fn grammar(&self) -> WalkVocabulary {
        let mut vocab = EMPTY_WALK_VOCABULARY;
        vocab.kinds.0.push(NameText::from("source-file"));
        vocab
    }

    fn capabilities(&self) -> ProviderCapabilities {
        self.0.capabilities()
    }

    fn provider_identity(&self) -> ProviderIdentity {
        ProviderIdentity::from(self.0.provider_identity())
    }

    type Session<'a, C: TreeConsumerServicePort + 'a>
        = GoProbeSession<'a, P, C>
    where
        Self: 'a;
}

struct GoStorageProbe {
    lazy_calls: Arc<AtomicUsize>,
    cap_bytes: usize,
}

impl ProviderTelemetryProbe<TsGoStorage> for GoStorageProbe {
    fn sample(&self, storage: &TsGoStorage) -> StorageTelemetry {
        let b = &storage.bindings;
        let retained_bytes = usize::from(storage.parser.retained_capacity())
            .saturating_add(b.symbols.capacity())
            .saturating_add(b.occurrences.capacity())
            .saturating_add(b.scope_by_node.capacity())
            .saturating_add(b.extra_decls.capacity())
            .saturating_add(b.scope_stack.capacity())
            .saturating_add(b.undo_marks.capacity())
            .saturating_add(storage.comments.capacity());
        StorageTelemetry {
            retained_bytes,
            lazy_pass_calls: self.lazy_calls.load(Ordering::Relaxed),
        }
    }

    fn max_retained_after_tiny(&self) -> usize {
        self.cap_bytes
    }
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
    type Scopes = NoopLexicalScopeService;
    fn lexical_scopes(&self) -> Self::Scopes {
        NoopLexicalScopeService
    }
    type FlatTreeValidator = TestFlatTreeValidator;
    fn flat_tree_validator(&self) -> Self::FlatTreeValidator {
        TestFlatTreeValidator
    }

    fn finish_unreported(&mut self) {}
    fn syntax_diagnostic(&mut self, _span: ByteSpan) {}
    type Walk<'a, T: SyntaxTreeServicePort + 'a>
        = BindingAuditWalk<'a, T>
    where
        Self: 'a;
    type LexicalWalk<'a, L: LexicalFileServicePort + 'a>
        = NoopLexicalWalk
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

fn assert_go_summary_bits(summary: SemanticSummaryMask) {
    for bit in [
        SEMANTIC_SUMMARY_HAS_ZERO_READ_BINDING,
        SEMANTIC_SUMMARY_HAS_ZERO_VALUE_READ_BINDING,
        SEMANTIC_SUMMARY_HAS_SINGLE_READ_BINDING,
        SEMANTIC_SUMMARY_HAS_UNBOUND_NAME,
        SEMANTIC_SUMMARY_HAS_ALT_DECL_BINDING,
        SEMANTIC_SUMMARY_HAS_SHADOWED_BINDING,
        SEMANTIC_SUMMARY_HAS_WRITE_WITHOUT_READ,
    ] {
        assert_eq!(summary.0 & bit.0, bit.0, "expected bit {bit:?}");
    }
    assert_ne!(
        summary.0 & SEMANTIC_SUMMARY_HAS_UNREACHABLE_FLOW.0,
        SEMANTIC_SUMMARY_HAS_UNREACHABLE_FLOW.0
    );
    assert_ne!(
        summary.0 & SEMANTIC_SUMMARY_HAS_IMPLICIT_RETURN.0,
        SEMANTIC_SUMMARY_HAS_IMPLICIT_RETURN.0
    );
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
            panic!("Go must support semantic_summary");
        };
        assert_go_summary_bits(summary);
        self.0.checked = true;
        Ok(())
    }
}

fn open_audit<P, C>(
    adapter: &P,
    consumer: &mut C,
    storage: &mut P::Storage,
    source: &[u8],
) -> Result<SyntaxAcceptance, WalkError>
where
    P: SyntaxTreeOutboundPort,
    C: TreeConsumerServicePort,
{
    let mut session = P::Session::from((adapter, TreeSessionContext { consumer, storage }));
    session.open_tree(NameText::from("audit.go"), ByteSlice::from(source))
}

#[derive(Clone, Copy)]
enum Scenario {
    BindingAudit,
    ProbedLazinessAndStorage,
}

type Input = Scenario;
type Value = &'static str;
type Failure = WalkError;

const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("go_binding_nodes_and_semantic_summary_match_full_ast_scan"),
        word: Word::Succeeds,
        input: || Scenario::BindingAudit,
        expect: Expect::Value("audit_ok"),
    },
    Case {
        name: CaseName("go_adapter_satisfies_probed_laziness_and_bounded_storage"),
        word: Word::Succeeds,
        input: || Scenario::ProbedLazinessAndStorage,
        expect: Expect::Value("probe_ok"),
    },
];

fn subject(scenario: Input) -> Result<Value, Failure> {
    match scenario {
        Scenario::BindingAudit => {
            let src = concat!(
                "package p\n",
                "func init() {}\n",
                "func init() {}\n",
                "func f(unused int, single int) int {\n",
                "    writtenOnly := 1\n",
                "    writtenOnly = 2\n",
                "    {\n",
                "        single := 9\n",
                "        _ = single\n",
                "    }\n",
                "    return single + unknownGlobal\n",
                "}\n",
            );
            let adapter = ts_go_factory::new(QuietKit);
            let mut storage = adapter.storage();
            let mut consumer = BindingAuditConsumer { checked: false };
            let status = open_audit(&adapter, &mut consumer, &mut storage, src.as_bytes())?;
            assert_eq!(status, SyntaxAcceptance::Accepted);
            assert!(consumer.checked);
            Ok("audit_ok")
        }
        Scenario::ProbedLazinessAndStorage => {
            let lazy_calls = Arc::new(AtomicUsize::new(0_usize));
            let kit = LazyCountingKit(Arc::clone(&lazy_calls));
            let adapter = ts_go_factory::new(kit);
            let provider = GoAdapterProvider(adapter);
            let cap_bytes = MAX_RETAINED_CAPACITY
                .saturating_add(BINDING_SYMBOLS_RETAIN_CAP)
                .saturating_add(BINDING_OCCURRENCES_RETAIN_CAP.saturating_mul(2_usize))
                .saturating_add(BINDING_SCOPES_RETAIN_CAP.saturating_mul(2_usize))
                .saturating_add(BINDING_EXTRA_DECLS_RETAIN_CAP)
                .saturating_add(BINDING_STACK_RETAIN_CAP.saturating_mul(2_usize))
                .saturating_add(COMMENTS_RETAIN_CAP);
            let probe = GoStorageProbe {
                lazy_calls,
                cap_bytes,
            };
            provider_contract::check_provider_invariants_with_probe(
                &provider,
                ProviderContractSpec {
                    file: "main.go",
                    tiny: "package main\n",
                    prefix: "package main\nfunc main() {\n",
                    unit: "\t// note\n\t{ x := 42; _ = x }\n",
                    separator: "\n",
                    suffix: "}\n",
                },
                &probe,
            );
            Ok("probe_ok")
        }
    }
}

#[test]
fn succeeds() {
    cases::run(CASES, Word::Succeeds, subject);
}
