//! Unit, contract, and laziness/bounded-storage probe tests for `SyntaxTreeCssparserTreeAdapter`.

use super::adapter::{CssSessionService, SyntaxTreeCssparserTreeAdapter};
use super::constants::{
    SOFT_CAP_EXPR_DELIMS, SOFT_CAP_EXPR_KEY_BYTES, SOFT_CAP_EXPR_KEY_SLOTS, SOFT_CAP_NODES,
    SOFT_CAP_TEXT_BYTES,
};
use super::types::{CloseDelim, CssNodeRecord, CssStorage, ExprKeyScratch, OpenFrame};
use crate::cases::{self, Case, CaseName, Expect, Word};
use crate::domain::fields::types::Role;
use crate::domain::nodes::types::Node;
use crate::domain::syntax::types::{self as syntax_types, Kind};
use crate::domain::tokens::types::Token as Lexeme;
use crate::fixtures::contract::QuietKit;
use crate::outbound::syntax_tree::interface::SyntaxTreeOutboundPort;
use core::sync::atomic::{AtomicUsize, Ordering};
use ryo_language::ProviderCapabilities;
use ryo_language::connection::concepts::vocabulary::constants::EMPTY_WALK_VOCABULARY;
use ryo_language::author::types::ByteSlice;
use ryo_language::connection::concepts::vocabulary::types::WalkVocabulary;
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::lexical_file::interface::LexicalFileServicePort;
use ryo_language::walk::concepts::syntax_stream::schema::SyntaxValue;
use ryo_language::walk::concepts::syntax_tree::interface::{
    PreorderVisitorServicePort, PreorderWalkServicePort as _, SyntaxTreeServicePort,
};
use ryo_language::walk::concepts::syntax_tree::interface_test::NoopLexicalWalk;
use ryo_language::walk::concepts::syntax_tree::schema::{
    FieldChild, NodeFacts, NodeInterest, NodeList, NodeOperator, SyntaxFactBytesView,
    SyntaxTokenList, TokenSelection, WalkDecision,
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
    ByteSpan, FieldCode, Flag, Instruments, KindBits, MeasurementCount, NameText, Offset,
    OutcomeName, PointName, SyntaxAcceptance, SyntaxProperty,
};
use std::sync::Arc;
use ryo_language::walk::concepts::lexical_scope::interface_test::NoopLexicalScopeService;
use ryo_language::walk::concepts::tree_consumer::interface_test::TestFlatTreeValidator;

#[derive(Default)]
struct InspectConsumer {
    visited: Vec<KindBits>,
    decl_names: Vec<String>,
    fn_names: Vec<String>,
    at_names: Vec<String>,
    dim_units: Vec<String>,
    dim_digits: Vec<String>,
    important_count: usize,
    comments: Vec<String>,
    simple_block_ops: Vec<KindBits>,
    logical_end: u32,
}

struct InspectWalk<'a, T>(&'a mut InspectConsumer, &'a T);

impl<'a, T> From<(&'a mut InspectConsumer, &'a T)> for InspectWalk<'a, T> {
    fn from((consumer, tree): (&'a mut InspectConsumer, &'a T)) -> Self {
        Self(consumer, tree)
    }
}

struct RecordVisitor<'a, T> {
    tree: &'a T,
    out: &'a mut InspectConsumer,
    source: &'a str,
}

impl<T: SyntaxTreeServicePort> PreorderVisitorServicePort<T::Node> for RecordVisitor<'_, T> {
    fn interest(&self, _kind: KindBits) -> NodeInterest {
        NodeInterest::Visit
    }

    fn structural_interest(&self, _kind: KindBits) -> NodeInterest {
        NodeInterest::Visit
    }

    fn enter(&mut self, node: T::Node, facts: NodeFacts) -> Result<WalkDecision, WalkError> {
        self.record_node(node, facts)?;
        Ok(WalkDecision::Descend)
    }

    fn enter_ancestor(
        &mut self,
        _node: T::Node,
        _kind: KindBits,
    ) -> Result<WalkDecision, WalkError> {
        Ok(WalkDecision::Descend)
    }

    fn leave(&mut self, _node: T::Node) {}

    fn visit_leaf(&mut self, node: T::Node, facts: NodeFacts) -> Result<(), WalkError> {
        self.record_node(node, facts)
    }
}

