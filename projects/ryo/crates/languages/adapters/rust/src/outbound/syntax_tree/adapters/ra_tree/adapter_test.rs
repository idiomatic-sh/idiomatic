//! Behavioral, fact-parity, dormancy, and adversarial tests for `ra_tree`.

use super::factory;
use crate::domain::nodes::types::Node;
use crate::domain::syntax::types::{self as syntax_types, Kind};
use crate::domain::tokens::types::Token;
use crate::fixtures::contract::QuietKit;
use crate::outbound::syntax_tree::interface::SyntaxTreeOutboundPort;
use ryo_language::author::types::ByteSlice;
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::syntax_stream::schema::{
    ExpressionKey, FloatPrecision, LiteralKey, SyntaxItemKey, SyntaxValue,
};
use ryo_language::walk::concepts::syntax_tree::interface::SyntaxTreeServicePort;
use ryo_language::walk::concepts::syntax_tree::schema::OperatorTag;
use ryo_language::walk::concepts::syntax_tree_provider::interface::SyntaxTreeSessionServicePort as _;
use ryo_language::walk::concepts::tree_consumer::interface::{
    TreeConsumerServicePort, TreeWalkServicePort,
};
use ryo_language::{
    Instruments, MeasurementCount, NameText, OutcomeName, PointName, SyntaxAcceptance,
    SyntaxProperty, TokenDemand,
};
use std::sync::{Arc, Mutex};

/// Build a production `ra_tree` adapter with real Rust field roles and supplied instruments.
fn make_adapter<I>(kit: I) -> impl SyntaxTreeOutboundPort
where
    I: Instruments,
{
    let labels = crate::domain::labels::factory::new(kit.clone());
    let fields = crate::domain::fields::factory::new(kit.clone(), labels);
    factory::new(kit, fields)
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
    fn finish_unreported(&mut self) {}

    type Walk<'a, T: SyntaxTreeServicePort + 'a>
        = InspectWalk<'a, F, T>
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
        let mut tokens = Vec::new();
        self.1.tokens(
            root,
            ryo_language::walk::concepts::syntax_tree::schema::TokenSelection::All,
            &mut tokens,
        );
        let token_count = tokens.len();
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
    fn finish_unreported(&mut self) {}

    type Walk<'a, T: SyntaxTreeServicePort + 'a>
        = FactWalk<'a, T>
    where
        Self: 'a;
}

