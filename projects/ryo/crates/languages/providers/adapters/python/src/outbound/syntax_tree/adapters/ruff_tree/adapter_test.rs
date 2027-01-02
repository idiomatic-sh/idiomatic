//! Behavioral, fact, dormancy, and adversarial tests for `ruff_tree`.

use super::factory;
use crate::cases::{self, Case, CaseName, Expect, Word};
use crate::domain::extras::types::Extra;
use crate::domain::labels::types::Field;
use crate::domain::node::interface::NodeServicePort as _;
use crate::domain::nodes::types::Node;
use crate::domain::syntax::types::{self as syntax_types, Kind};
use crate::domain::tokens::types::Token;
use crate::fixtures::contract::QuietKit;
use crate::outbound::syntax_tree::interface::SyntaxTreeOutboundPort;
use crate::settings::Settings;
use ryo_language::author::types::ByteSlice;
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::lexical_file::interface::LexicalFileServicePort;
use ryo_language::walk::concepts::syntax_stream::schema::SyntaxValue;
use ryo_language::walk::concepts::syntax_tree::interface::SyntaxTreeServicePort;
use ryo_language::walk::concepts::syntax_tree::interface_test::NoopLexicalWalk as NoopLex;
use ryo_language::walk::concepts::syntax_tree::schema::{
    NodeList, NodeOperator, OperatorTag, SyntaxToken, SyntaxTokenList, TokenSelection,
};
use ryo_language::walk::concepts::syntax_tree_provider::interface::{
    SyntaxTreeProviderServicePort as _, SyntaxTreeSessionServicePort as _,
};
use ryo_language::walk::concepts::syntax_tree_provider::types::TreeSessionContext;
use ryo_language::walk::concepts::tree_consumer::interface::{
    TreeConsumerServicePort, TreeWalkServicePort,
};
use ryo_language::{
    ByteSpan, FieldCode, Flag, Instruments, MeasurementCount, NameText, OutcomeName, PointName,
    SyntaxAcceptance, SyntaxProperty,
};
use ryo_language::{MultiValuedFields, RawNameNormalization, SyntaxPropertyMask};
use std::sync::{Arc, Mutex};
use ryo_language::walk::concepts::lexical_scope::interface_test::NoopLexicalScopeService;
use ryo_language::walk::concepts::tree_consumer::interface_test::TestFlatTreeValidator;

/// Build a production `ruff_tree` adapter wired with Python's field-code service.
fn make_adapter<I>(kit: I) -> impl SyntaxTreeOutboundPort
where
    I: Instruments,
{
    let nodes = crate::domain::node::factory::new(kit.clone());
    factory::new(Settings::latest(), kit, nodes)
}

/// Recording instruments capturing point names visited during a walk.
#[derive(Clone, Default)]
struct PointSpy {
    /// Recorded measurement point names.
    points: Arc<Mutex<Vec<String>>>,
}

impl Instruments for PointSpy {
    type Start = ();

    fn enter(&self, point: PointName) -> Self::Start {
        self.points
            .lock()
            .expect("spy lock")
            .push(<&str>::from(point).to_owned());
    }

    fn leave(&self, (): Self::Start, counts: &[MeasurementCount]) {
        debug_assert!(counts.len() < 1_000_000, "measurement count bound");
    }

    fn outcome(&self, point: PointName, outcome: OutcomeName) {
        debug_assert!(
            !<&str>::from(point).is_empty() || <&str>::from(outcome).is_empty(),
            "outcome recorded",
        );
    }
}

/// Consumer touching only root structure (never calling `tokens`, `comments`, or `fact`).
struct DormancyConsumer;

/// Bound walk for `DormancyConsumer`.
struct DormancyWalk<'a, T>(&'a T);

impl<'a, T> From<(&'a mut DormancyConsumer, &'a T)> for DormancyWalk<'a, T> {
    fn from((consumer, tree): (&'a mut DormancyConsumer, &'a T)) -> Self {
        debug_assert_eq!(size_of_val(consumer), 0, "zero-sized consumer");
        Self(tree)
    }
}

impl TreeConsumerServicePort for DormancyConsumer {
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
        = DormancyWalk<'a, T>
    where
        Self: 'a;
    type LexicalWalk<'a, L: LexicalFileServicePort + 'a>
        = NoopLex
    where
        Self: 'a;
}

