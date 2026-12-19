//! Unit proofs for `prepare::concepts::prefix_compilation::service` CSR compilation and deduplication.
#![cfg(test)]
use super::interface::PrefixCompilationServicePort;
use crate::compare::types::{
    Comparator, ExpressionColumn, PlanConstant, PlanExpression, RowComparison,
};
use crate::compare::types::{LiteralWord, Scalar, SourceAlias};
use crate::operands::types::{CountMark, ProbeMark, RowCondition, SelectSource, SelectedColumns};
use crate::operator_catalog::collections::operators::select::types::{
    Candidates, Multiplicity, Selection,
};
use crate::operator_catalog::types::{OperatorCall, SelectArguments, UnionArguments};
use crate::prepare::concepts::prefix::schema::ChainState;
use crate::prepare::concepts::prefix::schema::TreeProjection;
use crate::prepare::concepts::prefix::schema::Unions;
use crate::prepare::concepts::prefix::schema::{CompiledExpr, PrefixCompiler, StepResult};
use crate::prepare::concepts::prefix::types::Lowering;
use crate::prepare::concepts::prefix::types::{
    MatcherPlan, PrefixAtom, PrefixCondition, PrefixDispatchOffset, PrefixMatcher, PrefixMatcherId,
};
use crate::prepare::concepts::prefix_joins::schema::PairSelectCtx;
use crate::prepare::concepts::{
    prefix_anchors, prefix_expand, prefix_fields, prefix_joins, prefix_patterns, prefix_predicates,
    prefix_probes, prefix_semijoins,
};
use crate::prepare::schema::KindDispatch;
use crate::prepare::types::{BoundGraph, FaultRisk, PlanInput};
use crate::prepare::types::{PreparedProgram, TreeForm, TreeInput};
use instrumentation::Off;
use ryo_relations::catalog::types::Relation;
use ryo_symbols::intern::interface::InternServicePort as _;
use ryo_symbols::intern::types::Dictionary;
use ryo_symbols::lookup::types::FrozenDictionary;
use ryo_table::table::schema::Shape;
use ryo_table::table::types::{CellKind, CellWord, ShapeColumn};
use ryo_tree::tree_read::types::Presence;
use std::ops::Index;

#[test]
fn csr_dispatch_indexes_each_matching_kind() {
    let kit = Off;
    let words = crate::kernel_fixture::symbols(kit);
    let dictionary = words.layer(&FrozenDictionary::default());
    let empty = crate::run_factory::prefix_compiler(words, kit).compile_program(
        &BoundGraph::default(),
        &[],
        &dictionary,
    );
    assert!(empty.matchers.is_empty());
    assert!(empty.kind_offsets.is_empty());

    let matchers = [
        PrefixMatcher {
            relation: 0.into(),
            edges_relation: None,
            plan: MatcherPlan::SingleNode {
                required_kinds: Box::from([LiteralWord(10)]),
                condition: PrefixCondition::Always,
                reads_base_text: Presence::Absent,
                needs_text: Presence::Absent,
                needs_span: Presence::Absent,
            },
        },
        PrefixMatcher {
            relation: 0.into(),
            edges_relation: None,
            plan: MatcherPlan::SingleNode {
                required_kinds: Box::from([LiteralWord(10), LiteralWord(20)]),
                condition: PrefixCondition::Always,
                reads_base_text: Presence::Absent,
                needs_text: Presence::Absent,
                needs_span: Presence::Absent,
            },
        },
    ];
    let kind_words = [CellWord::from(10_u64), CellWord::from(20_u64)];
    let KindDispatch { offsets, entries } =
        KindDispatch::from((&matchers[..], &kind_words[..], KindDispatch::default()));
    assert_eq!(
        offsets,
        vec![
            PrefixDispatchOffset(0),
            PrefixDispatchOffset(2),
            PrefixDispatchOffset(3)
        ]
    );
    assert_eq!(
        entries,
        vec![PrefixMatcherId(0), PrefixMatcherId(1), PrefixMatcherId(1)]
    );
    let reused = KindDispatch::from((
        &matchers[..],
        &kind_words[..0],
        KindDispatch { offsets, entries },
    ));
    assert_eq!(reused.offsets, []);
    assert_eq!(reused.entries, []);
}

#[test]
fn distinct_projection_can_cross_a_fused_union_but_all_cannot() {
    let kit = Off;
    let words = crate::kernel_fixture::symbols(kit);
    let patterns = prefix_patterns::factory::new(
        kit,
        words.clone(),
        prefix_predicates::factory::new(kit),
        prefix_fields::factory::new(kit),
    );
    let anchors = prefix_anchors::factory::new(kit, prefix_fields::factory::new(kit));
    let probes = prefix_probes::factory::new(kit);
    let semijoins = prefix_semijoins::factory::new(kit, patterns.clone(), probes.clone());
    let joins = prefix_joins::factory::new(kit, patterns.clone(), semijoins.clone());
    let expand = prefix_expand::factory::new(
        kit,
        words,
        prefix_predicates::factory::new(kit),
        anchors.clone(),
    );
    check(&super::factory::new(
        kit, patterns, anchors, probes, semijoins, joins, expand,
    ));
}

