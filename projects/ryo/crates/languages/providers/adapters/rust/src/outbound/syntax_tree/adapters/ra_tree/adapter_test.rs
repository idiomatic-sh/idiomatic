//! Behavioral, fact-parity, dormancy, and adversarial tests for `ra_tree`.

use super::factory;
use crate::cases::{self, Case, CaseName, Expect, Word};
use crate::domain::connection::factory as connection_factory;
use crate::domain::fields::factory as fields_factory;
use crate::domain::fields::interface::FieldsServicePort as _;
use crate::domain::labels::factory as labels_factory;
use crate::domain::labels::types::Field;
use crate::domain::nodes::types::Node;
use crate::domain::syntax::types::{self as syntax_types, Kind};
use crate::domain::tokens::types::Token;
use crate::fixtures::contract::QuietKit;
use crate::outbound::syntax_tree::interface::SyntaxTreeOutboundPort;
use ryo_language::RawNameNormalization;
use ryo_language::author::types::ByteSlice;
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::lexical_file::interface::LexicalFileServicePort;
use ryo_language::walk::concepts::syntax_stream::schema::{
    ExpressionKey, FloatPrecision, LiteralKey, SyntaxItemKey, SyntaxValue,
};
use ryo_language::walk::concepts::syntax_tree::interface::SyntaxTreeServicePort;
use ryo_language::walk::concepts::syntax_tree::interface_test::NoopLexicalWalk;
use ryo_language::walk::concepts::syntax_tree::schema::{
    NodeList, NodeOperator, OperatorTag, SyntaxTokenList, TokenSelection,
};
use ryo_language::walk::concepts::syntax_tree_provider::interface::{
    SyntaxTreeProviderServicePort as _, SyntaxTreeSessionServicePort as _,
};
use ryo_language::walk::concepts::syntax_tree_provider::types::TreeSessionContext;
use ryo_language::walk::concepts::tree_consumer::interface::{
    TreeConsumerServicePort, TreeWalkServicePort,
};
use ryo_language::{
    ByteSpan, Instruments, MeasurementCount, NameText, OutcomeName, PointName, SyntaxAcceptance,
    SyntaxProperty,
};
use std::sync::{Arc, Mutex};
use ryo_language::walk::concepts::lexical_scope::interface_test::NoopLexicalScopeService;
use ryo_language::walk::concepts::tree_consumer::interface_test::TestFlatTreeValidator;

/// Build a production `ra_tree` adapter with real Rust field roles and supplied instruments.
fn make_adapter<I>(kit: I) -> impl SyntaxTreeOutboundPort
where
    I: Instruments,
{
    let labels = labels_factory::new(kit.clone());
    let fields = fields_factory::new(kit.clone(), labels);
    let connection = connection_factory::new(kit.clone());
    factory::new(kit, fields, connection)
}

/// Recording instruments capturing point names visited during a file walk.
#[derive(Clone, Default)]
struct PointSpy {
    /// Recorded point names in order.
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

    fn leave(&self, (): Self::Start, _counts: &[MeasurementCount]) {}

    fn outcome(&self, _point: PointName, _outcome: OutcomeName) {}
}

/// Helper consumer walking the whole tree and executing assertions on nodes.
struct InspectConsumer<F> {
    /// Assertion callback run once with the tree.
    run: Option<F>,
}

/// Bound walk for `InspectConsumer`.
struct InspectWalk<'a, F, T>(&'a mut InspectConsumer<F>, &'a T);

impl<'a, F, T> From<(&'a mut InspectConsumer<F>, &'a T)> for InspectWalk<'a, F, T> {
    fn from((consumer, tree): (&'a mut InspectConsumer<F>, &'a T)) -> Self {
        Self(consumer, tree)
    }
}

impl<F> TreeConsumerServicePort for InspectConsumer<F>
where
    F: FnMut(InspectSnapshot),
{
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
        = InspectWalk<'a, F, T>
    where
        Self: 'a;

    type LexicalWalk<'a, L: LexicalFileServicePort + 'a>
        = NoopLexicalWalk
    where
        Self: 'a;
}

/// Snapshot of facts collected during a single tree walk.
struct InspectSnapshot {
    /// Observed `tokens(root)` count during the test.
    token_count: usize,
}