impl<T: SyntaxTreeServicePort> TreeWalkServicePort for DormancyWalk<'_, T> {
    fn run(&mut self) -> Result<(), WalkError> {
        let root = self.0.root();
        let facts = self.0.node(root);
        assert!(facts.span.start <= facts.span.end, "ordered root span");
        let mut children = NodeList(Vec::new());
        self.0.children(root, &mut children);
        Ok(())
    }
}

/// Consumer collecting facts and operator tags for every node of a target kind.
struct FactCollector {
    /// Target kind bits to inspect.
    target_kind: u16,
    /// Property to query on matching nodes.
    property: SyntaxProperty,
    /// Collected property results.
    values: Vec<Result<SyntaxValue, WalkError>>,
    /// Collected operator tags.
    tags: Vec<OperatorTag>,
}

/// Bound walk for `FactCollector`.
struct FactWalk<'a, T>(&'a mut FactCollector, &'a T);

impl<'a, T> From<(&'a mut FactCollector, &'a T)> for FactWalk<'a, T> {
    fn from((consumer, tree): (&'a mut FactCollector, &'a T)) -> Self {
        Self(consumer, tree)
    }
}

impl TreeConsumerServicePort for FactCollector {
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
        = FactWalk<'a, T>
    where
        Self: 'a;
    type LexicalWalk<'a, L: LexicalFileServicePort + 'a>
        = NoopLex
    where
        Self: 'a;
}

impl<T: SyntaxTreeServicePort> TreeWalkServicePort for FactWalk<'_, T> {
    fn run(&mut self) -> Result<(), WalkError> {
        let mut stack = vec![self.1.root()];
        let mut children = NodeList(Vec::new());
        while let Some(node) = stack.pop() {
            let info = self.1.node(node);
            if info.kind.0 == self.0.target_kind {
                self.0.tags.push(info.tag);
                self.0.values.push(self.1.fact(node, self.0.property));
            }
            children.0.clear();
            self.1.children(node, &mut children);
            for child in children.0.iter().rev().copied() {
                stack.push(child);
            }
        }
        Ok(())
    }
}

/// Consumer recording visited `(kind, field)` pairs and root tokens.
#[derive(Default)]
struct TreeCapture {
    /// Visited `(kind_bits, field_code)` pairs in preorder.
    nodes: Vec<(u16, FieldCode)>,
    /// Direct root tokens captured under the active demand.
    tokens: Vec<SyntaxToken>,
}

/// Bound walk for `TreeCapture`.
struct TreeCaptureWalk<'a, T>(&'a mut TreeCapture, &'a T);

impl<'a, T> From<(&'a mut TreeCapture, &'a T)> for TreeCaptureWalk<'a, T> {
    fn from((consumer, tree): (&'a mut TreeCapture, &'a T)) -> Self {
        Self(consumer, tree)
    }
}

impl TreeConsumerServicePort for TreeCapture {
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
        = TreeCaptureWalk<'a, T>
    where
        Self: 'a;
    type LexicalWalk<'a, L: LexicalFileServicePort + 'a>
        = NoopLex
    where
        Self: 'a;
}

impl<T: SyntaxTreeServicePort> TreeWalkServicePort for TreeCaptureWalk<'_, T> {
    fn run(&mut self) -> Result<(), WalkError> {
        let root = self.1.root();
        let mut toks = SyntaxTokenList(Vec::new());
        self.1.tokens(root, TokenSelection::All, &mut toks);
        self.0.tokens.extend(toks.0);
        let mut stack = vec![root];
        let mut children = NodeList(Vec::new());
        while let Some(node) = stack.pop() {
            let info = self.1.node(node);
            self.0.nodes.push((info.kind.0, info.field));
            children.0.clear();
            self.1.children(node, &mut children);
            for child in children.0.iter().rev().copied() {
                stack.push(child);
            }
        }
        Ok(())
    }
}

/// Consumer validating `has_token_kind` against every emitted token including whitespace and dedents.
#[derive(Default)]
struct TokenPresenceChecker {
    /// Total emitted tokens verified.
    checked: usize,
    /// Non-empty whitespace trivia tokens observed.
    whitespace_count: usize,
    /// Zero-width dedent tokens observed.
    zero_width_dedent_count: usize,
}

/// Bound walk for `TokenPresenceChecker`.
struct TokenPresenceWalk<'a, T>(&'a mut TokenPresenceChecker, &'a T);

