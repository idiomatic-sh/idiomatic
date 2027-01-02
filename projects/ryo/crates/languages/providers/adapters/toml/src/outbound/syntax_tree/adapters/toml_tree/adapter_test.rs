//! Unit, capability, path-scaling, laziness, and bounded-storage proofs for `SyntaxTreeTomlTreeAdapter`.

use super::adapter::SyntaxTreeTomlTreeAdapter;
use super::constants::{ARENA_RETAIN_NODES, ARENA_RETAIN_TEXT_BYTES};
use super::passes::{parse, path};
use super::types::{AstNode, SourceText, TomlNodeId, TomlTreeStorage};
use crate::cases::{self, Case, CaseName, Expect, Word};
use crate::domain::fields::types::Field;
use crate::domain::nodes::types::Node;
use crate::domain::syntax::types::{self as syntax_types, Kind};
use crate::domain::tokens::types::Token;
use crate::fixtures::contract::QuietKit;
use crate::outbound::syntax_tree::interface::SyntaxTreeOutboundPort;
use core::fmt::Write as _;
use core::sync::atomic::{AtomicUsize, Ordering};
use ryo_language::author::types::ByteSlice;
use ryo_language::connection::concepts::vocabulary::constants::EMPTY_WALK_VOCABULARY;
use ryo_language::connection::concepts::vocabulary::types::WalkVocabulary;
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::lexical_file::interface::LexicalFileServicePort;
use ryo_language::walk::concepts::syntax_stream::schema::SyntaxValue;
use ryo_language::walk::concepts::syntax_tree::interface::{
    PreorderVisitorServicePort, PreorderWalkServicePort as _, SyntaxTreeServicePort,
};
use ryo_language::walk::concepts::syntax_tree::interface_test::NoopLexicalWalk;
use ryo_language::walk::concepts::syntax_tree::schema::{
    FieldChild, NodeFacts, NodeInterest, NodeList, SyntaxFactBytesView, SyntaxTokenList,
    TokenSelection, WalkDecision,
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
use ryo_language::{ProviderCapabilities, RawNameNormalization, SyntaxPropertyMask};
use std::sync::Arc;
use ryo_language::walk::concepts::lexical_scope::interface_test::NoopLexicalScopeService;
use ryo_language::walk::concepts::tree_consumer::interface_test::TestFlatTreeValidator;

macro_rules! impl_toml_consumer {
    ($consumer:ty, $walk:ident) => {
        impl<'a, T> From<(&'a mut $consumer, &'a T)> for $walk<'a, T> {
            fn from((consumer, tree): (&'a mut $consumer, &'a T)) -> Self {
                Self(consumer, tree)
            }
        }
        impl TreeConsumerServicePort for $consumer {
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
                = $walk<'a, T>
            where
                Self: 'a;
            type LexicalWalk<'a, L: LexicalFileServicePort + 'a>
                = NoopLexicalWalk
            where
                Self: 'a;
        }
    };
}

#[derive(Default)]
struct InspectConsumer {
    pair_paths: Vec<String>,
    int_values: Vec<i64>,
    comment_count: usize,
}
struct InspectWalk<'a, T>(&'a mut InspectConsumer, &'a T);
impl_toml_consumer!(InspectConsumer, InspectWalk);

struct RecordVisitor<'a, T> {
    tree: &'a T,
    out: &'a mut InspectConsumer,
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
    fn enter_ancestor(&mut self, _: T::Node, _: KindBits) -> Result<WalkDecision, WalkError> {
        Ok(WalkDecision::Descend)
    }
    fn leave(&mut self, _: T::Node) {}
    fn visit_leaf(&mut self, node: T::Node, facts: NodeFacts) -> Result<(), WalkError> {
        self.record_node(node, facts)
    }
}