impl<T: SyntaxTreeServicePort> RecordVisitor<'_, T> {
    fn record_node(&mut self, node: T::Node, facts: NodeFacts) -> Result<(), WalkError> {
        self.out.visited.push(facts.kind);
        let decl_bits = syntax_types::kind_bits(Kind::Node(Node::Declaration));
        let fn_bits = syntax_types::kind_bits(Kind::Node(Node::Function));
        let at_bits = syntax_types::kind_bits(Kind::Node(Node::AtRule));
        let sb_bits = syntax_types::kind_bits(Kind::Node(Node::SimpleBlock));
        let dim_bits = syntax_types::kind_bits(Kind::Token(Lexeme::Dimension));

        if facts.kind == decl_bits {
            if let SyntaxValue::Text(name) = self.tree.fact(node, SyntaxProperty::StaticName)? {
                self.out.decl_names.push(name.to_string());
            }
            let mut toks = SyntaxTokenList(Vec::new());
            self.tree
                .tokens(node, TokenSelection::SignificantOnly, &mut toks);
            for tok in toks.0 {
                if tok.field == FieldCode::from(Role::Important) {
                    self.out.important_count += 1;
                }
                if tok.kind == dim_bits {
                    if let SyntaxValue::Text(unit) =
                        self.tree
                            .token_fact(node, tok, SyntaxProperty::NumericSuffix)?
                    {
                        self.out.dim_units.push(unit.to_string());
                    }
                    if let SyntaxValue::Text(digits) =
                        self.tree
                            .token_fact(node, tok, SyntaxProperty::NumericDigits)?
                    {
                        self.out.dim_digits.push(digits.to_string());
                    }
                }
            }
        } else if facts.kind == fn_bits {
            if let SyntaxValue::Text(name) = self.tree.fact(node, SyntaxProperty::StaticName)? {
                self.out.fn_names.push(name.to_string());
            }
        } else if facts.kind == at_bits {
            if let SyntaxValue::Text(name) = self.tree.fact(node, SyntaxProperty::StaticName)? {
                self.out.at_names.push(name.to_string());
            }
        } else if facts.kind == sb_bits
            && let NodeOperator::Present { kind, .. } = self.tree.operator(node)
        {
            self.out.simple_block_ops.push(kind);
        } else {
            // Other CSS productions carry no extra summary fields here.
        }
        let _src_len = self.source.len();
        Ok(())
    }
}

impl TreeConsumerServicePort for InspectConsumer {
    type Scopes = NoopLexicalScopeService;
    fn lexical_scopes(&self) -> Self::Scopes {
        NoopLexicalScopeService
    }
    type FlatTreeValidator = TestFlatTreeValidator;
    fn flat_tree_validator(&self) -> Self::FlatTreeValidator {
        TestFlatTreeValidator
    }

    fn finish_unreported(&mut self) {}

    fn syntax_diagnostic(&mut self, span: ByteSpan) {
        let ByteSpan { .. } = span;
    }

    type Walk<'a, T: SyntaxTreeServicePort + 'a>
        = InspectWalk<'a, T>
    where
        Self: 'a;

    type LexicalWalk<'a, L: LexicalFileServicePort + 'a>
        = NoopLexicalWalk
    where
        Self: 'a;
}