impl<'a, T> From<(&'a mut TokenPresenceChecker, &'a T)> for TokenPresenceWalk<'a, T> {
    fn from((consumer, tree): (&'a mut TokenPresenceChecker, &'a T)) -> Self {
        Self(consumer, tree)
    }
}

impl TreeConsumerServicePort for TokenPresenceChecker {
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
        assert!(span.start <= span.end, "ordered diagnostic span");
    }

    type Walk<'a, T: SyntaxTreeServicePort + 'a>
        = TokenPresenceWalk<'a, T>
    where
        Self: 'a;
    type LexicalWalk<'a, L: LexicalFileServicePort + 'a>
        = NoopLex
    where
        Self: 'a;
}

impl<T: SyntaxTreeServicePort> TreeWalkServicePort for TokenPresenceWalk<'_, T> {
    fn run(&mut self) -> Result<(), WalkError> {
        let mut stack = vec![self.1.root()];
        let whitespace_kind = syntax_types::kind_bits(Kind::Extra(Extra::Whitespace));
        let dedent_kind = syntax_types::kind_bits(Kind::Token(Token::Dedent));
        let mut children = NodeList(Vec::new());
        let mut toks = SyntaxTokenList(Vec::new());
        while let Some(node) = stack.pop() {
            toks.0.clear();
            self.1.tokens(node, TokenSelection::All, &mut toks);
            for tok in &toks.0 {
                assert_eq!(self.1.has_token_kind(tok.kind), Flag::Raised);
                if tok.kind == whitespace_kind && tok.span.start < tok.span.end {
                    self.0.whitespace_count += 1;
                }
                if tok.kind == dedent_kind && tok.span.start == tok.span.end {
                    self.0.zero_width_dedent_count += 1;
                }
                self.0.checked += 1;
            }
            children.0.clear();
            self.1.children(node, &mut children);
            for child in children.0.iter().rev().copied() {
                stack.push(child);
            }
        }
        Ok(())
    }
}

/// Consumer collecting operator token texts reported by `SyntaxTreeServicePort::operator`.
struct OpCollector {
    /// Source slices for every `NodeOperator::Present` encountered.
    ops: Vec<String>,
    /// Original source text.
    src: &'static str,
}

/// Bound walk for `OpCollector`.
struct OpWalk<'a, T>(&'a mut OpCollector, &'a T);

impl<'a, T> From<(&'a mut OpCollector, &'a T)> for OpWalk<'a, T> {
    fn from((consumer, tree): (&'a mut OpCollector, &'a T)) -> Self {
        Self(consumer, tree)
    }
}

impl TreeConsumerServicePort for OpCollector {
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
        = OpWalk<'a, T>
    where
        Self: 'a;
    type LexicalWalk<'a, L: LexicalFileServicePort + 'a>
        = NoopLex
    where
        Self: 'a;
}

impl<T: SyntaxTreeServicePort> TreeWalkServicePort for OpWalk<'_, T> {
    fn run(&mut self) -> Result<(), WalkError> {
        let mut stack = vec![self.1.root()];
        let mut kids = NodeList(Vec::new());
        while let Some(node) = stack.pop() {
            if let NodeOperator::Present { span, .. } = self.1.operator(node) {
                let lo = usize::try_from(u32::from(span.start)).unwrap_or(0);
                let hi = usize::try_from(u32::from(span.end)).unwrap_or(0);
                let slice = self.0.src.get(lo..hi).unwrap_or_default().to_owned();
                self.0.ops.push(slice);
            }
            kids.0.clear();
            self.1.children(node, &mut kids);
            for &child in kids.0.iter().rev() {
                stack.push(child);
            }
        }
        Ok(())
    }
}

fn open<P, C>(
    adapter: &P,
    consumer: &mut C,
    storage: &mut P::Storage,
    file: &str,
    source: &[u8],
) -> Result<SyntaxAcceptance, WalkError>
where
    P: SyntaxTreeOutboundPort,
    C: TreeConsumerServicePort,
{
    let mut session = P::Session::from((adapter, TreeSessionContext { consumer, storage }));
    session.open_tree(NameText::from(file), ByteSlice::from(source))
}

fn collect_facts(node: Node, property: SyntaxProperty, file: &str, source: &[u8]) -> FactCollector {
    let adapter = make_adapter(QuietKit);
    let mut storage = adapter.storage();
    let mut collector = FactCollector {
        target_kind: syntax_types::kind_bits(Kind::Node(node)).0,
        property,
        values: Vec::new(),
        tags: Vec::new(),
    };
    assert_eq!(
        open(&adapter, &mut collector, &mut storage, file, source),
        Ok(SyntaxAcceptance::Accepted)
    );
    collector
}