impl<T: SyntaxTreeServicePort> RecordVisitor<'_, T> {
    fn record_node(&mut self, node: T::Node, facts: NodeFacts) -> Result<(), WalkError> {
        let pair_bits = syntax_types::kind_bits(Kind::Node(Node::Pair));
        let int_bits = syntax_types::kind_bits(Kind::Node(Node::Integer));
        if facts.kind == pair_bits {
            if let SyntaxValue::Text(path) = self.tree.fact(node, SyntaxProperty::QualifiedName)? {
                self.out.pair_paths.push(path.to_string());
            }
            assert!(matches!(
                self.tree.field_child(node, FieldCode::from(Field::Key)),
                FieldChild::Single(_)
            ));
            assert!(matches!(
                self.tree.field_child(node, FieldCode::from(Field::Value)),
                FieldChild::Single(_)
            ));
        } else if facts.kind == int_bits
            && let SyntaxValue::Number(val) = self.tree.fact(node, SyntaxProperty::NumericValue)?
        {
            self.out.int_values.push(i64::from(val));
        }
        Ok(())
    }
}

impl<T: SyntaxTreeServicePort> TreeWalkServicePort for InspectWalk<'_, T> {
    fn run(&mut self) -> Result<(), WalkError> {
        let mut visitor = RecordVisitor {
            tree: self.1,
            out: self.0,
        };
        T::Preorder::from((self.1, &mut visitor)).run()?;
        self.0.comment_count = self.1.comments().len();
        assert_eq!(
            self.1
                .has_token_kind(syntax_types::kind_bits(Kind::Token(Token::IntegerLit))),
            Flag::Raised
        );
        Ok(())
    }
}

fn open_consumer<P, C>(
    adapter: &P,
    consumer: &mut C,
    file: &str,
    source: &[u8],
) -> Result<SyntaxAcceptance, WalkError>
where
    P: SyntaxTreeOutboundPort,
    C: TreeConsumerServicePort,
{
    let mut storage = adapter.storage();
    P::Session::from((
        adapter,
        TreeSessionContext {
            consumer,
            storage: &mut storage,
        },
    ))
    .open_tree(NameText::from(file), ByteSlice::from(source))
}

struct TokenFactProbe {
    caps: ProviderCapabilities,
    checked_tokens: usize,
}
struct ProbeWalk<'a, T>(&'a mut TokenFactProbe, &'a T);
impl_toml_consumer!(TokenFactProbe, ProbeWalk);

impl<T: SyntaxTreeServicePort> TreeWalkServicePort for ProbeWalk<'_, T> {
    fn run(&mut self) -> Result<(), WalkError> {
        let supported_state = SyntaxPropertyMask::ALL[SyntaxProperty::StaticName];
        let unsupported_state =
            (SyntaxPropertyMask::ALL - SyntaxProperty::StaticName)[SyntaxProperty::StaticName];
        let mut stack = vec![self.1.root()];
        let mut children = NodeList(Vec::new());
        let mut toks = SyntaxTokenList(Vec::new());
        while let Some(node) = stack.pop() {
            toks.0.clear();
            self.1.tokens(node, TokenSelection::All, &mut toks);
            for &tok in &toks.0 {
                self.0.checked_tokens += 1_usize;
                for prop in SyntaxProperty::ALL {
                    let advertised = self.0.caps.token_properties[prop];
                    let res = self.1.token_fact(node, tok, prop);
                    if prop == SyntaxProperty::StaticName {
                        assert_eq!(advertised, supported_state);
                        assert!(matches!(res, Ok(SyntaxValue::Text(_))));
                    } else {
                        assert_eq!(advertised, unsupported_state);
                        assert_eq!(res, Err(WalkError::Unsupported));
                    }
                }
            }
            children.0.clear();
            self.1.children(node, &mut children);
            stack.extend(children.0.iter().copied());
        }
        Ok(())
    }
}

fn check_token_properties_contract() -> Result<&'static str, WalkError> {
    let adapter = super::factory::new(QuietKit);
    assert_eq!(<&str>::from(adapter.provider_identity()), "toml:toml_tree");
    let caps = adapter.capabilities();
    let supported_state = SyntaxPropertyMask::ALL[SyntaxProperty::StaticName];
    let unsupported_state =
        (SyntaxPropertyMask::ALL - SyntaxProperty::StaticName)[SyntaxProperty::StaticName];
    let mut probe = TokenFactProbe {
        caps,
        checked_tokens: 0_usize,
    };
    let status = open_consumer(
        &adapter,
        &mut probe,
        "Cargo.toml",
        b"[package]\nname = \"demo\"\nedition = 2024\n",
    )?;
    assert_eq!(status, SyntaxAcceptance::Accepted);
    assert!(probe.checked_tokens > 0_usize);
    assert_eq!(
        caps.supported_properties[SyntaxProperty::QualifiedName],
        supported_state
    );
    assert_eq!(
        caps.token_properties[SyntaxProperty::QualifiedName],
        unsupported_state
    );
    assert_eq!(
        caps.static_name_raw_bytes,
        RawNameNormalization::VerbatimOrBackslashEscaped
    );
    Ok("ok")
}

