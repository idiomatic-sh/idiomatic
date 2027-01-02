//! Unit and contract tests for pure-Rust Elixir adapter facts, operators, lexical scopes, and semantic edges.

use crate::cases::{self, Case, CaseName, Expect, Word};
use crate::domain::extras::types::Extra;
use crate::domain::syntax::types::{self as syntax_types, Kind};
use crate::fixtures::contract::QuietKit;
use ryo_language::RawNameNormalization;
use ryo_language::author::types::ByteSlice;
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::lexical_file::interface::LexicalFileServicePort;
use ryo_language::walk::concepts::syntax_stream::schema::{
    BindingAccess, BindingState, SyntaxValue,
};
use ryo_language::walk::concepts::syntax_tree::interface::{
    PreorderVisitorServicePort, PreorderWalkServicePort as _, SyntaxTreeServicePort,
};
use ryo_language::walk::concepts::syntax_tree::interface_test::NoopLexicalWalk;
use ryo_language::walk::concepts::syntax_tree::schema::{
    NodeFacts, NodeInterest, NodeList, NodeLookup, NodeOperator, SemanticEdge, WalkDecision,
};
use ryo_language::walk::concepts::syntax_tree_provider::interface::{
    SyntaxTreeProviderServicePort, SyntaxTreeSessionServicePort as _,
};
use ryo_language::walk::concepts::syntax_tree_provider::types::TreeSessionContext;
use ryo_language::walk::concepts::tree_consumer::interface::{
    TreeConsumerServicePort, TreeWalkServicePort,
};
use ryo_language::{ByteSpan, Flag, KindBits, NameText, SyntaxAcceptance, SyntaxProperty};
use ryo_language::walk::concepts::lexical_scope::interface_test::{
    NoopLexicalScopeService, ScopedTestConsumer,
};
use ryo_language::walk::concepts::tree_consumer::interface_test::TestFlatTreeValidator;
use ryo_operators::lexical_scope::factory as lexical_scope_factory;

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
        let mut ancestors = NodeList(Vec::new());
        if matches!(
            self.tree
                .semantic_edge_with_ancestors(node, SemanticEdge::Shadowed, &mut ancestors),
            NodeLookup::Found(_)
        ) && !ancestors.0.is_empty()
        {
            self.report.shadow_ancestors_ok = true;
        }
    }
}

impl<T> PreorderVisitorServicePort<T::Node> for FactVisitor<'_, T>
where
    T: SyntaxTreeServicePort,
{
    fn interest(&self, _: KindBits) -> NodeInterest {
        NodeInterest::Visit
    }

    fn structural_interest(&self, _: KindBits) -> NodeInterest {
        NodeInterest::Visit
    }

    fn enter(&mut self, node: T::Node, _: NodeFacts) -> Result<WalkDecision, WalkError> {
        self.inspect(node);
        Ok(WalkDecision::Descend)
    }

    fn enter_ancestor(
        &mut self,
        _node: T::Node,
        _kind: KindBits,
    ) -> Result<WalkDecision, WalkError> {
        Ok(WalkDecision::Descend)
    }

    fn leave(&mut self, _: T::Node) {}

    fn visit_leaf(&mut self, node: T::Node, _: NodeFacts) -> Result<(), WalkError> {
        self.inspect(node);
        Ok(())
    }
}

impl TreeConsumerServicePort for FactReport {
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
    let mut scoped = ScopedTestConsumer::from((report, lexical_scope_factory::new(QuietKit)));
    let mut session = P::Session::from((
        provider,
        TreeSessionContext {
            consumer: &mut scoped,
            storage: &mut storage,
        },
    ));
    session.open_tree(NameText::from("demo.ex"), ByteSlice::from(source))
}

fn check_facts_rebinding_and_shadowing() {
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
        report
            .decoded_strings
            .iter()
            .any(|val| val == "hello\nworld"),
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

struct RangeReport<'a> {
    source: &'a str,
    entries: Vec<(String, SyntaxValue, SyntaxValue)>,
}