/// Behavioral scenarios exercised against `ruff_tree`.
#[derive(Clone, Copy, Debug)]
enum Scenario {
    SharedContract,
    Dormancy,
    AsyncAndFacts,
    RejectedInputs,
    MappingFStringAndTrailingTokens,
    TokenPresenceMask,
    OperatorSpans,
    DirectFieldRolesAndTString,
    Capabilities,
}

type Input = Scenario;
type Value = ();
type Failure = WalkError;

const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("ruff_tree_satisfies_shared_contract"),
        word: Word::Succeeds,
        input: || Scenario::SharedContract,
        expect: Expect::Value(()),
    },
    Case {
        name: CaseName("lazy_tokens_comments_and_facts_stay_dormant_when_unqueried"),
        word: Word::Succeeds,
        input: || Scenario::Dormancy,
        expect: Expect::Value(()),
    },
    Case {
        name: CaseName("async_kinds_operator_tags_and_python_facts_resolve_directly"),
        word: Word::Succeeds,
        input: || Scenario::AsyncAndFacts,
        expect: Expect::Value(()),
    },
    Case {
        name: CaseName("syntax_errors_and_invalid_utf8_report_rejected"),
        word: Word::Succeeds,
        input: || Scenario::RejectedInputs,
        expect: Expect::Value(()),
    },
    Case {
        name: CaseName(
            "standalone_impure_expressions_mapping_fields_fstring_spec_and_trailing_tokens",
        ),
        word: Word::Succeeds,
        input: || Scenario::MappingFStringAndTrailingTokens,
        expect: Expect::Value(()),
    },
    Case {
        name: CaseName("token_presence_mask_covers_whitespace_and_zero_width_dedent_tokens"),
        word: Word::Succeeds,
        input: || Scenario::TokenPresenceMask,
        expect: Expect::Value(()),
    },
    Case {
        name: CaseName("operator_returns_present_span_for_python_expressions"),
        word: Word::Succeeds,
        input: || Scenario::OperatorSpans,
        expect: Expect::Value(()),
    },
    Case {
        name: CaseName("direct_children_cover_asdl_field_roles_and_template_strings"),
        word: Word::Succeeds,
        input: || Scenario::DirectFieldRolesAndTString,
        expect: Expect::Value(()),
    },
    Case {
        name: CaseName(
            "ruff_tree_capabilities_report_dict_multi_valued_fields_and_supported_properties",
        ),
        word: Word::Succeeds,
        input: || Scenario::Capabilities,
        expect: Expect::Value(()),
    },
];

fn run_async_and_facts() {
    let async_fns = collect_facts(
        Node::AsyncFunctionDef,
        SyntaxProperty::StaticName,
        "async_mod.py",
        b"async def fetch():\n    return 1 + 2\n",
    );
    assert_eq!(
        async_fns.values,
        vec![Ok(SyntaxValue::Text("fetch".into()))]
    );

    let bin_ops = collect_facts(
        Node::BinOp,
        SyntaxProperty::ExpressionPure,
        "ops.py",
        b"a = 1 + 2\nb = f() * 3\n",
    );
    assert_eq!(
        bin_ops.tags,
        vec![
            OperatorTag::Kind(syntax_types::kind_bits(Kind::Token(Token::Plus))),
            OperatorTag::Kind(syntax_types::kind_bits(Kind::Token(Token::Star))),
        ]
    );
    assert_eq!(
        bin_ops.values,
        vec![
            Ok(SyntaxValue::Number(1_i64.into())),
            Ok(SyntaxValue::Number(0_i64.into())),
        ]
    );

    let strings = collect_facts(
        Node::Constant,
        SyntaxProperty::StringDecoded,
        "strs.py",
        b"x = 'a\\nb'\ny = r'raw'\n",
    );
    assert_eq!(
        strings.values,
        vec![
            Ok(SyntaxValue::Text("a\nb".into())),
            Ok(SyntaxValue::Text("raw".into())),
        ]
    );
}

