//! Unit tests for `tree-sitter-elixir` adapter facts, operators, lexical scopes, and semantic edges.

use crate::fixtures::contract::QuietKit;
use ryo_language::author::types::ByteSlice;
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::syntax_stream::schema::{BindingAccess, BindingState, SyntaxValue};
use ryo_language::walk::concepts::syntax_tree::interface::{
    PreorderVisitorServicePort, PreorderWalkServicePort as _, SyntaxTreeServicePort,
};
use ryo_language::walk::concepts::syntax_tree::schema::{
    FlowDemand, NodeFacts, NodeInterest, NodeLookup, NodeOperator, SemanticEdge, WalkDecision,
};
use ryo_language::walk::concepts::syntax_tree_provider::interface::{
    SyntaxTreeProviderServicePort, SyntaxTreeSessionServicePort as _,
};
use ryo_language::walk::concepts::tree_consumer::interface::{
    TreeConsumerServicePort, TreeWalkServicePort,
};
use ryo_language::{ByteSpan, Flag, NameText, SyntaxAcceptance, SyntaxProperty, TokenDemand};

struct FactReport {
    static_names: Vec<String>,
    decoded_strings: Vec<String>,
    numeric_values: Vec<i64>,
    numeric_orders: Vec<String>,
    expr_keys: Vec<String>,
    operators: usize,
    rebound_writes: Vec<i64>,
    rebound_states: Vec<BindingState>,
    decl_accesses: usize,
    read_accesses: usize,
    shadow_ancestors_ok: bool,
}

struct FactWalk<'a, T>(&'a mut FactReport, &'a T);

impl<'a, T> From<(&'a mut FactReport, &'a T)> for FactWalk<'a, T> {
    fn from((report, tree): (&'a mut FactReport, &'a T)) -> Self {
        Self(report, tree)
    }
}

struct FactVisitor<'a, T> {
    tree: &'a T,
    report: &'a mut FactReport,
}

impl<T> FactVisitor<'_, T>
where
    T: SyntaxTreeServicePort,
{
    fn inspect(&mut self, node: T::Node) {
        if let Ok(SyntaxValue::Text(name)) = self.tree.fact(node, SyntaxProperty::StaticName) {
            self.report.static_names.push(name.as_str().to_owned());
        }
        if let Ok(SyntaxValue::Text(decoded)) = self.tree.fact(node, SyntaxProperty::StringDecoded)
        {
            self.report
                .decoded_strings
                .push(decoded.as_str().to_owned());
        }
        if let Ok(SyntaxValue::Number(val)) = self.tree.fact(node, SyntaxProperty::NumericValue) {
            self.report.numeric_values.push(i64::from(val));
        }
        if let Ok(SyntaxValue::Text(ord)) = self.tree.fact(node, SyntaxProperty::NumericOrder) {
            self.report.numeric_orders.push(ord.as_str().to_owned());
        }
        if let Ok(SyntaxValue::Text(key)) = self.tree.fact(node, SyntaxProperty::ExpressionKey) {
            self.report.expr_keys.push(key.as_str().to_owned());
        }
        if matches!(self.tree.operator(node), NodeOperator::Present { .. }) {
            self.report.operators += 1_usize;
        }
        if let Ok(SyntaxValue::Number(writes)) = self.tree.fact(node, SyntaxProperty::BindingWrites)
            && i64::from(writes) > 0_i64
        {
            self.report.rebound_writes.push(i64::from(writes));
        }
        if let Ok(SyntaxValue::BindingState(state)) =
            self.tree.fact(node, SyntaxProperty::BindingState)
        {
            self.report.rebound_states.push(state);
        }
        if let Ok(SyntaxValue::BindingAccess(access)) =
            self.tree.fact(node, SyntaxProperty::BindingAccess)
        {
            match access {
                BindingAccess::Declaration => self.report.decl_accesses += 1_usize,
                BindingAccess::Read => self.report.read_accesses += 1_usize,
                BindingAccess::Write | BindingAccess::ReadWrite | BindingAccess::Type => {}
            }
        }
        let mut ancestors = Vec::new();
        if matches!(
            self.tree
                .semantic_edge(node, SemanticEdge::Shadowed, Flag::Raised, &mut ancestors),
            NodeLookup::Found(_)
        ) && !ancestors.is_empty()
        {
            self.report.shadow_ancestors_ok = true;
        }
    }
}

