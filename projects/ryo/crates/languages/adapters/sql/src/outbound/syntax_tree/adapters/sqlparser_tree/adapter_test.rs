//! Unit and contract tests for `SyntaxTreeSqlparserTreeAdapter`.

use crate::cases::{self, Case, CaseName, Expect, Word};
use crate::domain::fields::types::Role;
use crate::domain::nodes::types::Node;
use crate::domain::syntax::types::{self as syntax_types, Kind};
use crate::domain::tokens::types::Token as SqlToken;
use crate::fixtures::contract::QuietKit;
use crate::outbound::syntax_tree::interface::SyntaxTreeOutboundPort;
use ryo_language::author::types::ByteSlice;
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::lexical_scope::factory as lexical_scope_factory;
use ryo_language::walk::concepts::syntax_stream::schema::{BindingState, SyntaxValue};
use ryo_language::walk::concepts::syntax_tree::interface::{
    PreorderVisitorServicePort, PreorderWalkServicePort as _, SyntaxTreeServicePort,
};
use ryo_language::walk::concepts::syntax_tree::schema::{
    FieldChild, FlowDemand, NodeFacts, NodeInterest, NodeLookup, NodeOperator, SemanticEdge,
    WalkDecision,
};
use ryo_language::walk::concepts::syntax_tree_provider::interface::SyntaxTreeSessionServicePort as _;
use ryo_language::walk::concepts::tree_consumer::interface::{
    TreeConsumerServicePort, TreeWalkServicePort,
};
use ryo_language::{
    ByteSpan, FieldCode, Flag, KindBits, NameText, Offset, SyntaxAcceptance, SyntaxProperty,
    TokenDemand,
};

#[derive(Default)]
struct InspectConsumer {
    cte_reads: Vec<(String, i64)>,
    fn_names: Vec<String>,
    bin_ops: Vec<KindBits>,
    join_kinds: Vec<String>,
    unbound_refs: Vec<String>,
    decl_edges: usize,
    shadow_edges: usize,
    ancestor_depths: Vec<usize>,
    comment_count: usize,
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
        let cte_bits = syntax_types::kind_bits(Kind::Node(Node::Cte));
        let fn_bits = syntax_types::kind_bits(Kind::Node(Node::FunctionCall));
        let bin_bits = syntax_types::kind_bits(Kind::Node(Node::BinaryExpr));
        let join_bits = syntax_types::kind_bits(Kind::Node(Node::Join));
        let col_bits = syntax_types::kind_bits(Kind::Node(Node::ColumnRef));
        let table_ref_bits = syntax_types::kind_bits(Kind::Node(Node::TableRef));
        let alias_bits = syntax_types::kind_bits(Kind::Node(Node::TableAlias));