fn run_mapping_fstring_and_trailing_tokens() {
    let calls = collect_facts(
        Node::Call,
        SyntaxProperty::ExpressionPure,
        "call.py",
        b"f()\n",
    );
    assert_eq!(calls.values, vec![Ok(SyntaxValue::Number(0_i64.into()))]);

    let adapter = make_adapter(QuietKit);
    let mut storage = adapter.storage();
    let mut tree_capture = TreeCapture::default();
    assert_eq!(
        open(
            &adapter,
            &mut tree_capture,
            &mut storage,
            "edge.py",
            b"match d:\n    case {1: a, 2: b}:\n        s = f'{x:>{w}}'   ",
        ),
        Ok(SyntaxAcceptance::Accepted)
    );
    let node_index = crate::domain::node::factory::new(QuietKit);
    let keys_code = node_index.field_code(Field::Keys);
    let patterns_code = node_index.field_code(Field::Patterns);
    let spec_code = node_index.field_code(Field::FormatSpec);
    let key_count = tree_capture
        .nodes
        .iter()
        .filter(|entry| entry.1 == keys_code)
        .count();
    let pat_count = tree_capture
        .nodes
        .iter()
        .filter(|entry| entry.1 == patterns_code)
        .count();
    let has_format_spec = tree_capture.nodes.iter().any(|entry| {
        entry.0 == syntax_types::kind_bits(Kind::Node(Node::JoinedStr)).0 && entry.1 == spec_code
    });
    assert_eq!(key_count, 2);
    assert_eq!(pat_count, 2);
    assert!(has_format_spec, "format spec joined str present");
    assert!(
        tree_capture
            .tokens
            .iter()
            .any(|tok| u32::from(tok.span.end) == 58),
        "trailing whitespace token present",
    );
}

fn run_direct_field_roles_and_tstring() {
    let adapter = make_adapter(QuietKit);
    let mut storage = adapter.storage();
    let mut capture = TreeCapture::default();
    assert_eq!(
        open(
            &adapter,
            &mut capture,
            &mut storage,
            "fields.py",
            b"os.sep\nyes if asked else no\nlow < middle < high\ns = t'hi {x}'\n",
        ),
        Ok(SyntaxAcceptance::Accepted)
    );
    let node_index = crate::domain::node::factory::new(QuietKit);
    let attr_code = node_index.field_code(Field::Attr);
    let cmp_code = node_index.field_code(Field::Comparators);
    let interp_kind = syntax_types::kind_bits(Kind::Node(Node::Interpolation)).0;
    assert!(
        capture.nodes.iter().any(|entry| entry.1 == attr_code),
        "attribute field present",
    );
    assert_eq!(
        capture
            .nodes
            .iter()
            .filter(|entry| entry.1 == cmp_code)
            .count(),
        2
    );
    assert!(
        capture.nodes.iter().any(|entry| entry.0 == interp_kind),
        "interpolation node present",
    );
}

fn run_dormancy() -> Result<(), WalkError> {
    let spy = PointSpy::default();
    let adapter = make_adapter(spy.clone());
    let mut storage = adapter.storage();
    let mut consumer = DormancyConsumer;
    let status = open(
        &adapter,
        &mut consumer,
        &mut storage,
        "dormant.py",
        b"# hi\ndef f():\n    return 1 + 2\n",
    )?;
    assert_eq!(status, SyntaxAcceptance::Accepted);
    let recorded = spy.points.lock().expect("spy lock");
    assert!(
        !recorded.iter().any(|point| point.contains(".tokens")),
        "tokens stayed dormant",
    );
    assert!(
        !recorded.iter().any(|point| point.contains(".comments")),
        "comments stayed dormant",
    );
    assert!(
        !recorded.iter().any(|point| point.contains(".fact")),
        "facts stayed dormant",
    );
    Ok(())
}

fn run_rejected_inputs() -> Result<(), WalkError> {
    let adapter = make_adapter(QuietKit);
    let mut storage = adapter.storage();
    let mut consumer = DormancyConsumer;
    let syntax_err = open(
        &adapter,
        &mut consumer,
        &mut storage,
        "broken.py",
        b"def broken(:\n    pass\n",
    )?;
    assert_eq!(syntax_err, SyntaxAcceptance::Rejected);
    let utf8_err = open(
        &adapter,
        &mut consumer,
        &mut storage,
        "bad_utf8.py",
        b"x = '\xff'\n",
    )?;
    assert_eq!(utf8_err, SyntaxAcceptance::Rejected);
    Ok(())
}