impl<T: SyntaxTreeServicePort> TreeWalkServicePort for InspectWalk<'_, T> {
    fn run(&mut self) -> Result<(), WalkError> {
        let mut visitor = RecordVisitor {
            tree: self.1,
            out: self.0,
            source: "",
        };
        T::Preorder::from((self.1, &mut visitor)).run()?;
        for comment in self.1.comments() {
            self.0.comments.push(format!(
                "{}:{}",
                u32::from(comment.body.start),
                u32::from(comment.body.end)
            ));
        }
        self.0.logical_end = u32::from(self.1.logical_line_end(Offset::from(0_u32)));
        let root = self.1.root();
        let mut kids = NodeList(Vec::new());
        self.1.children(root, &mut kids);
        if let Some(&first_rule) = kids.0.first() {
            assert!(matches!(
                self.1
                    .field_child(first_rule, FieldCode::from(Role::Prelude)),
                FieldChild::Single(_)
            ));
            assert!(matches!(
                self.1.field_child(first_rule, FieldCode::from(Role::Block)),
                FieldChild::Single(_)
            ));
        }
        assert_eq!(
            self.1
                .has_token_kind(syntax_types::kind_bits(Kind::Token(Lexeme::Dimension))),
            Flag::Raised
        );
        Ok(())
    }
}

fn open_inspect<P>(
    adapter: &P,
    consumer: &mut InspectConsumer,
    source: &str,
) -> Result<SyntaxAcceptance, WalkError>
where
    P: SyntaxTreeOutboundPort,
{
    let mut storage = adapter.storage();
    let mut session = P::Session::from((
        adapter,
        TreeSessionContext {
            consumer,
            storage: &mut storage,
        },
    ));
    session.open_tree(
        NameText::from("style.css"),
        ByteSlice::from(source.as_bytes()),
    )
}

struct ExprKeyReuseConsumer {
    /// Observed `(key, ptr)` pairs across `with_fact_bytes(ExpressionKey)` queries.
    observed: Vec<(String, usize)>,
    /// Whether a nested reentrant `with_fact_bytes(ExpressionKey)` matched its expected value.
    reentrant_ok: Flag,
}

struct ExprKeyReuseWalk<'a, T>(&'a mut ExprKeyReuseConsumer, &'a T);

impl<'a, T> From<(&'a mut ExprKeyReuseConsumer, &'a T)> for ExprKeyReuseWalk<'a, T> {
    fn from((consumer, tree): (&'a mut ExprKeyReuseConsumer, &'a T)) -> Self {
        Self(consumer, tree)
    }
}

impl TreeConsumerServicePort for ExprKeyReuseConsumer {
    type Scopes = NoopLexicalScopeService;
    fn lexical_scopes(&self) -> Self::Scopes {
        NoopLexicalScopeService
    }
    type FlatTreeValidator = TestFlatTreeValidator;
    fn flat_tree_validator(&self) -> Self::FlatTreeValidator {
        TestFlatTreeValidator
    }

    fn finish_unreported(&mut self) {}
    fn syntax_diagnostic(&mut self, span: ByteSpan) {
        let ByteSpan { .. } = span;
    }
    type Walk<'a, T: SyntaxTreeServicePort + 'a>
        = ExprKeyReuseWalk<'a, T>
    where
        Self: 'a;

    type LexicalWalk<'a, L: LexicalFileServicePort + 'a>
        = NoopLexicalWalk
    where
        Self: 'a;
}

impl<T: SyntaxTreeServicePort> TreeWalkServicePort for ExprKeyReuseWalk<'_, T> {
    fn run(&mut self) -> Result<(), WalkError> {
        let decl_bits = syntax_types::kind_bits(Kind::Node(Node::Declaration));
        let mut stack = vec![self.1.root()];
        let mut kids = NodeList(Vec::new());
        let mut decl_nodes = Vec::new();
        while let Some(node) = stack.pop() {
            if self.1.node(node).kind == decl_bits {
                decl_nodes.push(node);
            }
            kids.0.clear();
            self.1.children(node, &mut kids);
            for &ch in kids.0.iter().rev() {
                stack.push(ch);
            }
        }
        for &node in &decl_nodes {
            let owned = self.1.fact(node, SyntaxProperty::ExpressionKey)?;
            let matched = self.1.fact_bytes(node, SyntaxProperty::ExpressionKey)?;
            match (SyntaxFactBytesView::from(&matched), owned) {
                (SyntaxFactBytesView::Bytes(bytes), SyntaxValue::Expression(expr_key)) => {
                    let raw = <&[u8]>::from(bytes);
                    let text =
                        core::str::from_utf8(raw).map_or_else(|_| String::new(), str::to_owned);
                    assert_eq!(text.as_str(), expr_key.shape.as_ref());
                    self.0.observed.push((text, raw.as_ptr().addr()));
                }
                _ => {
                    panic!("expected matching ExpressionKey from both fact() and fact_bytes()")
                }
            }
        }
        if let (Some(&first), Some(&second)) = (decl_nodes.first(), decl_nodes.get(1)) {
            let lhs_fact = self.1.fact_bytes(first, SyntaxProperty::ExpressionKey)?;
            let rhs_fact = self.1.fact_bytes(second, SyntaxProperty::ExpressionKey)?;
            if let (SyntaxFactBytesView::Bytes(lhs), SyntaxFactBytesView::Bytes(rhs)) = (
                SyntaxFactBytesView::from(&lhs_fact),
                SyntaxFactBytesView::from(&rhs_fact),
            ) && <&[u8]>::from(lhs) == b"rgb(1, 2, 3)"
                && <&[u8]>::from(rhs) == b"10px 20px"
            {
                self.0.reentrant_ok = Flag::Raised;
            }
        }
        Ok(())
    }
}