        if facts.kind == cte_bits {
            if let (SyntaxValue::Text(name), SyntaxValue::Number(reads)) = (
                self.tree.fact(node, SyntaxProperty::StaticName)?,
                self.tree.fact(node, SyntaxProperty::BindingReads)?,
            ) {
                self.out.cte_reads.push((name.to_string(), i64::from(reads)));
            }
        } else if facts.kind == fn_bits {
            if let SyntaxValue::Text(name) = self.tree.fact(node, SyntaxProperty::StaticName)? {
                self.out.fn_names.push(name.to_string());
            }
        } else if facts.kind == bin_bits {
            if let NodeOperator::Present { kind, .. } = self.tree.operator(node) {
                self.out.bin_ops.push(kind);
            }
        } else if facts.kind == join_bits {
            if let SyntaxValue::Text(name) = self.tree.fact(node, SyntaxProperty::StaticName)? {
                self.out.join_kinds.push(name.to_string());
            }
        } else if facts.kind == table_ref_bits {
            let mut ancestors = vec![self.tree.root()];
            if let NodeLookup::Found(target) = self.tree.semantic_edge(
                node,
                SemanticEdge::Declaration,
                Flag::Raised,
                &mut ancestors,
            ) {
                assert_eq!(self.tree.node(target).kind, cte_bits);
                assert!(ancestors.first().copied() == Some(self.tree.root()));
                assert!(ancestors.get(1).copied() == Some(self.tree.root()));
                assert!(ancestors.len() > 2);
                self.out.decl_edges += 1;
                self.out.ancestor_depths.push(ancestors.len() - 1);
            }
        } else if facts.kind == alias_bits {
            let mut ancestors = Vec::new();
            if let NodeLookup::Found(target) = self.tree.semantic_edge(
                node,
                SemanticEdge::Shadowed,
                Flag::Raised,
                &mut ancestors,
            ) {
                assert_eq!(self.tree.node(target).kind, alias_bits);
                assert!(ancestors.first().copied() == Some(self.tree.root()));
                self.out.shadow_edges += 1;
            }
        } else if facts.kind == col_bits {
            if self.tree.fact(node, SyntaxProperty::BindingState)?
                == SyntaxValue::BindingState(BindingState::Unbound)
                && let SyntaxValue::Text(qual) =
                    self.tree.fact(node, SyntaxProperty::QualifiedName)?
            {
                self.out.unbound_refs.push(qual.to_string());
            }
        } else {
            // Other SQL productions carry no extra summary fields here.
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
        self.0.logical_end = u32::from(self.1.logical_line_end(Offset::from(0_u32)));
        let root = self.1.root();
        let mut kids = Vec::new();
        self.1.children(root, &mut kids);
        if let Some(&first_query) = kids.first() {
            assert!(matches!(
                self.1.field_child(first_query, FieldCode::from(Role::With)),
                FieldChild::Single(_)
            ));
            assert!(matches!(
                self.1.field_child(first_query, FieldCode::from(Role::Body)),
                FieldChild::Single(_)
            ));
        }
        assert_eq!(
            self.1
                .has_token_kind(syntax_types::kind_bits(Kind::Token(SqlToken::Keyword))),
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
        NameText::from("query.sql"),
        ByteSlice::from(source.as_bytes()),
        TokenDemand::WithTokens,
        FlowDemand::Dormant,
    )
}

type Input = &'static str;
type Value = (&'static str, usize);
type Failure = WalkError;

fn make_adapter() -> impl SyntaxTreeOutboundPort {
    super::factory::new(QuietKit, |kit: QuietKit, root_span: ByteSpan| {
        lexical_scope_factory::new(kit, root_span)
    })
}

const CASES: &[Case<Input, Value, Failure>] = &[Case {
    name: CaseName("parses_sql_ctes_joins_functions_operators_scope_and_comments"),
    word: Word::Succeeds,
    input: || {
        "-- header\n\
         WITH used_cte AS (SELECT id FROM src), dead_cte AS (SELECT 1)\n\
         SELECT COUNT(a.id), ghost.x\n\
         FROM used_cte AS a\n\
         RIGHT JOIN other AS b ON a.id = b.id\n\
         WHERE a.id != 0 AND EXISTS (SELECT 1 FROM third AS a WHERE a.id = 1);\n"
    },
    expect: Expect::Value(("used_cte:1,dead_cte:0|COUNT|right|ghost.x|1|1", 1_usize)),
}];

fn subject(source: Input) -> Result<Value, Failure> {
    let adapter = make_adapter();
    let mut consumer = InspectConsumer::default();
    let status = open_inspect(&adapter, &mut consumer, source)?;
    assert_eq!(status, SyntaxAcceptance::Accepted);
    assert!(
        consumer
            .bin_ops
            .contains(&syntax_types::kind_bits(Kind::Token(SqlToken::Neq)))
    );
    assert_eq!(consumer.ancestor_depths.len(), 1);
    let ctes = consumer
        .cte_reads
        .iter()
        .map(|(name, reads)| format!("{name}:{reads}"))
        .collect::<Vec<_>>()
        .join(",");
    let summary = format!(
        "{ctes}|{}|{}|{}|{}|{}",
        consumer.fn_names.join(","),
        consumer.join_kinds.join(","),
        consumer.unbound_refs.join(","),
        consumer.decl_edges,
        consumer.shadow_edges,
    );
    let leaked: &'static str = Box::leak(summary.into_boxed_str());
    Ok((leaked, consumer.comment_count))
}

#[test]
fn succeeds() {
    crate::outbound::syntax_tree::fixtures::contract::check(&make_adapter());
    cases::run(CASES, Word::Succeeds, subject);
}
