//! Unit and contract tests for `SyntaxTreeSqlparserTreeAdapter`.

use super::passes::{facts, parse};
use super::types::SqlSource;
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
    AbsentNodeMask, FieldChild, NodeFacts, NodeInterest, NodeLookup, NodeOperator, SemanticEdge,
    WalkDecision,
};
use ryo_language::walk::concepts::syntax_tree_provider::interface::{
    SyntaxPropertyMask, SyntaxTreeSessionServicePort as _,
};
use ryo_language::walk::concepts::tree_consumer::interface::{
    TreeConsumerServicePort, TreeWalkServicePort,
};
use ryo_language::{
    ByteSpan, FieldCode, Flag, KindBits, NameText, Offset, SyntaxAcceptance, SyntaxProperty,
};
use sqlparser::ast::{
    BinaryOperator, Expr, SelectItem, SetExpr, Statement, Value as SqlAstValue, ValueWithSpan,
};
use sqlparser::dialect::GenericDialect;
use sqlparser::parser::Parser;
use sqlparser::tokenizer::Span;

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
            let mut ancestors = vec![self.tree.root()];
            if let NodeLookup::Found(target) = self.tree.semantic_edge_with_ancestors(
                node,
                SemanticEdge::Declaration,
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
            if let NodeLookup::Found(target) =
                self.tree
                    .semantic_edge_with_ancestors(node, SemanticEdge::Shadowed, &mut ancestors)
            {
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

fn measure_multibyte_single_line(count: usize) -> (usize, usize) {
    let mut src = String::with_capacity(count * 3_usize + 16_usize);
    src.push_str("SELECT ");
    for idx in 0_usize..count {
        if idx > 0_usize {
            src.push(',');
        }
        src.push('é');
    }
    let mut storage = super::adapter::empty_storage();
    let _masks = parse::parse_script(SqlSource(&src), Offset::from(0_u32), &mut storage)
        .expect("valid multibyte SELECT list");

    let ident_bits = syntax_types::kind_bits(Kind::Token(SqlToken::Ident));
    let mut ident_count = 0_usize;
    for lex in &storage.lexemes {
        if lex.kind == ident_bits {
            let start = usize::try_from(u32::from(lex.span.start)).expect("start");
            let end = usize::try_from(u32::from(lex.span.end)).expect("end");
            assert_eq!(
                src.get(start..end),
                Some("é"),
                "exact multibyte byte span for ident #{ident_count}"
            );
            ident_count += 1_usize;
        }
    }
    assert_eq!(ident_count, count);
    (storage.line_index.utf8_index_steps, storage.lexemes.len())
}

#[test]
fn multibyte_single_line_coordinate_conversion_scales_linearly() {
    let (steps_256, lex_256) = measure_multibyte_single_line(256_usize);
    let (steps_1024, lex_1024) = measure_multibyte_single_line(1_024_usize);
    assert!(lex_256 >= 512_usize);
    assert!(lex_1024 >= 2_048_usize);
    // Indexing scans each character on the non-ASCII line once; all token & AST lookups are O(1).
    assert!(
        steps_256 <= 600_usize,
        "expected O(L) UTF-8 index steps for N=256, got {steps_256}"
    );
    assert!(
        steps_1024 <= 2_200_usize,
        "expected O(L) UTF-8 index steps for N=1024, got {steps_1024}"
    );
    assert!(
        steps_1024 <= steps_256 * 5_usize,
        "4x longer multibyte line must scale linearly: 256 -> {steps_256}, 1024 -> {steps_1024}"
    );
}

#[test]
fn sql_capabilities_token_properties_match_token_fact_exactly() {
    let caps = make_adapter().capabilities();
    let supported_state = SyntaxPropertyMask::ALL.support(SyntaxProperty::StaticName);
    let unsupported_state = SyntaxPropertyMask::ALL
        .without(SyntaxProperty::StaticName)
        .support(SyntaxProperty::StaticName);

    let all_properties = [
        SyntaxProperty::ExpressionKey,
        SyntaxProperty::ExpressionPure,
        SyntaxProperty::NumericRadix,
        SyntaxProperty::NumericValue,
        SyntaxProperty::NumericDigits,
        SyntaxProperty::NumericSuffix,
        SyntaxProperty::NumericFloat,
        SyntaxProperty::RangeStart,
        SyntaxProperty::NumericOrder,
        SyntaxProperty::RangeEnd,
        SyntaxProperty::StaticName,
        SyntaxProperty::QualifiedName,
        SyntaxProperty::NumericExact,
        SyntaxProperty::StringDecoded,
        SyntaxProperty::StringRaw,
        SyntaxProperty::StringEscaped,
        SyntaxProperty::DecorationTarget,
        SyntaxProperty::DecorationArguments,
        SyntaxProperty::DecorationItem,
        SyntaxProperty::BindingId,
        SyntaxProperty::BindingKind,
        SyntaxProperty::BindingState,
        SyntaxProperty::BindingAccess,
        SyntaxProperty::BindingReads,
        SyntaxProperty::BindingWrites,
        SyntaxProperty::ScopeId,
        SyntaxProperty::FlowReachable,
        SyntaxProperty::FlowImplicitReturn,
        SyntaxProperty::PatternStatus,
        SyntaxProperty::PatternFlags,
        SyntaxProperty::PatternCharacter,
        SyntaxProperty::PatternClass,
        SyntaxProperty::BindingDepth,
        SyntaxProperty::BindingValueReads,
        SyntaxProperty::BindingDeclaration,
        SyntaxProperty::FlowPath,
        SyntaxProperty::PatternSequence,
        SyntaxProperty::PatternIssue,
        SyntaxProperty::PatternReference,
        SyntaxProperty::BindingTarget,
    ];
    for prop in all_properties {
        let expected = if facts::is_supported_token_property(prop) == Flag::Raised {
            supported_state
        } else {
            unsupported_state
        };
        assert_eq!(
            caps.token_properties.support(prop),
            expected,
            "SQL capabilities().token_properties mismatch for {prop:?}"
        );
    }
    // Specifically verify QualifiedName is node-only (supported on nodes, unsupported on tokens).
    assert_eq!(
        caps.supported_properties
            .support(SyntaxProperty::QualifiedName),
        supported_state
    );
    assert_eq!(
        caps.token_properties.support(SyntaxProperty::QualifiedName),
        unsupported_state
    );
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
    fn finish_unreported(&mut self) {}
    fn syntax_diagnostic(&mut self, span: ByteSpan) {
        let ByteSpan { .. } = span;
    }
    type Walk<'a, T: SyntaxTreeServicePort + 'a>
        = CountWalk<'a, T>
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

fn open_count<P>(
    adapter: &P,
    consumer: &mut CountConsumer,
    source: &str,
) -> Result<SyntaxAcceptance, WalkError>
where
    P: SyntaxTreeOutboundPort,
{
    let mut storage = adapter.storage();
    let mut session = P::Session::from((adapter, consumer, &mut storage));
    session.open_tree(
        NameText::from("nested.sql"),
        ByteSlice::from(source.as_bytes()),
    )
}

fn run_deep_scalar_subquery_probe() {
    // 1. End-to-end `open_tree` with deeply nested scalar subqueries parsed by `sqlparser`.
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
        let res = open_count(&adapter, &mut consumer, &sql);
        if res == Ok(SyntaxAcceptance::Accepted) {
            assert_eq!(consumer.queries, depth);
            assert_eq!(consumer.subqueries, depth.saturating_sub(1_usize));
            max_parsed_depth = depth;
        }
    }
    assert!(
        max_parsed_depth >= 15_usize,
        "expected sqlparser to parse nested scalar subqueries, got max depth {max_parsed_depth}"
    );

    // 2. Programmatically construct a depth-150 nested scalar-subquery AST
    //    (`SELECT (SELECT (SELECT ... 1))`) and run production `lower_and_dismantle`
    //    on a 512 KiB stack to prove zero recursive lowering, span derivation, or Drop.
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

    let stmt = Statement::Query(current);
    let mut lower_storage = super::adapter::empty_storage();
    let present = parse::lower_and_dismantle(
        vec![stmt],
        SqlSource("SELECT 1"),
        Offset::from(0_u32),
        &mut lower_storage,
    )
    .expect("depth-150 scalar subquery must lower and dismantle iteratively on 512 KiB stack");

    let query_bits = syntax_types::kind_bits(Kind::Node(Node::Query));
    let subq_bits = syntax_types::kind_bits(Kind::Node(Node::SubqueryExpr));
    assert_eq!(present[query_bits], Flag::Raised);
    assert_eq!(present[subq_bits], Flag::Raised);
    let query_count = lower_storage
        .nodes
        .iter()
        .filter(|rec| rec.kind == Node::Query)
        .count();
    let subq_count = lower_storage
        .nodes
        .iter()
        .filter(|rec| rec.kind == Node::SubqueryExpr)
        .count();
    assert_eq!(query_count, target_depth + 1_usize);
    assert_eq!(subq_count, target_depth);
    run_deep_binary_chain_probe();
}

fn run_deep_binary_chain_probe() {
    let dialect = GenericDialect {};
    let bin_depth = 1_000_usize;
    let one = || {
        Expr::Value(ValueWithSpan {
            value: SqlAstValue::Number("1".to_owned(), false),
            span: Span::empty(),
        })
    };
    let mut chain = one();
    for _ in 0_usize..bin_depth {
        chain = Expr::BinaryOp {
            left: Box::new(chain),
            op: BinaryOperator::Plus,
            right: Box::new(one()),
        };
    }
    let mut bin_stmts = Parser::parse_sql(&dialect, "SELECT 1").expect("parse base SELECT");
    if let Some(Statement::Query(query)) = bin_stmts.first_mut()
        && let SetExpr::Select(sel) = &mut *query.body
        && let Some(SelectItem::UnnamedExpr(slot)) = sel.projection.first_mut()
    {
        *slot = chain;
    }
    let mut bin_storage = super::adapter::empty_storage();
    let bin_present = parse::lower_and_dismantle(
        bin_stmts,
        SqlSource("SELECT 1"),
        Offset::from(0_u32),
        &mut bin_storage,
    )
    .expect("depth-1000 binary chain must lower and dismantle iteratively on 512 KiB stack");
    assert_eq!(
        bin_present[syntax_types::kind_bits(Kind::Node(Node::BinaryExpr))],
        Flag::Raised
    );
    let bin_count = bin_storage
        .nodes
        .iter()
        .filter(|rec| rec.kind == Node::BinaryExpr)
        .count();
    assert_eq!(bin_count, bin_depth);
}

#[test]
fn deeply_nested_scalar_subqueries_lower_iteratively_on_small_stack() {
    let handle = std::thread::Builder::new()
        .name("sql-deep-subquery".to_owned())
        .stack_size(512_usize * 1024_usize)
        .spawn(run_deep_scalar_subquery_probe)
        .expect("spawn 512 KiB stack thread");
    handle.join().expect("512 KiB SQL lowering thread panicked");
}

#[test]
fn nested_subqueries_inside_predicate_and_string_exprs_are_not_swallowed() {
    let adapter = make_adapter();
    let scalar_cases = [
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
    ];
    for sql in scalar_cases {
        let mut consumer = CountConsumer::default();
        let status = open_count(&adapter, &mut consumer, sql).expect("open_tree");
        assert_eq!(status, SyntaxAcceptance::Accepted, "SQL rejected: {sql}");
        assert_eq!(
            consumer.subqueries, 1_usize,
            "nested SubqueryExpr must not be swallowed in `{sql}`"
        );
        assert_eq!(
            consumer.queries, 2_usize,
            "outer and inner Query must both be lowered in `{sql}`"
        );
        assert_eq!(
            consumer.subquery_absent,
            Some(Flag::Lowered),
            "absent_nodes must certify SubqueryExpr present (not absent) in `{sql}`"
        );
    }

    let mut exists_consumer = CountConsumer::default();
    let exists_status =
        open_count(&adapter, &mut exists_consumer, "SELECT EXISTS (SELECT 1);").expect("exists");
    assert_eq!(exists_status, SyntaxAcceptance::Accepted);
    assert_eq!(exists_consumer.exists_exprs, 1_usize);
    assert_eq!(exists_consumer.queries, 2_usize);
    assert_eq!(exists_consumer.exists_absent, Some(Flag::Lowered));
}
