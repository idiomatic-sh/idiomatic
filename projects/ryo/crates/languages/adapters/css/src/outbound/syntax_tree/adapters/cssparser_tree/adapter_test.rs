//! Unit and contract tests for `SyntaxTreeCssparserAdapter`.

use crate::cases::{self, Case, CaseName, Expect, Word};
use crate::domain::fields::types::Role;
use crate::domain::nodes::types::Node;
use crate::domain::syntax::types::{self as syntax_types, Kind};
use crate::domain::tokens::types::Token as Lexeme;
use crate::fixtures::contract::QuietKit;
use crate::outbound::syntax_tree::interface::SyntaxTreeOutboundPort;
use ryo_language::author::types::ByteSlice;
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::syntax_stream::schema::SyntaxValue;
use ryo_language::walk::concepts::syntax_tree::interface::{
    LexicalFileServicePort, PreorderVisitorServicePort, PreorderWalkServicePort as _,
    SyntaxTreeServicePort,
};
use ryo_language::walk::concepts::syntax_tree::schema::{
    FactBytesMatch, FieldChild, NodeFacts, NodeInterest, NodeOperator, TokenSelection, WalkDecision,
};
use ryo_language::walk::concepts::syntax_tree_provider::interface::SyntaxTreeSessionServicePort as _;
use ryo_language::walk::concepts::tree_consumer::interface::{
    TreeConsumerServicePort, TreeWalkServicePort,
};
use ryo_language::{
    ByteSpan, FieldCode, Flag, KindBits, NameText, Offset, SyntaxAcceptance, SyntaxProperty,
};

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
            let mut toks = Vec::new();
            self.tree
                .tokens(node, TokenSelection::SignificantOnly, &mut toks);
            for tok in toks {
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

struct NoopLexicalWalk;

impl<'a, C, L> From<(&'a mut C, &'a L)> for NoopLexicalWalk {
    fn from(_: (&'a mut C, &'a L)) -> Self {
        Self
    }
}

