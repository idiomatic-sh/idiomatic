//! Unit, contract, laziness, and stress tests for `SyntaxTreeSqlparserTreeAdapter`.

use super::adapter::SyntaxTreeSqlparserTreeAdapter;
use super::constants::{SOFT_CAP_LEXEMES, SOFT_CAP_LINES, SOFT_CAP_NODES, SOFT_CAP_TEXT_BYTES};
use super::passes::{facts, parse, tree};
use super::types::{LineStart, SqlLexeme, SqlNodeRecord, SqlSource, SqlStorage, Utf8ColByte};
use crate::cases::{self, Case, CaseName, Expect, Word};
use crate::domain::fields::types::Role;
use crate::domain::nodes::types::Node;
use crate::domain::syntax::types::{self as syntax_types, Kind};
use crate::domain::tokens::types::Token as SqlToken;
use crate::fixtures::contract::QuietKit;
use crate::outbound::syntax_tree::interface::SyntaxTreeOutboundPort;
use core::sync::atomic::{AtomicUsize, Ordering};
use ryo_language::author::types::ByteSlice;
use ryo_language::connection::concepts::vocabulary::constants::EMPTY_WALK_VOCABULARY;
use ryo_language::connection::concepts::vocabulary::types::WalkVocabulary;
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::lexical_file::interface::LexicalFileServicePort;
use ryo_language::walk::concepts::syntax_stream::schema::{BindingState, SyntaxValue};
use ryo_language::walk::concepts::syntax_tree::interface::{
    PreorderVisitorServicePort, PreorderWalkServicePort as _, SyntaxTreeServicePort,
};
use ryo_language::walk::concepts::syntax_tree::interface_test::NoopLexicalWalk;
use ryo_language::walk::concepts::syntax_tree::schema::{
    AbsentNodeMask, FieldChild, NodeFacts, NodeInterest, NodeList, NodeLookup, NodeOperator,
    SemanticEdge, WalkDecision,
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
use ryo_language::{ProviderCapabilities, SyntaxPropertyMask};
use sqlparser::ast::{Expr, SelectItem, SetExpr, Statement};
use sqlparser::dialect::GenericDialect;
use sqlparser::parser::Parser;
use std::sync::Arc;
use std::thread::Builder as ThreadBuilder;
use ryo_language::walk::concepts::lexical_scope::interface_test::{
    NoopLexicalScopeService, ScopedTestConsumer,
};
use ryo_language::walk::concepts::tree_consumer::interface_test::TestFlatTreeValidator;
use ryo_operators::lexical_scope::factory as lexical_scope_factory;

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
                self.out
                    .cte_reads
                    .push((name.to_string(), i64::from(reads)));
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
            let mut ancestors = NodeList(vec![self.tree.root()]);
            if let NodeLookup::Found(target) = self.tree.semantic_edge_with_ancestors(
                node,
                SemanticEdge::Declaration,
                &mut ancestors,
            ) {
                assert_eq!(self.tree.node(target).kind, cte_bits);
                assert!(ancestors.0.first().copied() == Some(self.tree.root()));
                assert!(ancestors.0.get(1).copied() == Some(self.tree.root()));
                assert!(ancestors.0.len() > 2);
                self.out.decl_edges += 1;
                self.out.ancestor_depths.push(ancestors.0.len() - 1);
            }
        } else if facts.kind == alias_bits {
            let mut ancestors = NodeList(Vec::new());
            if let NodeLookup::Found(target) =
                self.tree
                    .semantic_edge_with_ancestors(node, SemanticEdge::Shadowed, &mut ancestors)
            {
                assert_eq!(self.tree.node(target).kind, alias_bits);
                assert!(ancestors.0.first().copied() == Some(self.tree.root()));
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
        };
        T::Preorder::from((self.1, &mut visitor)).run()?;
        self.0.comment_count = self.1.comments().len();
        self.0.logical_end = u32::from(self.1.logical_line_end(Offset::from(0_u32)));
        let root = self.1.root();
        let mut kids = NodeList(Vec::new());
        self.1.children(root, &mut kids);
        if let Some(&first_query) = kids.0.first() {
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

#[derive(Default)]
struct CountConsumer {
    queries: usize,
    subqueries: usize,
    exists_exprs: usize,
    subquery_absent: Option<Flag>,
    exists_absent: Option<Flag>,
}

struct CountWalk<'a, T>(&'a mut CountConsumer, &'a T);

impl<'a, T> From<(&'a mut CountConsumer, &'a T)> for CountWalk<'a, T> {
    fn from((consumer, tree): (&'a mut CountConsumer, &'a T)) -> Self {
        Self(consumer, tree)
    }
}

struct CountVisitor<'a>(&'a mut CountConsumer);

impl<N: Copy + Eq> PreorderVisitorServicePort<N> for CountVisitor<'_> {
    fn interest(&self, _: KindBits) -> NodeInterest {
        NodeInterest::Visit
    }
    fn structural_interest(&self, _: KindBits) -> NodeInterest {
        NodeInterest::Visit
    }
    fn enter(&mut self, _: N, facts: NodeFacts) -> Result<WalkDecision, WalkError> {
        if facts.kind == syntax_types::kind_bits(Kind::Node(Node::Query)) {
            self.0.queries += 1_usize;
        } else if facts.kind == syntax_types::kind_bits(Kind::Node(Node::SubqueryExpr)) {
            self.0.subqueries += 1_usize;
        } else if facts.kind == syntax_types::kind_bits(Kind::Node(Node::ExistsExpr)) {
            self.0.exists_exprs += 1_usize;
        } else {
            // Other SQL productions are not tallied here.
        }
        Ok(WalkDecision::Descend)
    }
    fn enter_ancestor(&mut self, _: N, _: KindBits) -> Result<WalkDecision, WalkError> {
        Ok(WalkDecision::Descend)
    }
    fn leave(&mut self, _: N) {}
    fn visit_leaf(&mut self, _: N, _: NodeFacts) -> Result<(), WalkError> {
        Ok(())
    }
}