struct QNameVerify {
    int_paths: Vec<(i64, String)>,
}
struct QNameVerifyWalk<'a, T>(&'a mut QNameVerify, &'a T);
impl_toml_consumer!(QNameVerify, QNameVerifyWalk);

impl<T: SyntaxTreeServicePort> TreeWalkServicePort for QNameVerifyWalk<'_, T> {
    fn run(&mut self) -> Result<(), WalkError> {
        let int_kind = syntax_types::kind_bits(Kind::Node(Node::Integer));
        let mut stack = vec![self.1.root()];
        let mut kids = NodeList(Vec::new());
        while let Some(node) = stack.pop() {
            if self.1.node_kind(node) == int_kind {
                let SyntaxValue::Number(num) = self.1.fact(node, SyntaxProperty::NumericValue)?
                else {
                    panic!("expected integer value");
                };
                let SyntaxValue::Text(fact_path) =
                    self.1.fact(node, SyntaxProperty::QualifiedName)?
                else {
                    panic!("expected QualifiedName text");
                };
                let path_fact = self.1.fact_bytes(node, SyntaxProperty::QualifiedName)?;
                let SyntaxFactBytesView::Bytes(path_bytes) = SyntaxFactBytesView::from(&path_fact)
                else {
                    panic!("expected fact_bytes Bytes");
                };
                let bytes_path = str::from_utf8(<&[u8]>::from(path_bytes))
                    .expect("utf8 path")
                    .to_owned();
                assert_eq!(fact_path.as_str(), bytes_path.as_str());
                self.0.int_paths.push((i64::from(num), bytes_path));
            }
            kids.0.clear();
            self.1.children(node, &mut kids);
            stack.extend(kids.0.iter().rev().copied());
        }
        Ok(())
    }
}

fn check_parent_linked_path_scaling() -> Result<&'static str, WalkError> {
    let long_key = "k".repeat(500_usize);
    let array_len = 1_000_usize;
    let mut array_toml = format!("{long_key} = [");
    for idx in 0_usize..array_len {
        if idx > 0_usize {
            array_toml.push_str(", ");
        }
        write!(array_toml, "{idx}").expect("write array element");
    }
    array_toml.push_str("]\n");

    let adapter = SyntaxTreeTomlTreeAdapter::new(QuietKit);
    let mut storage = adapter.storage();
    let len_u32 = u32::try_from(array_toml.len()).expect("len fits u32");
    parse::parse_into_storage(
        SourceText(&array_toml),
        Offset::from(0_u32),
        Offset::from(len_u32),
        &mut storage,
    );
    assert_eq!(storage.errors, Vec::new());
    let array_stats = path::collect_paths(&storage.arena).stats();
    assert_eq!(array_stats.segment_bytes.0, long_key.len());
    assert_eq!(array_stats.node_count.0, array_len + 1_usize);

    let depth = 100_usize;
    let mut deep_toml = String::new();
    for idx in 0_usize..depth {
        if idx > 0_usize {
            deep_toml.push('.');
        }
        write!(deep_toml, "seg_{idx:03}").expect("write segment");
    }
    deep_toml.push_str(" = 42\n");
    let expected_deep_path: String = (0_usize..depth)
        .map(|idx| format!("seg_{idx:03}"))
        .collect::<Vec<_>>()
        .join(".");

    let mut storage2 = adapter.storage();
    let deep_len = u32::try_from(deep_toml.len()).expect("len fits u32");
    parse::parse_into_storage(
        SourceText(&deep_toml),
        Offset::from(0_u32),
        Offset::from(deep_len),
        &mut storage2,
    );
    assert_eq!(storage2.errors, Vec::new());
    let deep_stats = path::collect_paths(&storage2.arena).stats();
    assert_eq!(deep_stats.node_count.0, depth);
    assert_eq!(deep_stats.segment_bytes.0, depth * 7_usize);

    let combined = format!("{array_toml}{deep_toml}[[items.sub]]\nk = 10\n[[items.sub]]\nk = 20\n");
    let mut consumer = QNameVerify {
        int_paths: Vec::new(),
    };
    let status = open_consumer(&adapter, &mut consumer, "paths.toml", combined.as_bytes())?;
    assert_eq!(status, SyntaxAcceptance::Accepted);
    assert_eq!(consumer.int_paths[0], (0_i64, format!("{long_key}.0")));
    assert_eq!(
        consumer.int_paths[500],
        (500_i64, format!("{long_key}.500"))
    );
    assert_eq!(
        consumer.int_paths[999],
        (999_i64, format!("{long_key}.999"))
    );
    assert_eq!(consumer.int_paths[1_000], (42_i64, expected_deep_path));
    assert_eq!(
        consumer.int_paths[1_001],
        (10_i64, String::from("items.sub.0.k"))
    );
    assert_eq!(
        consumer.int_paths[1_002],
        (20_i64, String::from("items.sub.1.k"))
    );
    Ok("ok")
}