#[derive(Clone)]
struct LazyCountingKit(Arc<AtomicUsize>);

impl Instruments for LazyCountingKit {
    type Start = ();

    fn enter(&self, point: PointName) -> Self::Start {
        let leaf = <&str>::from(point).rsplit('.').next();
        if matches!(leaf, Some("comments" | "tokens")) {
            let prev = self.0.fetch_add(1_usize, Ordering::Relaxed);
            assert!(prev < usize::MAX);
        }
    }

    fn leave(&self, (): Self::Start, _: &[MeasurementCount]) {}

    fn outcome(&self, _: PointName, _: OutcomeName) {}
}

struct CssAdapterProvider<P>(P);

struct CssProbeSession<'a, P: SyntaxTreeOutboundPort, C: TreeConsumerServicePort + 'a>(
    P::Session<'a, C>,
);

impl<'a, P: SyntaxTreeOutboundPort, C: TreeConsumerServicePort + 'a>
    From<(
        &'a CssAdapterProvider<P>,
        TreeSessionContext<'a, C, P::Storage>,
    )> for CssProbeSession<'a, P, C>
{
    fn from(
        (provider, context): (
            &'a CssAdapterProvider<P>,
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
    for CssProbeSession<'_, P, C>
{
    fn open_tree(
        &mut self,
        file: NameText<'_>,
        source: ByteSlice<'_>,
    ) -> Result<SyntaxAcceptance, WalkError> {
        self.0.open_tree(file, source)
    }
}

impl<P: SyntaxTreeOutboundPort> SyntaxTreeProviderServicePort for CssAdapterProvider<P> {
    type Storage = P::Storage;

    fn storage(&self) -> Self::Storage {
        self.0.storage()
    }

    fn grammar(&self) -> WalkVocabulary {
        let mut vocab = EMPTY_WALK_VOCABULARY;
        vocab.kinds.0.push(NameText::from("stylesheet"));
        vocab
    }

    fn capabilities(&self) -> ProviderCapabilities {
        self.0.capabilities()
    }

    fn provider_identity(&self) -> ProviderIdentity {
        ProviderIdentity::from(self.0.provider_identity())
    }

    type Session<'a, C: TreeConsumerServicePort + 'a>
        = CssProbeSession<'a, P, C>
    where
        Self: 'a;
}

struct CssStorageProbe {
    lazy_calls: Arc<AtomicUsize>,
    cap_bytes: usize,
}

impl ProviderTelemetryProbe<CssStorage> for CssStorageProbe {
    fn sample(&self, storage: &CssStorage) -> StorageTelemetry {
        let mut retained_bytes = storage
            .nodes
            .capacity()
            .saturating_mul(size_of::<CssNodeRecord>())
            .saturating_add(storage.decoded_text.0.capacity())
            .saturating_add(
                storage
                    .open_stack
                    .capacity()
                    .saturating_mul(size_of::<OpenFrame>()),
            )
            .saturating_add(
                storage
                    .diagnostics
                    .capacity()
                    .saturating_mul(size_of::<ByteSpan>()),
            )
            .saturating_add(
                storage
                    .expr_key_pool
                    .capacity()
                    .saturating_mul(size_of::<ExprKeyScratch>()),
            );
        for scratch in &storage.expr_key_pool {
            retained_bytes = retained_bytes
                .saturating_add(scratch.buf.0.capacity())
                .saturating_add(
                    scratch
                        .delims
                        .capacity()
                        .saturating_mul(size_of::<CloseDelim>()),
                );
        }
        StorageTelemetry {
            retained_bytes,
            lazy_pass_calls: self.lazy_calls.load(Ordering::Relaxed),
        }
    }

    fn max_retained_after_tiny(&self) -> usize {
        self.cap_bytes
    }
}

/// Scenarios exercised on `SyntaxTreeCssparserTreeAdapter`.
#[derive(Clone, Copy)]
enum Scenario {
    /// Parse rules, declarations, functions, units, `!important`, and comments.
    ParseCss(&'static str),
    /// Reuse worker-local expression-key normalization scratch across queries and files.
    ExprKeyScratchReuse,
    /// Verify laziness and bounded worker storage under telemetry probing.
    ProbedLazinessAndBoundedStorage,
}

type Input = Scenario;
type Value = (&'static str, usize, usize);
type Failure = WalkError;

const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("parses_css_rules_declarations_functions_units_and_comments"),
        word: Word::Succeeds,
        input: || {
            Scenario::ParseCss(
                "/* top */\n\
                 a[href=\"x\"] { margin: 1.23456rem !important; color: rgb(1, 2, 3); }\n\
                 @media (min-width: 10px) { /* inner */ .btn { padding: 0px; } }\n",
            )
        },
        expect: Expect::Value((
            "margin,color,padding|rgb|media|rem,px|1.23456,0",
            1_usize,
            2_usize,
        )),
    },
    Case {
        name: CaseName("expression_key_with_fact_bytes_reuses_worker_scratch"),
        word: Word::Succeeds,
        input: || Scenario::ExprKeyScratchReuse,
        expect: Expect::Value(("ok", 3_usize, 2_usize)),
    },
    Case {
        name: CaseName("css_adapter_satisfies_probed_laziness_and_bounded_storage"),
        word: Word::Succeeds,
        input: || Scenario::ProbedLazinessAndBoundedStorage,
        expect: Expect::Value(("ok", 0_usize, 0_usize)),
    },
];

fn run_expr_key_reuse() -> Result<Value, Failure> {
    let adapter = SyntaxTreeCssparserTreeAdapter::new(QuietKit);
    let mut storage = adapter.storage();
    let css_a =
        "a { color: rgb(1, /* c */ 2, 3) !important; margin: 10px   20px; padding: 4px; }\n";
    let css_b = "b { border: 1px solid #fff; width: calc(100% - 2px); }\n";

    let mut consumer_a = ExprKeyReuseConsumer {
        observed: Vec::new(),
        reentrant_ok: Flag::Lowered,
    };
    let status_a = CssSessionService::from((
        &adapter,
        TreeSessionContext {
            consumer: &mut consumer_a,
            storage: &mut storage,
        },
    ))
    .open_tree(NameText::from("a.css"), ByteSlice::from(css_a.as_bytes()))?;
    assert_eq!(status_a, SyntaxAcceptance::Accepted);
    assert_eq!(consumer_a.reentrant_ok, Flag::Raised);
    assert_eq!(consumer_a.observed.len(), 3_usize);
    assert!(!storage.expr_key_pool.is_empty());
    let cap_after_a = storage.expr_key_pool[0].buf.0.capacity();
    let ptr_after_a = storage.expr_key_pool[0].buf.0.as_ptr();
    assert!(cap_after_a >= 16_usize);

    let mut consumer_b = ExprKeyReuseConsumer {
        observed: Vec::new(),
        reentrant_ok: Flag::Lowered,
    };
    let status_b = CssSessionService::from((
        &adapter,
        TreeSessionContext {
            consumer: &mut consumer_b,
            storage: &mut storage,
        },
    ))
    .open_tree(NameText::from("b.css"), ByteSlice::from(css_b.as_bytes()))?;
    assert_eq!(status_b, SyntaxAcceptance::Accepted);
    assert_eq!(consumer_b.observed.len(), 2_usize);
    assert_eq!(consumer_b.observed[0].0, "1px solid #fff");
    assert_eq!(consumer_b.observed[1].0, "calc(100% - 2px)");
    assert!(!storage.expr_key_pool.is_empty());
    assert!(storage.expr_key_pool.len() <= 2_usize);
    assert!(
        storage
            .expr_key_pool
            .iter()
            .any(|slot| slot.buf.0.as_ptr() == ptr_after_a && slot.buf.0.capacity() == cap_after_a),
        "expected worker expr_key scratch buffer to be reused across files without reallocation"
    );
    Ok(("ok", consumer_a.observed.len(), consumer_b.observed.len()))
}

fn run_probed_laziness() -> Value {
    let lazy_calls = Arc::new(AtomicUsize::new(0_usize));
    let adapter = SyntaxTreeCssparserTreeAdapter::new(LazyCountingKit(Arc::clone(&lazy_calls)));
    let provider = CssAdapterProvider(adapter);
    let cap_bytes = SOFT_CAP_NODES
        .saturating_mul(size_of::<CssNodeRecord>())
        .saturating_add(SOFT_CAP_TEXT_BYTES)
        .saturating_add(64_usize.saturating_mul(size_of::<OpenFrame>()))
        .saturating_add(64_usize.saturating_mul(size_of::<ByteSpan>()))
        .saturating_add(SOFT_CAP_EXPR_KEY_SLOTS.saturating_mul(size_of::<ExprKeyScratch>()))
        .saturating_add(SOFT_CAP_EXPR_KEY_SLOTS.saturating_mul(SOFT_CAP_EXPR_KEY_BYTES))
        .saturating_add(
            SOFT_CAP_EXPR_KEY_SLOTS
                .saturating_mul(SOFT_CAP_EXPR_DELIMS)
                .saturating_mul(size_of::<CloseDelim>()),
        );
    let probe = CssStorageProbe {
        lazy_calls,
        cap_bytes,
    };
    provider_contract::check_provider_invariants_with_probe(
        &provider,
        ProviderContractSpec {
            file: "style.css",
            tiny: "a { color: red; }\n",
            prefix: "",
            unit: "/* note */\n.box { margin: 10px; color: rgb(1, 2, 3); }\n",
            separator: "\n",
            suffix: "",
        },
        &probe,
    );
    ("ok", 0_usize, 0_usize)
}

fn subject(scenario: Input) -> Result<Value, Failure> {
    match scenario {
        Scenario::ParseCss(source) => {
            let adapter = super::factory::new(QuietKit);
            let mut consumer = InspectConsumer::default();
            let status = open_inspect(&adapter, &mut consumer, source)?;
            assert_eq!(status, SyntaxAcceptance::Accepted);
            assert_eq!(
                consumer.simple_block_ops,
                vec![
                    syntax_types::kind_bits(Kind::Token(Lexeme::LeftSquare)),
                    syntax_types::kind_bits(Kind::Token(Lexeme::LeftParenthesis)),
                ]
            );
            let summary = format!(
                "{}|{}|{}|{}|{}",
                consumer.decl_names.join(","),
                consumer.fn_names.join(","),
                consumer.at_names.join(","),
                consumer.dim_units.join(","),
                consumer.dim_digits.join(","),
            );
            let leaked: &'static str = Box::leak(summary.into_boxed_str());
            Ok((leaked, consumer.important_count, consumer.comments.len()))
        }
        Scenario::ExprKeyScratchReuse => run_expr_key_reuse(),
        Scenario::ProbedLazinessAndBoundedStorage => Ok(run_probed_laziness()),
    }
}

#[test]
fn succeeds() {
    crate::outbound::syntax_tree::fixtures::contract::check(&super::factory::new(QuietKit));
    cases::run(CASES, Word::Succeeds, subject);
}