impl TreeConsumerServicePort for CountConsumer {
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
        = CountWalk<'a, T>
    where
        Self: 'a;
    type LexicalWalk<'a, L: LexicalFileServicePort + 'a>
        = NoopLexicalWalk
    where
        Self: 'a;
}

impl<T: SyntaxTreeServicePort> TreeWalkServicePort for CountWalk<'_, T> {
    fn run(&mut self) -> Result<(), WalkError> {
        if let AbsentNodeMask::Supported(mask) = self.1.absent_node_mask() {
            self.0.subquery_absent =
                Some(mask[syntax_types::kind_bits(Kind::Node(Node::SubqueryExpr))]);
            self.0.exists_absent =
                Some(mask[syntax_types::kind_bits(Kind::Node(Node::ExistsExpr))]);
        }
        let mut visitor = CountVisitor(self.0);
        T::Preorder::from((self.1, &mut visitor)).run()
    }
}

#[derive(Clone)]
struct LazyCountingKit(Arc<AtomicUsize>);

impl Instruments for LazyCountingKit {
    type Start = ();

    fn enter(&self, point: PointName) -> Self::Start {
        let leaf = <&str>::from(point).rsplit('.').next();
        if matches!(leaf, Some("comments" | "scope")) {
            let prev = self.0.fetch_add(1_usize, Ordering::Relaxed);
            assert!(prev < usize::MAX);
        }
    }

    fn leave(&self, (): Self::Start, _: &[MeasurementCount]) {}
    fn outcome(&self, _: PointName, _: OutcomeName) {}
}

struct SqlAdapterProvider<P>(P);

struct SqlProbeSession<'a, P: SyntaxTreeOutboundPort, C: TreeConsumerServicePort + 'a>(
    P::Session<'a, C>,
);