impl<T> PreorderVisitorServicePort<T::Node> for FactVisitor<'_, T>
where
    T: SyntaxTreeServicePort,
{
    fn interest(&self, _: ryo_language::KindBits) -> NodeInterest {
        NodeInterest::Visit
    }

    fn enter(&mut self, node: T::Node, _: NodeFacts) -> Result<WalkDecision, WalkError> {
        self.inspect(node);
        Ok(WalkDecision::Descend)
    }

    fn leave(&mut self, _: T::Node) {}

    fn visit_leaf(&mut self, node: T::Node, _: NodeFacts) -> Result<(), WalkError> {
        self.inspect(node);
        Ok(())
    }
}

impl TreeConsumerServicePort for FactReport {
    fn finish_unreported(&mut self) {}

    fn syntax_diagnostic(&mut self, span: ByteSpan) {
        let ByteSpan { .. } = span;
    }

    type Walk<'a, T: SyntaxTreeServicePort + 'a>
        = FactWalk<'a, T>
    where
        Self: 'a;
}

impl<T> TreeWalkServicePort for FactWalk<'_, T>
where
    T: SyntaxTreeServicePort,
{
    fn run(&mut self) -> Result<(), WalkError> {
        let mut visitor = FactVisitor {
            tree: self.1,
            report: self.0,
        };
        T::Preorder::from((self.1, &mut visitor)).run()
    }
}

fn run_report<P>(
    provider: &P,
    source: &[u8],
    report: &mut FactReport,
) -> Result<SyntaxAcceptance, WalkError>
where
    P: SyntaxTreeProviderServicePort,
{
    let mut storage = provider.storage();
    let mut session = P::Session::from((provider, report, &mut storage));
    session.open_tree(
        NameText::from("demo.ex"),
        ByteSlice::from(source),
        TokenDemand::WithTokens,
        FlowDemand::Dormant,
    )
}

#[test]
fn elixir_facts_rebinding_and_shadowing_work_end_to_end() {
    let source = concat!(
        "defmodule Demo do\n",
        "  @moduledoc \"hello\\nworld\"\n",
        "  def calc(num) do\n",
        "    total = 0x10 + 1_000\n",
        "    total = total + num\n",
        "    neg = -42\n",
        "    case total do\n",
        "      total when total > neg -> total\n",
        "    end\n",
        "  end\n",
        "end\n",
    );
    let provider = crate::factory::new(QuietKit);
    let mut report = FactReport {
        static_names: Vec::new(),
        decoded_strings: Vec::new(),
        numeric_values: Vec::new(),
        numeric_orders: Vec::new(),
        expr_keys: Vec::new(),
        operators: 0_usize,
        rebound_writes: Vec::new(),
        rebound_states: Vec::new(),
        decl_accesses: 0_usize,
        read_accesses: 0_usize,
        shadow_ancestors_ok: false,
    };
    let accepted = run_report(&provider, source.as_bytes(), &mut report);
    assert_eq!(
        accepted,
        Ok(SyntaxAcceptance::Accepted),
        "sample module must parse cleanly"
    );
    assert!(
        report.static_names.iter().any(|name| name == "moduledoc"),
        "module attribute @moduledoc must expose static_name"
    );
    assert!(
        report.decoded_strings.iter().any(|val| val == "hello\nworld"),
        "string escape sequences must decode cleanly"
    );
    assert!(
        report.numeric_values.contains(&16_i64) && report.numeric_values.contains(&1000_i64),
        "hex and underscore integers must parse accurately"
    );
    assert!(
        report.numeric_orders.len() >= 3_usize,
        "signed and unsigned numeric orders must be computed"
    );
    assert!(
        report.operators >= 5_usize,
        "binary, unary, and stab operators must be exposed"
    );
    assert!(
        !report.rebound_writes.is_empty(),
        "rebinding total must increment BindingWrites"
    );
    assert!(
        report
            .rebound_states
            .contains(&BindingState::AlternativeDeclarations),
        "rebinding total must report AlternativeDeclarations"
    );
    assert!(
        report.decl_accesses > 0_usize && report.read_accesses > 0_usize,
        "declarations and reads must be tracked"
    );
    assert!(
        report.shadow_ancestors_ok,
        "case clause parameter shadowing outer total must populate root-to-parent ancestors"
    );
}