impl TreeWalkServicePort for NoopLexicalWalk {
    fn run(&mut self) -> Result<(), WalkError> {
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
        let mut kids = Vec::new();
        self.1.children(root, &mut kids);
        if let Some(&first_rule) = kids.first() {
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
    let mut session = P::Session::from((adapter, consumer, &mut storage));
    session.open_tree(
        NameText::from("style.css"),
        ByteSlice::from(source.as_bytes()),
    )
}

type Input = &'static str;
type Value = (&'static str, usize, usize);
type Failure = WalkError;

const CASES: &[Case<Input, Value, Failure>] = &[Case {
    name: CaseName("parses_css_rules_declarations_functions_units_and_comments"),
    word: Word::Succeeds,
    input: || {
        "/* top */\n\
         a[href=\"x\"] { margin: 1.23456rem !important; color: rgb(1, 2, 3); }\n\
         @media (min-width: 10px) { /* inner */ .btn { padding: 0px; } }\n"
    },
    expect: Expect::Value((
        "margin,color,padding|rgb|media|rem,px|1.23456,0",
        1_usize,
        2_usize,
    )),
}];

fn subject(source: Input) -> Result<Value, Failure> {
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

#[test]
fn succeeds() {
    crate::outbound::syntax_tree::fixtures::contract::check(&super::factory::new(QuietKit));
    cases::run(CASES, Word::Succeeds, subject);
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
        let mut kids = Vec::new();
        let mut decl_nodes = Vec::new();
        while let Some(node) = stack.pop() {
            if self.1.node(node).kind == decl_bits {
                decl_nodes.push(node);
            }
            kids.clear();
            self.1.children(node, &mut kids);
            for &ch in kids.iter().rev() {
                stack.push(ch);
            }
        }
        for &node in &decl_nodes {
            let owned = self.1.fact(node, SyntaxProperty::ExpressionKey)?;
            let matched = self
                .1
                .with_fact_bytes(node, SyntaxProperty::ExpressionKey, |bytes| {
                    let text =
                        core::str::from_utf8(bytes).map_or_else(|_| String::new(), str::to_owned);
                    (text, bytes.as_ptr().addr())
                })?;
            match (matched, owned) {
                (FactBytesMatch::Found((text, ptr)), SyntaxValue::Expression(expr_key)) => {
                    assert_eq!(text.as_str(), expr_key.shape.as_ref());
                    self.0.observed.push((text, ptr));
                }
                _ => {
                    panic!("expected matching ExpressionKey from both fact() and with_fact_bytes()")
                }
            }
        }
        if let (Some(&first), Some(&second)) = (decl_nodes.first(), decl_nodes.get(1)) {
            let nested = self
                .1
                .with_fact_bytes(first, SyntaxProperty::ExpressionKey, |lhs| {
                    self.1
                        .with_fact_bytes(second, SyntaxProperty::ExpressionKey, |rhs| {
                            (lhs.to_vec(), rhs.to_vec())
                        })
                })?;
            if let FactBytesMatch::Found(Ok(FactBytesMatch::Found((lhs, rhs)))) = nested
                && lhs == b"rgb(1, 2, 3)"
                && rhs == b"10px 20px"
            {
                self.0.reentrant_ok = Flag::Raised;
            }
        }
        Ok(())
    }
}

#[test]
fn expression_key_with_fact_bytes_reuses_worker_scratch_across_queries_and_files() {
    let adapter = super::adapter::SyntaxTreeCssparserTreeAdapter::new(QuietKit);
    let mut storage = adapter.storage();
    let css_a =
        "a { color: rgb(1, /* c */ 2, 3) !important; margin: 10px   20px; padding: 4px; }\n";
    let css_b = "b { border: 1px solid #fff; width: calc(100% - 2px); }\n";

    let mut consumer_a = ExprKeyReuseConsumer {
        observed: Vec::new(),
        reentrant_ok: Flag::Lowered,
    };
    let status_a =
        super::adapter::CssSessionService::from((&adapter, &mut consumer_a, &mut storage))
            .open_tree(NameText::from("a.css"), ByteSlice::from(css_a.as_bytes()));
    assert_eq!(status_a, Ok(SyntaxAcceptance::Accepted));
    assert_eq!(consumer_a.reentrant_ok, Flag::Raised);
    assert_eq!(consumer_a.observed.len(), 3_usize);
    assert!(!storage.expr_key_pool.is_empty());
    let cap_after_a = storage.expr_key_pool[0].buf.capacity();
    let ptr_after_a = storage.expr_key_pool[0].buf.as_ptr();
    assert!(cap_after_a >= 16_usize);

    // Steady-state reuse across a second file on the same worker storage keeps the pooled buffer.
    let mut consumer_b = ExprKeyReuseConsumer {
        observed: Vec::new(),
        reentrant_ok: Flag::Lowered,
    };
    let status_b =
        super::adapter::CssSessionService::from((&adapter, &mut consumer_b, &mut storage))
            .open_tree(NameText::from("b.css"), ByteSlice::from(css_b.as_bytes()));
    assert_eq!(status_b, Ok(SyntaxAcceptance::Accepted));
    assert_eq!(consumer_b.observed.len(), 2_usize);
    assert_eq!(consumer_b.observed[0].0, "1px solid #fff");
    assert_eq!(consumer_b.observed[1].0, "calc(100% - 2px)");
    assert!(!storage.expr_key_pool.is_empty());
    assert!(storage.expr_key_pool.len() <= 2_usize);
    // The pooled scratch buffer must be reused in place without reallocating on smaller strings.
    assert!(
        storage
            .expr_key_pool
            .iter()
            .any(|slot| slot.buf.as_ptr() == ptr_after_a && slot.buf.capacity() == cap_after_a),
        "expected worker expr_key scratch buffer to be reused across files without reallocation"
    );
}