impl<'a, P: SyntaxTreeOutboundPort, C: TreeConsumerServicePort + 'a>
    From<(
        &'a SqlAdapterProvider<P>,
        TreeSessionContext<'a, C, P::Storage>,
    )> for SqlProbeSession<'a, P, C>
{
    fn from(
        (provider, context): (
            &'a SqlAdapterProvider<P>,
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
    for SqlProbeSession<'_, P, C>
{
    fn open_tree(
        &mut self,
        file: NameText<'_>,
        source: ByteSlice<'_>,
    ) -> Result<SyntaxAcceptance, WalkError> {
        self.0.open_tree(file, source)
    }
}

impl<P: SyntaxTreeOutboundPort> SyntaxTreeProviderServicePort for SqlAdapterProvider<P> {
    type Storage = P::Storage;
    fn storage(&self) -> Self::Storage {
        self.0.storage()
    }
    fn grammar(&self) -> WalkVocabulary {
        let mut vocab = EMPTY_WALK_VOCABULARY;
        vocab.kinds.0.push(NameText::from("script"));
        vocab
    }
    fn capabilities(&self) -> ProviderCapabilities {
        self.0.capabilities()
    }
    fn provider_identity(&self) -> ProviderIdentity {
        ProviderIdentity::from(self.0.provider_identity())
    }
    type Session<'a, C: TreeConsumerServicePort + 'a>
        = SqlProbeSession<'a, P, C>
    where
        Self: 'a;
}

struct SqlStorageProbe {
    lazy_calls: Arc<AtomicUsize>,
    cap_bytes: usize,
}

impl ProviderTelemetryProbe<SqlStorage> for SqlStorageProbe {
    fn sample(&self, storage: &SqlStorage) -> StorageTelemetry {
        let retained_bytes = storage
            .nodes
            .capacity()
            .saturating_mul(size_of::<SqlNodeRecord>())
            .saturating_add(
                storage
                    .lexemes
                    .capacity()
                    .saturating_mul(size_of::<SqlLexeme>()),
            )
            .saturating_add(storage.decoded_text.0.capacity())
            .saturating_add(
                storage
                    .line_index
                    .lines
                    .capacity()
                    .saturating_mul(size_of::<LineStart>()),
            )
            .saturating_add(
                storage
                    .line_index
                    .utf8_col_bytes
                    .capacity()
                    .saturating_mul(size_of::<Utf8ColByte>()),
            )
            .saturating_add(
                storage
                    .diagnostics
                    .capacity()
                    .saturating_mul(size_of::<ByteSpan>()),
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

fn open_inspect<P: SyntaxTreeOutboundPort>(
    adapter: &P,
    consumer: &mut InspectConsumer,
    source: &str,
) -> Result<SyntaxAcceptance, WalkError> {
    let mut storage = adapter.storage();
    let mut scoped = ScopedTestConsumer::from((consumer, lexical_scope_factory::new(QuietKit)));
    let mut session = P::Session::from((
        adapter,
        TreeSessionContext {
            consumer: &mut scoped,
            storage: &mut storage,
        },
    ));
    session.open_tree(
        NameText::from("query.sql"),
        ByteSlice::from(source.as_bytes()),
    )
}

fn open_count<P: SyntaxTreeOutboundPort>(
    adapter: &P,
    consumer: &mut CountConsumer,
    source: &str,
) -> Result<SyntaxAcceptance, WalkError> {
    let mut storage = adapter.storage();
    let mut session = P::Session::from((
        adapter,
        TreeSessionContext {
            consumer,
            storage: &mut storage,
        },
    ));
    session.open_tree(
        NameText::from("nested.sql"),
        ByteSlice::from(source.as_bytes()),
    )
}

fn make_adapter() -> impl SyntaxTreeOutboundPort {
    super::factory::new(QuietKit)
}

fn check_capabilities_match_token_fact() {
    let caps = make_adapter().capabilities();
    let supported_state = SyntaxPropertyMask::ALL[SyntaxProperty::StaticName];
    let unsupported_state =
        (SyntaxPropertyMask::ALL - SyntaxProperty::StaticName)[SyntaxProperty::StaticName];
    for prop in SyntaxProperty::ALL {
        let expected = if facts::is_supported_token_property(prop) == Flag::Raised {
            supported_state
        } else {
            unsupported_state
        };
        assert_eq!(caps.token_properties[prop], expected);
    }
    assert_eq!(
        caps.supported_properties[SyntaxProperty::QualifiedName],
        supported_state
    );
    assert_eq!(
        caps.token_properties[SyntaxProperty::QualifiedName],
        unsupported_state
    );
}

fn run_deep_scalar_subquery_probe() {
    let mut max_parsed_depth = 0_usize;
    let adapter = make_adapter();
    for depth in [10_usize, 15_usize, 20_usize, 25_usize, 30_usize] {
        let mut sql = String::with_capacity(depth * 10_usize + 16_usize);
        for _ in 0_usize..depth {
            sql.push_str("SELECT (");
        }
        sql.push('1');
        for _ in 0_usize..depth {
            sql.push(')');
        }
        let mut consumer = CountConsumer::default();
        if open_count(&adapter, &mut consumer, &sql) == Ok(SyntaxAcceptance::Accepted) {
            assert_eq!(consumer.queries, depth);
            assert_eq!(consumer.subqueries, depth.saturating_sub(1_usize));
            max_parsed_depth = depth;
        }
    }
    assert!(max_parsed_depth >= 15_usize);

    let dialect = GenericDialect {};
    let base_stmts = Parser::parse_sql(&dialect, "SELECT 1").expect("parse base SELECT 1");
    let wrap_stmts = Parser::parse_sql(&dialect, "SELECT (SELECT 1)").expect("parse wrapper");
    let Statement::Query(mut current) = base_stmts.into_iter().next().expect("base query") else {
        panic!("expected Query");
    };
    let Statement::Query(template_wrap) = wrap_stmts.into_iter().next().expect("wrapper query")
    else {
        panic!("expected wrapper Query");
    };
    let target_depth = 150_usize;
    for _ in 0_usize..target_depth {
        let mut outer = template_wrap.clone();
        if let SetExpr::Select(sel) = &mut *outer.body
            && let Some(SelectItem::UnnamedExpr(Expr::Subquery(slot))) = sel.projection.first_mut()
        {
            *slot = current;
        }
        current = outer;
    }
    let mut lower_storage = tree::empty_storage();
    let present = parse::lower_and_dismantle(
        vec![Statement::Query(current)],
        SqlSource("SELECT 1"),
        Offset::from(0_u32),
        &mut lower_storage,
    )
    .expect("depth-150 scalar subquery must lower and dismantle iteratively");
    assert_eq!(
        present[syntax_types::kind_bits(Kind::Node(Node::Query))],
        Flag::Raised
    );
    assert_eq!(
        present[syntax_types::kind_bits(Kind::Node(Node::SubqueryExpr))],
        Flag::Raised
    );
    assert_eq!(
        lower_storage
            .nodes
            .iter()
            .filter(|rec| rec.kind == Node::Query)
            .count(),
        target_depth + 1_usize
    );
    assert_eq!(
        lower_storage
            .nodes
            .iter()
            .filter(|rec| rec.kind == Node::SubqueryExpr)
            .count(),
        target_depth
    );
}

fn check_nested_subqueries_not_swallowed() {
    let adapter = make_adapter();
    for sql in [
        "SELECT (SELECT 1) IS TRUE;",
        "SELECT (SELECT 1) IS NOT FALSE;",
        "SELECT (SELECT 1) IS NOT TRUE;",
        "SELECT (SELECT 1) IS UNKNOWN;",
        "SELECT (SELECT 1) IS DISTINCT FROM 0;",
        "SELECT SUBSTRING((SELECT 'a') FROM 1);",
        "SELECT (SELECT 'a') LIKE '%';",
        "SELECT POSITION((SELECT 'a') IN 'ab');",
        "SELECT TRIM((SELECT 'a'));",
        "SELECT ARRAY[(SELECT 1)];",
    ] {
        let mut consumer = CountConsumer::default();
        assert_eq!(
            open_count(&adapter, &mut consumer, sql).expect("open_tree"),
            SyntaxAcceptance::Accepted
        );
        assert_eq!(consumer.subqueries, 1_usize);
        assert_eq!(consumer.queries, 2_usize);
        assert_eq!(consumer.subquery_absent, Some(Flag::Lowered));
    }
    let mut exists_consumer = CountConsumer::default();
    assert_eq!(
        open_count(&adapter, &mut exists_consumer, "SELECT EXISTS (SELECT 1);").expect("exists"),
        SyntaxAcceptance::Accepted
    );
    assert_eq!(exists_consumer.exists_exprs, 1_usize);
    assert_eq!(exists_consumer.queries, 2_usize);
    assert_eq!(exists_consumer.exists_absent, Some(Flag::Lowered));
}

fn check_probed_laziness_and_bounded_storage() {
    let lazy_calls = Arc::new(AtomicUsize::new(0_usize));
    let kit = LazyCountingKit(Arc::clone(&lazy_calls));
    let adapter = SyntaxTreeSqlparserTreeAdapter::new(kit);
    let provider = SqlAdapterProvider(adapter);
    let cap_bytes = SOFT_CAP_NODES
        .saturating_mul(size_of::<SqlNodeRecord>())
        .saturating_add(SOFT_CAP_LEXEMES.saturating_mul(size_of::<SqlLexeme>()))
        .saturating_add(SOFT_CAP_TEXT_BYTES)
        .saturating_add(SOFT_CAP_LINES.saturating_mul(size_of::<LineStart>()))
        .saturating_add(SOFT_CAP_TEXT_BYTES.saturating_mul(size_of::<Utf8ColByte>()))
        .saturating_add(64_usize.saturating_mul(size_of::<ByteSpan>()));
    let probe = SqlStorageProbe {
        lazy_calls,
        cap_bytes,
    };
    provider_contract::check_provider_invariants_with_probe(
        &provider,
        ProviderContractSpec {
            file: "query.sql",
            tiny: "SELECT 1;\n",
            prefix: "",
            unit: "-- note\nSELECT id, name FROM users WHERE active = 1;\n",
            separator: "\n",
            suffix: "",
        },
        &probe,
    );
}

#[derive(Clone, Copy)]
enum AdapterCase {
    EndToEndSummary(&'static str),
    CapabilitiesMatch,
    DeepSubqueriesSmallStack,
    NestedSubqueriesNotSwallowed,
    ProbedLazinessAndBoundedStorage,
}

type Input = AdapterCase;
type Value = (&'static str, usize);
type Failure = WalkError;

const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("parses_sql_ctes_joins_functions_operators_scope_and_comments"),
        word: Word::Succeeds,
        input: || {
            AdapterCase::EndToEndSummary(
                "-- header\n\
                 WITH used_cte AS (SELECT id FROM src), dead_cte AS (SELECT 1)\n\
                 SELECT COUNT(a.id), ghost.x\n\
                 FROM used_cte AS a\n\
                 RIGHT JOIN other AS b ON a.id = b.id\n\
                 WHERE a.id != 0 AND EXISTS (SELECT 1 FROM third AS a WHERE a.id = 1);\n",
            )
        },
        expect: Expect::Value(("used_cte:1,dead_cte:0|COUNT|right|ghost.x|1|1", 1_usize)),
    },
    Case {
        name: CaseName("sql_capabilities_token_properties_match_token_fact_exactly"),
        word: Word::Succeeds,
        input: || AdapterCase::CapabilitiesMatch,
        expect: Expect::Value(("ok", 0_usize)),
    },
    Case {
        name: CaseName("deeply_nested_scalar_subqueries_lower_iteratively_on_small_stack"),
        word: Word::Succeeds,
        input: || AdapterCase::DeepSubqueriesSmallStack,
        expect: Expect::Value(("ok", 0_usize)),
    },
    Case {
        name: CaseName("nested_subqueries_inside_predicate_and_string_exprs_not_swallowed"),
        word: Word::Succeeds,
        input: || AdapterCase::NestedSubqueriesNotSwallowed,
        expect: Expect::Value(("ok", 0_usize)),
    },
    Case {
        name: CaseName("sql_adapter_satisfies_probed_laziness_and_bounded_storage"),
        word: Word::Succeeds,
        input: || AdapterCase::ProbedLazinessAndBoundedStorage,
        expect: Expect::Value(("ok", 0_usize)),
    },
];

fn subject(case: Input) -> Result<Value, Failure> {
    match case {
        AdapterCase::EndToEndSummary(source) => {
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
        AdapterCase::CapabilitiesMatch => {
            check_capabilities_match_token_fact();
            Ok(("ok", 0_usize))
        }
        AdapterCase::DeepSubqueriesSmallStack => {
            let handle = ThreadBuilder::new()
                .name("sql-deep-subquery".to_owned())
                .stack_size(512_usize * 1024_usize)
                .spawn(run_deep_scalar_subquery_probe)
                .expect("spawn 512 KiB stack thread");
            handle.join().expect("512 KiB SQL lowering thread panicked");
            Ok(("ok", 0_usize))
        }
        AdapterCase::NestedSubqueriesNotSwallowed => {
            check_nested_subqueries_not_swallowed();
            Ok(("ok", 0_usize))
        }
        AdapterCase::ProbedLazinessAndBoundedStorage => {
            check_probed_laziness_and_bounded_storage();
            Ok(("ok", 0_usize))
        }
    }
}

#[test]
fn succeeds() {
    crate::outbound::syntax_tree::fixtures::contract::check(&make_adapter());
    cases::run(CASES, Word::Succeeds, subject);
}