impl<T: SyntaxTreeServicePort> TreeWalkServicePort for FactWalk<'_, T> {
    fn run(&mut self) -> Result<(), WalkError> {
        let mut stack = vec![self.1.root()];
        let mut children = Vec::new();
        while let Some(node) = stack.pop() {
            let info = self.1.node(node);
            if info.kind.0 == self.0.target_kind {
                self.0.tags.push(info.tag);
                self.0.fields.push(info.field.0);
                self.0.values.push(self.1.fact(node, self.0.property));
            }
            children.clear();
            self.1.children(node, &mut children);
            for child in children.iter().rev().copied() {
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
    fn finish_unreported(&mut self) {}

    type Walk<'a, T: SyntaxTreeServicePort + 'a>
        = DormancyWalk<'a, T>
    where
        Self: 'a;
}

impl<T: SyntaxTreeServicePort> TreeWalkServicePort for DormancyWalk<'_, T> {
    fn run(&mut self) -> Result<(), WalkError> {
        let root = self.0.root();
        let _facts = self.0.node(root);
        let mut children = Vec::new();
        self.0.children(root, &mut children);
        Ok(())
    }
}

fn open<P, C>(
    adapter: &P,
    consumer: &mut C,
    storage: &mut P::Storage,
    file: &str,
    source: &[u8],
    demand: TokenDemand,
) -> Result<SyntaxAcceptance, WalkError>
where
    P: SyntaxTreeOutboundPort,
    C: TreeConsumerServicePort,
{
    let mut session = P::Session::from((adapter, consumer, storage));
    session.open_tree(
        NameText::from(file),
        ByteSlice::from(source),
        demand,
        ryo_language::walk::concepts::syntax_tree::schema::FlowDemand::Dormant,
    )
}

#[test]
fn ra_tree_satisfies_shared_contract() {
    let adapter = make_adapter(QuietKit);
    crate::outbound::syntax_tree::fixtures::contract::check(&adapter);
}

#[test]
fn lazy_tokens_comments_and_facts_stay_dormant_when_unqueried() {
    let spy = PointSpy::default();
    let adapter = make_adapter(spy.clone());
    let mut storage = adapter.storage();
    let mut consumer = DormancyConsumer;
    let src = b"// comment\nfn main() { let x = 1 + 2; }\n";
    let status = open(
        &adapter,
        &mut consumer,
        &mut storage,
        "dormant.rs",
        src,
        TokenDemand::WithTokens,
    );
    assert_eq!(status, Ok(SyntaxAcceptance::Accepted));
    let recorded = spy.points.lock().expect("spy lock");
    assert!(!recorded.iter().any(|point| point.contains(".tokens")));
    assert!(!recorded.iter().any(|point| point.contains(".comments")));
    assert!(!recorded.iter().any(|point| point.contains(".fact")));
}

#[test]
fn operator_tags_expression_keys_and_purity_match_rust_semantics() {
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
        open(
            &adapter,
            &mut collector,
            &mut storage,
            "ops.rs",
            src,
            TokenDemand::NodesOnly
        ),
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
            TokenDemand::NodesOnly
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

#[test]
fn cast_expression_key_normalizes_32bit_literal_suffix() {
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
            TokenDemand::NodesOnly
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

#[test]
fn decorations_ranges_numbers_and_strings_resolve_without_reparsing() {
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
            TokenDemand::NodesOnly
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

#[test]
fn ranges_numbers_and_strings_resolve_without_reparsing() {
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
            TokenDemand::NodesOnly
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
            TokenDemand::NodesOnly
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
            TokenDemand::NodesOnly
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

#[test]
fn bom_and_syntax_errors_report_accurate_spans_and_rejection() {
    let adapter = make_adapter(QuietKit);
    let mut storage = adapter.storage();

    let mut snapshot = None;
    let mut inspector = InspectConsumer {
        run: Some(|snap| snapshot = Some(snap)),
    };
    let bom_src = "\u{feff}// hi\nfn main() {}\n".as_bytes();
    assert_eq!(
        open(
            &adapter,
            &mut inspector,
            &mut storage,
            "bom.rs",
            bom_src,
            TokenDemand::WithTokens
        ),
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
            TokenDemand::NodesOnly
        ),
        Ok(SyntaxAcceptance::Rejected)
    );
}

#[test]
fn operator_matches_tokens_on_binary_prefix_and_range() {
    struct OperatorParityConsumer {
        matched: usize,
    }
    struct OperatorParityWalk<'a, T>(&'a mut OperatorParityConsumer, &'a T);
    impl<'a, T> From<(&'a mut OperatorParityConsumer, &'a T)> for OperatorParityWalk<'a, T> {
        fn from((consumer, tree): (&'a mut OperatorParityConsumer, &'a T)) -> Self {
            Self(consumer, tree)
        }
    }
    impl TreeConsumerServicePort for OperatorParityConsumer {
        fn finish_unreported(&mut self) {}
        type Walk<'a, T: SyntaxTreeServicePort + 'a>
            = OperatorParityWalk<'a, T>
        where
            Self: 'a;
    }
    impl<T: SyntaxTreeServicePort> TreeWalkServicePort for OperatorParityWalk<'_, T> {
        fn run(&mut self) -> Result<(), WalkError> {
            let mut stack = vec![self.1.root()];
            let mut children = Vec::new();
            let mut toks = Vec::new();
            let op_field = crate::domain::fields::interface::FieldsServicePort::field_bits(
                &crate::domain::fields::factory::new(
                    QuietKit,
                    crate::domain::labels::factory::new(QuietKit),
                ),
                crate::domain::labels::types::Field::Op,
            );
            while let Some(node) = stack.pop() {
                toks.clear();
                self.1.tokens(
                    node,
                    ryo_language::walk::concepts::syntax_tree::schema::TokenSelection::All,
                    &mut toks,
                );
                let expected = toks
                    .iter()
                    .find(|tok| tok.field == op_field)
                    .map(|tok| (tok.kind, tok.field, tok.span));
                let actual = match self.1.operator(node) {
                    ryo_language::walk::concepts::syntax_tree::schema::NodeOperator::Absent => None,
                    ryo_language::walk::concepts::syntax_tree::schema::NodeOperator::Present {
                        kind,
                        field,
                        span,
                    } => Some((kind, field, span)),
                };
                assert_eq!(actual, expected, "ra_tree operator() must match tokens()");
                if actual.is_some() {
                    self.0.matched += 1;
                }
                children.clear();
                self.1.children(node, &mut children);
                for &child in children.iter().rev() {
                    stack.push(child);
                }
            }
            Ok(())
        }
    }

    let adapter = make_adapter(QuietKit);
    let mut storage = adapter.storage();
    let mut consumer = OperatorParityConsumer { matched: 0 };
    let src = b"fn f(a: i32, b: i32) { let _ = (a + b) == -a; for _ in 0..=10 {} }\n";
    assert_eq!(
        open(
            &adapter,
            &mut consumer,
            &mut storage,
            "ops.rs",
            src,
            TokenDemand::WithTokens
        ),
        Ok(SyntaxAcceptance::Accepted)
    );
    assert!(consumer.matched >= 4);
}

#[test]
fn qualified_name_resolves_rust_use_aliases_scoping_discard_and_shadowing() {
    let adapter = make_adapter(QuietKit);
    let mut storage = adapter.storage();
    let src = concat!(
        "use std::mem::{self, drop as d};\n",
        "use std::fmt::Debug as _;\n",
        "fn f() { d(1); mem::forget(2); std::mem::swap(); Debug; }\n",
        "fn g(d: i32) { d; fn inner() { d(0); } }\n",
        "fn same_frame_ns() { use std::mem as m; let m = String::new(); m::drop(m); }\n",
        "fn h() { let d = d; d; }\n",
        "fn cond(v: Option<i32>) { if let Some(d) = v { d; } else { d; } while let Some(mem) = v { mem::drop(mem); } }\n",
        "mod inner { use std::io::Read as d; fn k() { d; } }\n",
        "fn after_mod() { { use std::fs::File as d; d; } d; }\n",
    );
    let mut collector = FactCollector {
        target_kind: syntax_types::kind_bits(Kind::Node(Node::PathExpr)).0,
        property: SyntaxProperty::QualifiedName,
        values: Vec::new(),
        tags: Vec::new(),
        fields: Vec::new(),
    };
    assert_eq!(
        open(
            &adapter,
            &mut collector,
            &mut storage,
            "qname.rs",
            src.as_bytes(),
            TokenDemand::NodesOnly,
        ),
        Ok(SyntaxAcceptance::Accepted)
    );
    assert_eq!(
        collector.values,
        vec![
            Ok(SyntaxValue::Text("std::mem::drop".into())),
            Ok(SyntaxValue::Text("std::mem::forget".into())),
            Ok(SyntaxValue::Text("std::mem::swap".into())),
            Ok(SyntaxValue::Text("Debug".into())),
            Ok(SyntaxValue::Text("d".into())),
            Ok(SyntaxValue::Text("std::mem::drop".into())),
            Ok(SyntaxValue::Text("String::new".into())),
            Ok(SyntaxValue::Text("std::mem::drop".into())),
            Ok(SyntaxValue::Text("m".into())),
            Ok(SyntaxValue::Text("std::mem::drop".into())),
            Ok(SyntaxValue::Text("d".into())),
            Ok(SyntaxValue::Text("v".into())),
            Ok(SyntaxValue::Text("d".into())),
            Ok(SyntaxValue::Text("std::mem::drop".into())),
            Ok(SyntaxValue::Text("v".into())),
            Ok(SyntaxValue::Text("std::mem::drop".into())),
            Ok(SyntaxValue::Text("mem".into())),
            Ok(SyntaxValue::Text("std::io::Read".into())),
            Ok(SyntaxValue::Text("std::fs::File".into())),
            Ok(SyntaxValue::Text("std::mem::drop".into())),
        ]
    );

    // Ensure non-path wrappers (`EXPR_STMT` sharing span with `PATH_EXPR`) return `Absent` (non-empty proof).
    let mut stmt_collector = FactCollector {
        target_kind: syntax_types::kind_bits(Kind::Node(Node::ExprStmt)).0,
        property: SyntaxProperty::QualifiedName,
        values: Vec::new(),
        tags: Vec::new(),
        fields: Vec::new(),
    };
    assert_eq!(
        open(
            &adapter,
            &mut stmt_collector,
            &mut storage,
            "stmt.rs",
            b"use std::mem::drop as d;\nfn f() { d; }\n",
            TokenDemand::NodesOnly,
        ),
        Ok(SyntaxAcceptance::Accepted)
    );
    assert_eq!(stmt_collector.values, vec![Ok(SyntaxValue::Absent)]);

    // Ensure `PATH_TYPE` resolves in the type namespace even when a local value shadows the same identifier.
    let mut type_collector = FactCollector {
        target_kind: syntax_types::kind_bits(Kind::Node(Node::PathType)).0,
        property: SyntaxProperty::QualifiedName,
        values: Vec::new(),
        tags: Vec::new(),
        fields: Vec::new(),
    };
    assert_eq!(
        open(
            &adapter,
            &mut type_collector,
            &mut storage,
            "type_ns.rs",
            b"use std::string::String as S;\nfn f() { let S = 1; let _: S = String::new(); let _ = S; }\n",
            TokenDemand::NodesOnly,
        ),
        Ok(SyntaxAcceptance::Accepted)
    );
    assert_eq!(
        type_collector.values,
        vec![Ok(SyntaxValue::Text("std::string::String".into()))]
    );
}