fn run_token_presence() -> Result<(), WalkError> {
    let adapter = make_adapter(QuietKit);
    let mut storage = adapter.storage();
    let mut checker = TokenPresenceChecker::default();
    let status = open(
        &adapter,
        &mut checker,
        &mut storage,
        "indent.py",
        b"def f():\n    x = 1\ny = 2\n",
    )?;
    assert_eq!(status, SyntaxAcceptance::Accepted);
    assert!(checker.checked >= 6, "emitted tokens checked");
    assert!(checker.whitespace_count >= 1, "whitespace token counted");
    assert!(
        checker.zero_width_dedent_count >= 1,
        "zero-width dedent counted",
    );
    Ok(())
}

fn run_operator_spans() -> Result<(), WalkError> {
    let adapter = make_adapter(QuietKit);
    let mut storage = adapter.storage();
    let src = "a = 1 + 2\nb += 3\nc = not x\nd = y == z\n";
    let mut col = OpCollector {
        ops: Vec::new(),
        src,
    };
    let status = open(&adapter, &mut col, &mut storage, "ops.py", src.as_bytes())?;
    assert_eq!(status, SyntaxAcceptance::Accepted);
    assert_eq!(col.ops, vec!["+", "+=", "not", "=="]);
    Ok(())
}

fn subject(scenario: Input) -> Result<Value, Failure> {
    match scenario {
        Scenario::SharedContract => {
            crate::outbound::syntax_tree::fixtures::contract::check(&make_adapter(QuietKit));
        }
        Scenario::Dormancy => return run_dormancy(),
        Scenario::AsyncAndFacts => run_async_and_facts(),
        Scenario::RejectedInputs => return run_rejected_inputs(),
        Scenario::MappingFStringAndTrailingTokens => run_mapping_fstring_and_trailing_tokens(),
        Scenario::TokenPresenceMask => return run_token_presence(),
        Scenario::OperatorSpans => return run_operator_spans(),
        Scenario::DirectFieldRolesAndTString => run_direct_field_roles_and_tstring(),
        Scenario::Capabilities => run_capabilities(),
    }
    Ok(())
}

#[test]
fn succeeds() {
    let nodes = crate::domain::node::factory::new(QuietKit);
    crate::outbound::syntax_tree::fixtures::contract::check(&factory::new(
        Settings::latest(),
        QuietKit,
        nodes,
    ));
    cases::run(CASES, Word::Succeeds, subject);
}

fn run_capabilities() {
    let provider = crate::factory::new(QuietKit, Settings::latest());
    let caps = provider.capabilities();
    let single_state = MultiValuedFields::EMPTY[FieldCode(0_u16)];
    let multi_state = (MultiValuedFields::EMPTY | FieldCode(1_u16))[FieldCode(1_u16)];

    assert_eq!(
        caps.multi_valued_fields[FieldCode::from(Field::Keys)],
        multi_state,
        "Python dict Keys must be marked multi-valued"
    );
    assert_eq!(
        caps.multi_valued_fields[FieldCode::from(Field::Values)],
        multi_state,
        "Python dict Values must be marked multi-valued"
    );
    assert_eq!(
        caps.multi_valued_fields[FieldCode::from(Field::Func)],
        single_state,
        "Python Call Func must stay singleton"
    );
    assert_eq!(
        caps.multi_valued_fields[FieldCode::from(Field::Left)],
        single_state,
        "Python BinOp Left must stay singleton"
    );

    let supported_state = SyntaxPropertyMask::ALL[SyntaxProperty::StaticName];
    let unsupported_state = SyntaxPropertyMask::EMPTY[SyntaxProperty::StaticName];
    for prop in [
        SyntaxProperty::StaticName,
        SyntaxProperty::QualifiedName,
        SyntaxProperty::StringDecoded,
        SyntaxProperty::NumericOrder,
        SyntaxProperty::ConstantKey,
        SyntaxProperty::BindingTarget,
        SyntaxProperty::ScopeId,
    ] {
        assert_eq!(
            caps.supported_properties[prop], supported_state,
            "ruff_tree must report {prop:?} as supported"
        );
    }
    for prop in [
        SyntaxProperty::RangeStart,
        SyntaxProperty::RangeEnd,
        SyntaxProperty::NumericExact,
        SyntaxProperty::DecorationTarget,
        SyntaxProperty::FlowReachable,
        SyntaxProperty::PatternStatus,
    ] {
        assert_eq!(
            caps.supported_properties[prop], unsupported_state,
            "ruff_tree must report {prop:?} as unsupported"
        );
    }
    assert_eq!(
        caps.static_name_raw_bytes,
        RawNameNormalization::VerbatimOrBackslashEscaped
    );
}