#[derive(Clone)]
struct LazyCountingKit(Arc<AtomicUsize>);

impl Instruments for LazyCountingKit {
    type Start = ();
    fn enter(&self, point: PointName) -> Self::Start {
        let leaf = <&str>::from(point).rsplit('.').next();
        if matches!(leaf, Some("comments" | "paths")) {
            let prev = self.0.fetch_add(1_usize, Ordering::Relaxed);
            assert!(prev < usize::MAX);
        }
    }
    fn leave(&self, (): Self::Start, _: &[MeasurementCount]) {}
    fn outcome(&self, _: PointName, _: OutcomeName) {}
}

struct TomlAdapterProvider<P>(P);
struct TomlProbeSession<'a, P: SyntaxTreeOutboundPort, C: TreeConsumerServicePort + 'a>(
    P::Session<'a, C>,
);

impl<'a, P: SyntaxTreeOutboundPort, C: TreeConsumerServicePort + 'a>
    From<(
        &'a TomlAdapterProvider<P>,
        TreeSessionContext<'a, C, P::Storage>,
    )> for TomlProbeSession<'a, P, C>
{
    fn from(
        (provider, context): (
            &'a TomlAdapterProvider<P>,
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
    for TomlProbeSession<'_, P, C>
{
    fn open_tree(
        &mut self,
        file: NameText<'_>,
        source: ByteSlice<'_>,
    ) -> Result<SyntaxAcceptance, WalkError> {
        self.0.open_tree(file, source)
    }
}

impl<P: SyntaxTreeOutboundPort> SyntaxTreeProviderServicePort for TomlAdapterProvider<P> {
    type Storage = P::Storage;
    fn storage(&self) -> Self::Storage {
        self.0.storage()
    }
    fn grammar(&self) -> WalkVocabulary {
        let mut vocab = EMPTY_WALK_VOCABULARY;
        vocab.kinds.0.push(NameText::from("document"));
        vocab
    }
    fn capabilities(&self) -> ProviderCapabilities {
        self.0.capabilities()
    }
    fn provider_identity(&self) -> ProviderIdentity {
        ProviderIdentity::from(self.0.provider_identity())
    }
    type Session<'a, C: TreeConsumerServicePort + 'a>
        = TomlProbeSession<'a, P, C>
    where
        Self: 'a;
}

struct TomlStorageProbe {
    lazy_calls: Arc<AtomicUsize>,
    cap_bytes: usize,
}

impl ProviderTelemetryProbe<TomlTreeStorage> for TomlStorageProbe {
    fn sample(&self, storage: &TomlTreeStorage) -> StorageTelemetry {
        let retained_bytes = storage
            .arena
            .nodes
            .capacity()
            .saturating_mul(size_of::<AstNode>())
            .saturating_add(storage.arena.decoded_text.0.capacity())
            .saturating_add(
                storage
                    .errors
                    .capacity()
                    .saturating_mul(size_of::<ByteSpan>()),
            )
            .saturating_add(storage.decode_buf.0.capacity())
            .saturating_add(
                storage
                    .open_stack
                    .capacity()
                    .saturating_mul(size_of::<TomlNodeId>()),
            );
        StorageTelemetry {
            retained_bytes,
            lazy_pass_calls: self.lazy_calls.load(Ordering::Relaxed),
        }
    }
    fn max_retained_after_tiny(&self) -> usize {
        self.cap_bytes
    }
}

fn check_probed_laziness_and_storage() -> Result<&'static str, WalkError> {
    let lazy_calls = Arc::new(AtomicUsize::new(0_usize));
    let adapter = SyntaxTreeTomlTreeAdapter::new(LazyCountingKit(Arc::clone(&lazy_calls)));
    let provider = TomlAdapterProvider(adapter);
    let cap_bytes = ARENA_RETAIN_NODES
        .saturating_mul(size_of::<AstNode>())
        .saturating_add(ARENA_RETAIN_TEXT_BYTES)
        .saturating_add(64_usize.saturating_mul(size_of::<ByteSpan>()))
        .saturating_add(1_024_usize)
        .saturating_add(64_usize.saturating_mul(size_of::<TomlNodeId>()));
    let probe = TomlStorageProbe {
        lazy_calls,
        cap_bytes,
    };
    provider_contract::check_provider_invariants_with_probe(
        &provider,
        ProviderContractSpec {
            file: "config.toml",
            tiny: "k = 1\n",
            prefix: "",
            unit: "# note\n[[items]]\nname = \"item\"\ncount = 42\n",
            separator: "\n",
            suffix: "",
        },
        &probe,
    );
    Ok("ok")
}

#[derive(Clone, Copy)]
enum Input {
    TablesPairsAndComments(&'static str),
    TokenPropertiesContract,
    ParentLinkedPathScaling,
    ProbedLazinessAndStorage,
}

type Value = &'static str;
type Failure = WalkError;

const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("parses_toml_tables_pairs_numbers_and_comments"),
        word: Word::Succeeds,
        input: || {
            Input::TablesPairsAndComments("# header\n[package]\nname = \"demo\"\nedition = 2024\n")
        },
        expect: Expect::Value("ok"),
    },
    Case {
        name: CaseName("toml_capabilities_token_properties_match_token_fact_exactly"),
        word: Word::Succeeds,
        input: || Input::TokenPropertiesContract,
        expect: Expect::Value("ok"),
    },
    Case {
        name: CaseName("parent_linked_path_table_scales_linearly"),
        word: Word::Succeeds,
        input: || Input::ParentLinkedPathScaling,
        expect: Expect::Value("ok"),
    },
    Case {
        name: CaseName("toml_adapter_satisfies_probed_laziness_and_bounded_storage"),
        word: Word::Succeeds,
        input: || Input::ProbedLazinessAndStorage,
        expect: Expect::Value("ok"),
    },
];

fn subject(input: Input) -> Result<Value, Failure> {
    match input {
        Input::TablesPairsAndComments(source) => {
            let adapter = super::factory::new(QuietKit);
            let mut consumer = InspectConsumer::default();
            let status = open_consumer(&adapter, &mut consumer, "Cargo.toml", source.as_bytes())?;
            assert_eq!(status, SyntaxAcceptance::Accepted);
            assert_eq!(consumer.pair_paths, vec!["package.name", "package.edition"]);
            assert_eq!(consumer.int_values, vec![2024_i64]);
            assert_eq!(consumer.comment_count, 1_usize);
            Ok("ok")
        }
        Input::TokenPropertiesContract => check_token_properties_contract(),
        Input::ParentLinkedPathScaling => check_parent_linked_path_scaling(),
        Input::ProbedLazinessAndStorage => check_probed_laziness_and_storage(),
    }
}

#[test]
fn succeeds() {
    crate::outbound::syntax_tree::fixtures::contract::check(&super::factory::new(QuietKit));
    cases::run(CASES, Word::Succeeds, subject);
}