struct RangeWalk<'a, 's, T>(&'a mut RangeReport<'s>, &'a T);

impl<'a, 's, T> From<(&'a mut RangeReport<'s>, &'a T)> for RangeWalk<'a, 's, T> {
    fn from((report, tree): (&'a mut RangeReport<'s>, &'a T)) -> Self {
        Self(report, tree)
    }
}

struct RangeVisitor<'a, 's, T> {
    tree: &'a T,
    report: &'a mut RangeReport<'s>,
}

impl<T> RangeVisitor<'_, '_, T>
where
    T: SyntaxTreeServicePort,
{
    fn record(&mut self, node: T::Node, facts: NodeFacts) -> Result<(), WalkError> {
        let start = usize::try_from(u32::from(facts.span.start)).unwrap_or(0_usize);
        let end = usize::try_from(u32::from(facts.span.end)).unwrap_or(0_usize);
        let text = self.report.source.get(start..end).unwrap_or_default();
        let range_start = self.tree.fact(node, SyntaxProperty::RangeStart)?;
        let range_end = self.tree.fact(node, SyntaxProperty::RangeEnd)?;
        self.report
            .entries
            .push((text.to_owned(), range_start, range_end));
        Ok(())
    }
}

impl<T> PreorderVisitorServicePort<T::Node> for RangeVisitor<'_, '_, T>
where
    T: SyntaxTreeServicePort,
{
    fn interest(&self, _: KindBits) -> NodeInterest {
        NodeInterest::Visit
    }

    fn structural_interest(&self, _: KindBits) -> NodeInterest {
        NodeInterest::Visit
    }

    fn enter(&mut self, node: T::Node, facts: NodeFacts) -> Result<WalkDecision, WalkError> {
        self.record(node, facts)?;
        Ok(WalkDecision::Descend)
    }

    fn enter_ancestor(
        &mut self,
        _node: T::Node,
        _kind: KindBits,
    ) -> Result<WalkDecision, WalkError> {
        Ok(WalkDecision::Descend)
    }

    fn leave(&mut self, _: T::Node) {}

    fn visit_leaf(&mut self, node: T::Node, facts: NodeFacts) -> Result<(), WalkError> {
        self.record(node, facts)
    }
}

impl<'s> TreeConsumerServicePort for RangeReport<'s> {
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
        = RangeWalk<'a, 's, T>
    where
        Self: 'a;

    type LexicalWalk<'a, L: LexicalFileServicePort + 'a>
        = NoopLexicalWalk
    where
        Self: 'a;
}

impl<T> TreeWalkServicePort for RangeWalk<'_, '_, T>
where
    T: SyntaxTreeServicePort,
{
    fn run(&mut self) -> Result<(), WalkError> {
        let mut visitor = RangeVisitor {
            tree: self.1,
            report: self.0,
        };
        T::Preorder::from((self.1, &mut visitor)).run()
    }
}

fn run_range_report<P>(
    provider: &P,
    source: &[u8],
    report: &mut RangeReport<'_>,
) -> Result<SyntaxAcceptance, WalkError>
where
    P: SyntaxTreeProviderServicePort,
{
    let mut storage = provider.storage();
    let mut session = P::Session::from((
        provider,
        TreeSessionContext {
            consumer: report,
            storage: &mut storage,
        },
    ));
    session.open_tree(NameText::from("ranges.ex"), ByteSlice::from(source))
}

fn check_range_start_and_end_facts() {
    let source = concat!(
        "defmodule Ranges do\n",
        "  def demo(a, b) do\n",
        "    r1 = 1..10\n",
        "    r2 = -5..5\n",
        "    r3 = 1..10//2\n",
        "    r4 = a..b\n",
        "    r5 = 1 + 2\n",
        "    r6 = 10..1\n",
        "    {r1, r2, r3, r4, r5, r6, 42, -3, +7, (9), 3.14}\n",
        "  end\n",
        "end\n",
    );
    let provider = crate::factory::new(QuietKit);
    let mut report = RangeReport {
        source,
        entries: Vec::new(),
    };
    let accepted = run_range_report(&provider, source.as_bytes(), &mut report);
    assert_eq!(
        accepted,
        Ok(SyntaxAcceptance::Accepted),
        "range test module must parse cleanly"
    );
    let find_bounds = |expr: &str| {
        report
            .entries
            .iter()
            .find(|(text, _, _)| text == expr)
            .map(|(_, start, end)| (start.clone(), end.clone()))
    };
    let cases = [
        (
            "1..10",
            SyntaxValue::Number(1_i64.into()),
            SyntaxValue::Number(10_i64.into()),
        ),
        (
            "-5..5",
            SyntaxValue::Number((-5_i64).into()),
            SyntaxValue::Number(5_i64.into()),
        ),
        (
            "1..10//2",
            SyntaxValue::Number(1_i64.into()),
            SyntaxValue::Number(10_i64.into()),
        ),
        (
            "10..1",
            SyntaxValue::Number(10_i64.into()),
            SyntaxValue::Number(1_i64.into()),
        ),
        ("a..b", SyntaxValue::Absent, SyntaxValue::Absent),
        ("1 + 2", SyntaxValue::Absent, SyntaxValue::Absent),
        (
            "42",
            SyntaxValue::Number(42_i64.into()),
            SyntaxValue::Number(42_i64.into()),
        ),
        (
            "-3",
            SyntaxValue::Number((-3_i64).into()),
            SyntaxValue::Number((-3_i64).into()),
        ),
        (
            "+7",
            SyntaxValue::Number(7_i64.into()),
            SyntaxValue::Number(7_i64.into()),
        ),
        (
            "(9)",
            SyntaxValue::Number(9_i64.into()),
            SyntaxValue::Number(9_i64.into()),
        ),
        ("3.14", SyntaxValue::Absent, SyntaxValue::Absent),
    ];
    for (expr, want_start, want_end) in cases {
        assert_eq!(
            find_bounds(expr),
            Some((want_start, want_end)),
            "unexpected RangeStart/RangeEnd for Elixir expression `{expr}`"
        );
    }
}

struct ExWsReport(Flag);
struct ExWsWalk<'a, T>(&'a mut ExWsReport, &'a T);

impl<'a, T> From<(&'a mut ExWsReport, &'a T)> for ExWsWalk<'a, T> {
    fn from((consumer, tree): (&'a mut ExWsReport, &'a T)) -> Self {
        Self(consumer, tree)
    }
}

impl TreeConsumerServicePort for ExWsReport {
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
        = ExWsWalk<'a, T>
    where
        Self: 'a;
    type LexicalWalk<'a, L: LexicalFileServicePort + 'a>
        = NoopLexicalWalk
    where
        Self: 'a;
}

impl<T: SyntaxTreeServicePort> TreeWalkServicePort for ExWsWalk<'_, T> {
    fn run(&mut self) -> Result<(), WalkError> {
        let ws = syntax_types::kind_bits(Kind::Extra(Extra::Whitespace));
        self.0.0 = self.1.has_token_kind(ws);
        Ok(())
    }
}

fn run_ws_report<P>(
    provider: &P,
    file: &str,
    source: &[u8],
    report: &mut ExWsReport,
) -> Result<SyntaxAcceptance, WalkError>
where
    P: SyntaxTreeProviderServicePort,
{
    let mut storage = provider.storage();
    let mut session = P::Session::from((
        provider,
        TreeSessionContext {
            consumer: report,
            storage: &mut storage,
        },
    ));
    session.open_tree(NameText::from(file), ByteSlice::from(source))
}

fn check_whitespace_token_presence() {
    let provider = crate::factory::new(QuietKit);
    let mut tight = ExWsReport(Flag::Raised);
    assert_eq!(
        run_ws_report(&provider, "tight.ex", b"1+2", &mut tight),
        Ok(SyntaxAcceptance::Accepted)
    );
    assert_eq!(tight.0, Flag::Lowered);

    let mut spaced = ExWsReport(Flag::Lowered);
    assert_eq!(
        run_ws_report(&provider, "spaced.ex", b"1 + 2", &mut spaced),
        Ok(SyntaxAcceptance::Accepted)
    );
    assert_eq!(spaced.0, Flag::Raised);
}

fn check_capabilities_static_name_normalization() {
    let provider = crate::factory::new(QuietKit);
    assert_eq!(
        provider.capabilities().static_name_raw_bytes,
        RawNameNormalization::VerbatimOrBackslashEscaped
    );
}

/// Scenarios exercised on `SyntaxTreeTsTreeAdapter`.
#[derive(Clone, Copy)]
enum Scenario {
    /// End-to-end facts, rebinding, and shadowing verification.
    FactsRebindingAndShadowing,
    /// RangeStart and RangeEnd extraction across range and integer expressions.
    RangeStartAndEndFacts,
    /// Whitespace token presence tracks actual gaps in source.
    WhitespaceTokenPresence,
    /// Capabilities advertise VerbatimOrBackslashEscaped static names.
    CapabilitiesStaticNameNormalization,
}

type Input = Scenario;
type Value = &'static str;
type Failure = ();

const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("elixir_facts_rebinding_and_shadowing_work_end_to_end"),
        word: Word::Succeeds,
        input: || Scenario::FactsRebindingAndShadowing,
        expect: Expect::Value("ok"),
    },
    Case {
        name: CaseName("elixir_range_start_and_end_facts"),
        word: Word::Succeeds,
        input: || Scenario::RangeStartAndEndFacts,
        expect: Expect::Value("ok"),
    },
    Case {
        name: CaseName("elixir_whitespace_token_presence_tracks_actual_gaps"),
        word: Word::Succeeds,
        input: || Scenario::WhitespaceTokenPresence,
        expect: Expect::Value("ok"),
    },
    Case {
        name: CaseName("capabilities_declare_verbatim_or_backslash_escaped_static_names"),
        word: Word::Succeeds,
        input: || Scenario::CapabilitiesStaticNameNormalization,
        expect: Expect::Value("ok"),
    },
];

fn subject(scenario: Input) -> Value {
    match scenario {
        Scenario::FactsRebindingAndShadowing => check_facts_rebinding_and_shadowing(),
        Scenario::RangeStartAndEndFacts => check_range_start_and_end_facts(),
        Scenario::WhitespaceTokenPresence => check_whitespace_token_presence(),
        Scenario::CapabilitiesStaticNameNormalization => {
            check_capabilities_static_name_normalization();
        }
    }
    "ok"
}

#[test]
fn succeeds() {
    crate::outbound::syntax_tree::fixtures::contract::check(&super::factory::new(
        QuietKit,
    ));
    cases::run(CASES, Word::Succeeds, |given| Ok(subject(given)));
}