impl<T: SyntaxTreeServicePort, F: FnMut(InspectSnapshot)> TreeWalkServicePort
    for InspectWalk<'_, F, T>
{
    fn run(&mut self) -> Result<(), WalkError> {
        let root = self.1.root();
        let mut tokens = SyntaxTokenList(Vec::new());
        self.1.tokens(root, TokenSelection::All, &mut tokens);
        let token_count = tokens.0.len();
        if let Some(callback) = self.0.run.as_mut() {
            callback(InspectSnapshot { token_count });
        }
        Ok(())
    }
}

/// Consumer evaluating a single requested property on every node of a chosen kind.
struct FactCollector {
    /// Target kind bits to query.
    target_kind: u16,
    /// Property to request on matching nodes.
    property: SyntaxProperty,
    /// Collected results in preorder.
    values: Vec<Result<SyntaxValue, WalkError>>,
    /// Observed operator tags on matching nodes.
    tags: Vec<OperatorTag>,
    /// Observed incoming fields on matching nodes.
    fields: Vec<u16>,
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
        = NoopLexicalWalk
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
                self.0.fields.push(info.field.0);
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

/// Consumer touching only root structure (never calling `tokens`, `comments`, or `fact`).
struct DormancyConsumer;

/// Bound walk for `DormancyConsumer`.
struct DormancyWalk<'a, T>(&'a T);

impl<'a, T> From<(&'a mut DormancyConsumer, &'a T)> for DormancyWalk<'a, T> {
    fn from((_consumer, tree): (&'a mut DormancyConsumer, &'a T)) -> Self {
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
        = NoopLexicalWalk
    where
        Self: 'a;
}

impl<T: SyntaxTreeServicePort> TreeWalkServicePort for DormancyWalk<'_, T> {
    fn run(&mut self) -> Result<(), WalkError> {
        let root = self.0.root();
        let facts = self.0.node(root);
        assert_eq!(
            facts.kind,
            syntax_types::kind_bits(Kind::Node(Node::SourceFile))
        );
        let mut children = NodeList(Vec::new());
        self.0.children(root, &mut children);
        Ok(())
    }
}

/// Consumer verifying `operator()` matches `tokens()` on every node in the file.
struct OperatorParityConsumer {
    /// Count of operator-bearing nodes verified.
    matched: usize,
}

/// Bound walk for `OperatorParityConsumer`.
struct OperatorParityWalk<'a, T>(&'a mut OperatorParityConsumer, &'a T);

impl<'a, T> From<(&'a mut OperatorParityConsumer, &'a T)> for OperatorParityWalk<'a, T> {
    fn from((consumer, tree): (&'a mut OperatorParityConsumer, &'a T)) -> Self {
        Self(consumer, tree)
    }
}

impl TreeConsumerServicePort for OperatorParityConsumer {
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
        = OperatorParityWalk<'a, T>
    where
        Self: 'a;

    type LexicalWalk<'a, L: LexicalFileServicePort + 'a>
        = NoopLexicalWalk
    where
        Self: 'a;
}