fn check(compiler: &impl PrefixCompilationServicePort) {
    let kit = Off;
    let words = crate::kernel_fixture::symbols(kit);
    let shape = Shape::from(vec![ShapeColumn {
        name: "id".to_owned().into(),
        kind: CellKind::Node,
    }]);
    let args = select_all();
    let work = crate::test_worker::restore_graph(
        crate::run_factory::empty_tree(),
        words,
        &[
            (
                &OperatorCall::Union(UnionArguments {
                    left: 0.into(),
                    right: 1.into(),
                    extra: Vec::new(),
                }),
                &[PlanInput::Relation(0.into()), PlanInput::Relation(1.into())],
            ),
            (
                &OperatorCall::Select(args.clone()),
                &[PlanInput::Node(0.into())],
            ),
        ],
        &[shape.clone(), shape.clone()],
        Vec::new(),
        kit,
    )
    .unwrap();
    let bound = Index::index(work.plan.as_ref(), work.node);
    assert_eq!(bound.profile.subgraph_may_fault, FaultRisk::Clean);
    let branches = [17_u64, 19].map(|kind| {
        let mut branch =
            Option::<ChainState>::from(TreeProjection::Elements(0.into(), &[], &shape)).unwrap();
        branch.regs[0].expr = CompiledExpr::Atom(PrefixAtom::KindEq(LiteralWord(kind)));
        branch
    });
    let expected = StepResult::Union(branches.to_vec());
    let unions = [Some(Vec::from(branches))];
    let selection = |multiplicity| Selection {
        admission: None,
        candidates: Candidates::All,
        values: vec![Scalar::Column(0.into(), 0.into(), CellKind::Node)],
        condition: Scalar::Value(CellKind::Flag, 1_u64.into()),
        multiplicity,
        plan: std::sync::Arc::default(),
    };
    let distinct = selection(Multiplicity::Distinct);
    let all = selection(Multiplicity::All);
    let context = PairSelectCtx {
        graph: work.plan.as_ref(),
        bound,
        selection: &distinct,
        args: &args,
        chains: &[],
    };
    let mut state = PrefixCompiler::default();
    assert_eq!(
        compiler.compile_select_step(
            &context,
            Unions(&unions),
            &work.context.dictionary,
            &mut state
        ),
        Lowering::Compiled(expected)
    );
    let unfiltered = PairSelectCtx {
        selection: &all,
        ..context
    };
    assert_eq!(
        compiler.compile_select_step(
            &unfiltered,
            Unions(&unions),
            &work.context.dictionary,
            &mut state
        ),
        Lowering::Declined
    );

    let (plan, dictionary) = kind_filter(args);
    let kinds = [CellWord::from(17_u64)];
    let empty = Box::<[LiteralWord]>::default();
    let snapshot = Box::<[LiteralWord]>::from([LiteralWord(17)]);
    assert_eq!(
        compiler
            .compile_program(work.plan.as_ref(), &kinds, &work.context.dictionary)
            .kind_words_snapshot,
        empty
    );
    assert_eq!(
        compiler
            .compile_program(plan.as_ref(), &kinds, &dictionary)
            .kind_words_snapshot,
        snapshot
    );
}

fn kind_filter(args: SelectArguments) -> (PreparedProgram, Dictionary) {
    let tree = PlanInput::Tree(TreeInput {
        relation: 0.into(),
        catalog: Relation::SyntaxTree,
        slot: 0.into(),
        form: TreeForm::Elements,
        columns: &[0.into(), 1.into()],
    });
    let tree_shape = Shape::from(vec![
        ShapeColumn {
            name: "id".to_owned().into(),
            kind: CellKind::Node,
        },
        ShapeColumn {
            name: "kind".to_owned().into(),
            kind: CellKind::Symbol,
        },
    ]);
    let condition = PlanExpression::Compare(RowComparison {
        comparator: Comparator::Equal,
        left: Box::new(PlanExpression::Column(ExpressionColumn {
            alias: SourceAlias::Unwritten,
            column: "kind".to_owned().into(),
        })),
        right: Box::new(PlanExpression::Literal(PlanConstant::Text(
            "ident".to_owned().into(),
        ))),
    });
    let filtered = OperatorCall::Select(SelectArguments {
        condition: RowCondition::Tested(condition.into()),
        ..args
    });
    let trees = crate::test_worker::restore_graph(
        crate::run_factory::empty_tree(),
        crate::kernel_fixture::symbols(Off),
        &[
            (&OperatorCall::Base(0.into()), &[tree]),
            (&filtered, &[PlanInput::Node(0.into())]),
        ],
        &[tree_shape],
        Vec::new(),
        Off,
    )
    .unwrap();
    (trees.plan, trees.context.dictionary)
}

fn select_all() -> SelectArguments {
    SelectArguments {
        sources: vec![SelectSource {
            step: 0.into(),
            alias: SourceAlias::Unwritten,
        }],
        columns: SelectedColumns::All,
        condition: RowCondition::Every,
        count: CountMark::Unmarked,
        probe: ProbeMark::Unmarked,
    }
}
