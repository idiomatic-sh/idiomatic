//! Unit and contract tests for `SyntaxTreeTomlTreeAdapter`.

use crate::cases::{self, Case, CaseName, Expect, Word};
use crate::domain::fields::types::Field;
use crate::domain::nodes::types::Node;
use crate::domain::syntax::types::{self as syntax_types, Kind};
use crate::domain::tokens::types::Token;
use crate::fixtures::contract::QuietKit;
use crate::outbound::syntax_tree::interface::SyntaxTreeOutboundPort;
use ryo_language::author::types::ByteSlice;
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::syntax_stream::schema::SyntaxValue;
use ryo_language::walk::concepts::syntax_tree::interface::{
    PreorderVisitorServicePort, PreorderWalkServicePort as _, SyntaxTreeServicePort,
};
use ryo_language::walk::concepts::syntax_tree::schema::{
    FieldChild, FlowDemand, NodeFacts, NodeInterest, WalkDecision,
};
use ryo_language::walk::concepts::syntax_tree_provider::interface::SyntaxTreeSessionServicePort as _;
use ryo_language::walk::concepts::tree_consumer::interface::{
    TreeConsumerServicePort, TreeWalkServicePort,
};
use ryo_language::{
    ByteSpan, FieldCode, Flag, KindBits, NameText, SyntaxAcceptance, SyntaxProperty, TokenDemand,
};

#[derive(Default)]
struct InspectConsumer {
    pair_paths: Vec<String>,
    int_values: Vec<i64>,
    comment_count: usize,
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
}

impl<T: SyntaxTreeServicePort> PreorderVisitorServicePort<T::Node> for RecordVisitor<'_, T> {
    fn interest(&self, _kind: KindBits) -> NodeInterest {
        NodeInterest::Visit
    }

    fn enter(&mut self, node: T::Node, facts: NodeFacts) -> Result<WalkDecision, WalkError> {
        self.record_node(node, facts)?;
        Ok(WalkDecision::Descend)
    }

    fn leave(&mut self, _node: T::Node) {}

    fn visit_leaf(&mut self, node: T::Node, facts: NodeFacts) -> Result<(), WalkError> {
        self.record_node(node, facts)
    }
}

impl<T: SyntaxTreeServicePort> RecordVisitor<'_, T> {
    fn record_node(&mut self, node: T::Node, facts: NodeFacts) -> Result<(), WalkError> {
        let pair_bits = syntax_types::kind_bits(Kind::Node(Node::Pair));
        let int_bits = syntax_types::kind_bits(Kind::Node(Node::Integer));

        if facts.kind == pair_bits {
            if let SyntaxValue::Text(path) =
                self.tree.fact(node, SyntaxProperty::QualifiedName)?
            {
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
        } else {
            // Other TOML nodes carry no summary fields checked here.
        }
        Ok(())
    }
}

impl TreeConsumerServicePort for InspectConsumer {
    fn finish_unreported(&mut self) {}

    fn syntax_diagnostic(&mut self, span: ByteSpan) {
        let ByteSpan { .. } = span;
    }

    type Walk<'a, T: SyntaxTreeServicePort + 'a>
        = InspectWalk<'a, T>
    where
        Self: 'a;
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

fn open_inspect<P>(
    adapter: &P,
    consumer: &mut InspectConsumer,
    source: &str,
) -> Result<SyntaxAcceptance, WalkError>
where
    P: SyntaxTreeOutboundPort,
{
    let mut storage = adapter.storage();
    let mut session = P::Session::from((adapter, consumer, &mut storage));
    session.open_tree(
        NameText::from("Cargo.toml"),
        ByteSlice::from(source.as_bytes()),
        TokenDemand::WithTokens,
        FlowDemand::Dormant,
    )
}

type Input = &'static str;
type Value = (Vec<String>, Vec<i64>, usize);
type Failure = WalkError;

const CASES: &[Case<Input, Value, Failure>] = &[Case {
    name: CaseName("parses_toml_tables_pairs_numbers_and_comments"),
    word: Word::Succeeds,
    input: || "# header\n[package]\nname = \"demo\"\nedition = 2024\n",
    expect: Expect::Value((Vec::new(), Vec::new(), 1_usize)),
}];

fn subject(source: Input) -> Result<Value, Failure> {
    let adapter = super::factory::new(QuietKit);
    let mut consumer = InspectConsumer::default();
    let status = open_inspect(&adapter, &mut consumer, source)?;
    assert_eq!(status, SyntaxAcceptance::Accepted);
    assert_eq!(consumer.pair_paths, vec!["package.name", "package.edition"]);
    assert_eq!(consumer.int_values, vec![2024_i64]);
    Ok((Vec::new(), Vec::new(), consumer.comment_count))
}

#[test]
fn succeeds() {
    crate::outbound::syntax_tree::fixtures::contract::check(&super::factory::new(QuietKit));
    cases::run(CASES, Word::Succeeds, subject);
}