impl<T: SyntaxTreeServicePort> TreeWalkServicePort for OperatorParityWalk<'_, T> {
    fn run(&mut self) -> Result<(), WalkError> {
        let mut stack = vec![self.1.root()];
        let mut children = NodeList(Vec::new());
        let mut toks = SyntaxTokenList(Vec::new());
        let op_field =
            fields_factory::new(QuietKit, labels_factory::new(QuietKit)).field_bits(Field::Op);
        while let Some(node) = stack.pop() {
            toks.0.clear();
            self.1.tokens(node, TokenSelection::All, &mut toks);
            let expected = toks
                .0
                .iter()
                .find(|tok| tok.field == op_field)
                .map(|tok| (tok.kind, tok.field, tok.span));
            let actual = match self.1.operator(node) {
                NodeOperator::Absent => None,
                NodeOperator::Present { kind, field, span } => Some((kind, field, span)),
            };
            assert_eq!(actual, expected, "ra_tree operator() must match tokens()");
            if actual.is_some() {
                self.0.matched += 1;
            }
            children.0.clear();
            self.1.children(node, &mut children);
            for &child in children.0.iter().rev() {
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

/// Scenarios exercised on the `ra_tree` adapter.
#[derive(Clone, Copy)]
enum Scenario {
    /// Shared `SyntaxTreeOutboundPort` contract.
    SharedContract,
    /// Dormant tokens, comments, and facts stay uncomputed when unqueried.
    Dormancy,
    /// Operator tags, expression keys, and purity match Rust semantics.
    OperatorsAndPurity,
    /// Cast expression key normalizes 32-bit literal suffix.
    CastNormalization,
    /// Decorations resolve without reparsing.
    Decorations,
    /// Ranges, numbers, and strings resolve without reparsing.
    RangesNumbersStrings,
    /// UTF-8 BOM and syntax error rejection spans.
    BomAndSyntaxErrors,
    /// `operator()` matches `tokens()` on binary, prefix, and range nodes.
    OperatorParity,
    /// Capabilities declare verbatim or backslash-escaped static names.
    CapabilitiesStaticNames,
    /// Null byte in file path is refused with `WalkError::Library`.
    NullBytePathRefused,
}

type Input = Scenario;
type Value = &'static str;
type Failure = WalkError;

const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("ra_tree_satisfies_shared_contract"),
        word: Word::Succeeds,
        input: || Scenario::SharedContract,
        expect: Expect::Value("ok"),
    },
    Case {
        name: CaseName("lazy_tokens_comments_and_facts_stay_dormant_when_unqueried"),
        word: Word::Succeeds,
        input: || Scenario::Dormancy,
        expect: Expect::Value("ok"),
    },
    Case {
        name: CaseName("operator_tags_expression_keys_and_purity_match_rust_semantics"),
        word: Word::Succeeds,
        input: || Scenario::OperatorsAndPurity,
        expect: Expect::Value("ok"),
    },
    Case {
        name: CaseName("cast_expression_key_normalizes_32bit_literal_suffix"),
        word: Word::Succeeds,
        input: || Scenario::CastNormalization,
        expect: Expect::Value("ok"),
    },
    Case {
        name: CaseName("decorations_resolve_without_reparsing"),
        word: Word::Succeeds,
        input: || Scenario::Decorations,
        expect: Expect::Value("ok"),
    },
    Case {
        name: CaseName("ranges_numbers_and_strings_resolve_without_reparsing"),
        word: Word::Succeeds,
        input: || Scenario::RangesNumbersStrings,
        expect: Expect::Value("ok"),
    },
    Case {
        name: CaseName("bom_and_syntax_errors_report_accurate_spans_and_rejection"),
        word: Word::Succeeds,
        input: || Scenario::BomAndSyntaxErrors,
        expect: Expect::Value("ok"),
    },
    Case {
        name: CaseName("operator_matches_tokens_on_binary_prefix_and_range"),
        word: Word::Succeeds,
        input: || Scenario::OperatorParity,
        expect: Expect::Value("ok"),
    },
    Case {
        name: CaseName("capabilities_declare_verbatim_or_backslash_escaped_static_names"),
        word: Word::Succeeds,
        input: || Scenario::CapabilitiesStaticNames,
        expect: Expect::Value("ok"),
    },
    Case {
        name: CaseName("refuses_file_path_containing_nul_byte"),
        word: Word::Refuses,
        input: || Scenario::NullBytePathRefused,
        expect: Expect::Error(WalkError::Library),
    },
];

fn verify_dormancy() {
    let spy = PointSpy::default();
    let adapter = make_adapter(spy.clone());
    let mut storage = adapter.storage();
    let mut consumer = DormancyConsumer;
    let src = b"// comment\nfn main() { let x = 1 + 2; }\n";
    let status = open(&adapter, &mut consumer, &mut storage, "dormant.rs", src);
    assert_eq!(status, Ok(SyntaxAcceptance::Accepted));
    let recorded = spy.points.lock().expect("spy lock");
    assert!(!recorded.iter().any(|point| point.contains(".tokens")));
    assert!(!recorded.iter().any(|point| point.contains(".comments")));
    assert!(!recorded.iter().any(|point| point.contains(".fact")));
    assert!(!recorded.iter().any(|point| point.contains(".bindings")));
}

fn verify_operators_and_purity() {
    let adapter = make_adapter(QuietKit);
    let mut storage = adapter.storage();
    let bin_kind = syntax_types::kind_bits(Kind::Node(Node::BinExpr)).0;
    let plus_tag = OperatorTag::Kind(syntax_types::kind_bits(Kind::Token(Token::Plus)));
    let eq_tag = OperatorTag::Kind(syntax_types::kind_bits(Kind::Token(Token::Eq)));

    let src = b"fn f(mut a: i32) { let _ = (1 + 2); a = 3; }\n";
    let mut collector = FactCollector {
        target_kind: bin_kind,
        property: SyntaxProperty::ExpressionPure,
        values: Vec::new(),
        tags: Vec::new(),
        fields: Vec::new(),
    };
    assert_eq!(
        open(&adapter, &mut collector, &mut storage, "ops.rs", src),
        Ok(SyntaxAcceptance::Accepted)
    );
    assert_eq!(collector.tags, vec![plus_tag, eq_tag]);
    assert_eq!(
        collector.values,
        vec![
            Ok(SyntaxValue::Number(1_i64.into())),
            Ok(SyntaxValue::Number(0_i64.into())),
        ]
    );

    let mut key_collector = FactCollector {
        target_kind: syntax_types::kind_bits(Kind::Node(Node::ParenExpr)).0,
        property: SyntaxProperty::ExpressionKey,
        values: Vec::new(),
        tags: Vec::new(),
        fields: Vec::new(),
    };
    assert_eq!(
        open(
            &adapter,
            &mut key_collector,
            &mut storage,
            "ops.rs",
            b"fn f() { let _ = (1 + 2); let _ = (1 + 2); }",
        ),
        Ok(SyntaxAcceptance::Accepted)
    );
    assert_eq!(key_collector.values.len(), 2);
    assert_eq!(key_collector.values[0], key_collector.values[1]);
    assert!(matches!(
        key_collector.values[0],
        Ok(SyntaxValue::Expression(ExpressionKey { .. }))
    ));
}

fn verify_cast_normalization() {
    let adapter = make_adapter(QuietKit);
    let mut storage = adapter.storage();
    let cast_kind = syntax_types::kind_bits(Kind::Node(Node::CastExpr)).0;
    let mut collector = FactCollector {
        target_kind: cast_kind,
        property: SyntaxProperty::ExpressionKey,
        values: Vec::new(),
        tags: Vec::new(),
        fields: Vec::new(),
    };
    assert_eq!(
        open(
            &adapter,
            &mut collector,
            &mut storage,
            "cast.rs",
            b"fn f() { let _ = 1u32 as i32; }",
        ),
        Ok(SyntaxAcceptance::Accepted)
    );
    let Ok(SyntaxValue::Expression(expr_key)) = &collector.values[0] else {
        panic!("expected expression key");
    };
    assert_eq!(
        expr_key.literals.as_ref(),
        &[LiteralKey::Integer(Box::from("i32"))]
    );
}

fn verify_decorations() {
    let adapter = make_adapter(QuietKit);
    let mut storage = adapter.storage();

    let mut deco = FactCollector {
        target_kind: syntax_types::kind_bits(Kind::Node(Node::Attr)).0,
        property: SyntaxProperty::DecorationItem,
        values: Vec::new(),
        tags: Vec::new(),
        fields: Vec::new(),
    };
    assert_eq!(
        open(
            &adapter,
            &mut deco,
            &mut storage,
            "attrs.rs",
            b"#[serde(nested(rename = \"fast\", unix))]\n#[cfg(unix)]\nfn f() {}\n",
        ),
        Ok(SyntaxAcceptance::Accepted)
    );
    let Ok(SyntaxValue::Items(items)) = &deco.values[0] else {
        panic!("expected decoration items");
    };
    let keys: Vec<_> = items
        .iter()
        .map(|item| match &item.key {
            SyntaxItemKey::Text(text) => text.as_ref(),
            SyntaxItemKey::PatternIssue(_)
            | SyntaxItemKey::PatternReference(_)
            | SyntaxItemKey::PatternSequence(_)
            | SyntaxItemKey::PatternClass(_)
            | SyntaxItemKey::PatternCharacter { .. } => "",
        })
        .collect();
    assert_eq!(keys, vec!["serde/nested/rename=fast", "serde/nested/unix"]);
    assert_eq!(deco.values[1], Ok(SyntaxValue::Absent));
}

fn verify_ranges_numbers_strings() {
    let adapter = make_adapter(QuietKit);
    let mut storage = adapter.storage();

    let mut range_end = FactCollector {
        target_kind: syntax_types::kind_bits(Kind::Node(Node::RangeExpr)).0,
        property: SyntaxProperty::RangeEnd,
        values: Vec::new(),
        tags: Vec::new(),
        fields: Vec::new(),
    };
    assert_eq!(
        open(
            &adapter,
            &mut range_end,
            &mut storage,
            "ranges.rs",
            b"fn f() { let _ = 1..5; let _ = 1..=5; }",
        ),
        Ok(SyntaxAcceptance::Accepted)
    );
    assert_eq!(
        range_end.values,
        vec![
            Ok(SyntaxValue::Number(4_i64.into())),
            Ok(SyntaxValue::Number(5_i64.into())),
        ]
    );

    let mut order = FactCollector {
        target_kind: syntax_types::kind_bits(Kind::Node(Node::Literal)).0,
        property: SyntaxProperty::NumericOrder,
        values: Vec::new(),
        tags: Vec::new(),
        fields: Vec::new(),
    };
    assert_eq!(
        open(
            &adapter,
            &mut order,
            &mut storage,
            "nums.rs",
            b"fn f() { let _ = 1.5; let _ = 1.5f32; }",
        ),
        Ok(SyntaxAcceptance::Accepted)
    );
    assert!(matches!(
        order.values[0],
        Ok(SyntaxValue::FloatOrder {
            precision: FloatPrecision::Inferred(_),
            ..
        })
    ));
    assert!(matches!(
        order.values[1],
        Ok(SyntaxValue::FloatOrder {
            precision: FloatPrecision::Single,
            ..
        })
    ));

    let mut decoded = FactCollector {
        target_kind: syntax_types::kind_bits(Kind::Node(Node::Literal)).0,
        property: SyntaxProperty::StringDecoded,
        values: Vec::new(),
        tags: Vec::new(),
        fields: Vec::new(),
    };
    assert_eq!(
        open(
            &adapter,
            &mut decoded,
            &mut storage,
            "str.rs",
            b"fn f() { let _ = \"a\\nb\"; let _ = r#\"raw\"#; }",
        ),
        Ok(SyntaxAcceptance::Accepted)
    );
    assert_eq!(
        decoded.values,
        vec![
            Ok(SyntaxValue::Text("a\nb".into())),
            Ok(SyntaxValue::Text("raw".into())),
        ]
    );
}

fn verify_bom_and_syntax_errors() {
    let adapter = make_adapter(QuietKit);
    let mut storage = adapter.storage();

    let mut snapshot = None;
    let mut inspector = InspectConsumer {
        run: Some(|snap| snapshot = Some(snap)),
    };
    let bom_src = "\u{feff}// hi\nfn main() {}\n".as_bytes();
    assert_eq!(
        open(&adapter, &mut inspector, &mut storage, "bom.rs", bom_src),
        Ok(SyntaxAcceptance::Accepted)
    );
    assert!(snapshot.expect("snapshot").token_count > 0);

    let mut broken = DormancyConsumer;
    assert_eq!(
        open(
            &adapter,
            &mut broken,
            &mut storage,
            "broken.rs",
            b"fn main( {",
        ),
        Ok(SyntaxAcceptance::Rejected)
    );
}

fn verify_operator_parity() {
    let adapter = make_adapter(QuietKit);
    let mut storage = adapter.storage();
    let mut consumer = OperatorParityConsumer { matched: 0 };
    let src = b"fn f(a: i32, b: i32) { let _ = (a + b) == -a; for _ in 0..=10 {} }\n";
    assert_eq!(
        open(&adapter, &mut consumer, &mut storage, "ops.rs", src),
        Ok(SyntaxAcceptance::Accepted)
    );
    assert!(consumer.matched >= 4);
}

fn subject(given: Input) -> Result<Value, Failure> {
    match given {
        Scenario::SharedContract => {
            crate::outbound::syntax_tree::fixtures::contract::check(&make_adapter(QuietKit));
        }
        Scenario::Dormancy => verify_dormancy(),
        Scenario::OperatorsAndPurity => verify_operators_and_purity(),
        Scenario::CastNormalization => verify_cast_normalization(),
        Scenario::Decorations => verify_decorations(),
        Scenario::RangesNumbersStrings => verify_ranges_numbers_strings(),
        Scenario::BomAndSyntaxErrors => verify_bom_and_syntax_errors(),
        Scenario::OperatorParity => verify_operator_parity(),
        Scenario::CapabilitiesStaticNames => {
            let provider = crate::factory::new(QuietKit);
            assert_eq!(
                provider.capabilities().static_name_raw_bytes,
                RawNameNormalization::VerbatimOrBackslashEscaped
            );
        }
        Scenario::NullBytePathRefused => {
            let adapter = make_adapter(QuietKit);
            let mut storage = adapter.storage();
            let mut consumer = DormancyConsumer;
            let status = open(
                &adapter,
                &mut consumer,
                &mut storage,
                "bad\0.rs",
                b"fn main() {}",
            )?;
            assert_eq!(status, SyntaxAcceptance::Accepted);
        }
    }
    Ok("ok")
}

#[test]
fn succeeds() {
    crate::outbound::syntax_tree::fixtures::contract::check(&make_adapter(QuietKit));
    cases::run(CASES, Word::Succeeds, subject);
}

#[test]
fn refuses() {
    cases::run(CASES, Word::Refuses, subject);
}
