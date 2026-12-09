//! Tests for witness algebra domain and need builder simplification.

use super::service::{CompileTarget, WitnessBuilder};
use super::types::{
    DOMAIN_ANY, DOMAIN_EMPTY, NEED_ANY, NEED_EMPTY, ScreenDomain, ScreenNeed, WitnessProgram,
};
use crate::screen::concepts::patterns::types::PatternMemo;
use instrumentation::Off;
use rustc_hash::FxHashMap;
use ryo_operators::{
    CompareService, CountMark, ExpressionColumn, Function, FunctionCall, KernelsService,
    LiteralText, LogicalNode, OperatorCall, PlanConstant, PlanExpression, PlanInput, PlanInputList,
    Prepare as _, PrepareService, PreparedProgram, ProbeMark, RelationInput, RowCondition,
    SelectArguments, SelectItem, SelectSource, SelectedColumns, SourceAlias, StepNumber, StepScope,
    TreeForm, TreeInput,
};
use ryo_programs::LoadEntry;
use ryo_relations::{CatalogService, DescriptionService, Relation};
use ryo_symbols::{FrozenDictionary, Intern as _, TextBytes};
use ryo_table::{CellKind, ColumnName, ColumnNumber, Count, Shape, ShapeColumn};
use ryo_tree::KindBits;

#[test]
fn witness_builder_simplifies_identity_and_empty_combinators() {
    let mut dict = ryo_symbols::intern::service::layer(&FrozenDictionary::default());
    let absent = dict.reserve(TextBytes::from(b"".as_slice()));
    let programs = ryo_programs::programs(
        ryo_symbols::intern::service::freeze(dict),
        absent,
        Vec::new(),
        Vec::<LoadEntry>::new(),
    );
    let plan = PreparedProgram::default();
    let target = CompileTarget {
        offers: FxHashMap::default(),
    };
    let memo = PatternMemo::default();
    let compare = CompareService::new(Off);
    let mut builder = WitnessBuilder {
        program: WitnessProgram::empty(),
        loaded: &programs,
        plan: &plan,
        target: &target,
        memo: &memo,
        compare: &compare,
        catalog: &CatalogService,
        description: &DescriptionService,
        fact_by_relation: FxHashMap::default(),
        nodes: FxHashMap::default(),
    };
    let kind_dom = builder.add_domain(ScreenDomain::Kind(KindBits::from(2_u16)));
    assert_eq!(
        builder.add_domain(ScreenDomain::Both {
            left: DOMAIN_ANY,
            right: kind_dom,
        }),
        kind_dom,
        "Both(ANY, d) must simplify to d"
    );
    assert_eq!(
        builder.add_domain(ScreenDomain::Both {
            left: DOMAIN_EMPTY,
            right: kind_dom,
        }),
        DOMAIN_EMPTY,
        "Both(EMPTY, d) must simplify to EMPTY"
    );
    let some_kind = builder.add_need(ScreenNeed::Some(kind_dom));
    assert_eq!(
        builder.add_need(ScreenNeed::Either {
            left: NEED_ANY,
            right: some_kind,
        }),
        NEED_ANY,
        "Either(ANY, n) must simplify to ANY"
    );
    assert_eq!(
        builder.add_need(ScreenNeed::Both {
            left: NEED_EMPTY,
            right: some_kind,
        }),
        NEED_EMPTY,
        "Both(EMPTY, n) must simplify to EMPTY"
    );
}

fn col(name: &str) -> ColumnName {
    ColumnName::from(name.to_owned())
}

fn syntax_tree_shape() -> Shape {
    Shape::from(vec![
        ShapeColumn {
            name: col("id"),
            kind: CellKind::Node,
        },
        ShapeColumn {
            name: col("kind"),
            kind: CellKind::Symbol,
        },
        ShapeColumn {
            name: col("text"),
            kind: CellKind::Symbol,
        },
        ShapeColumn {
            name: col("file"),
            kind: CellKind::File,
        },
        ShapeColumn {
            name: col("span"),
            kind: CellKind::Span,
        },
    ])
}

fn select_op(from: usize, columns: SelectedColumns, condition: RowCondition) -> OperatorCall {
    OperatorCall::Select(SelectArguments {
        sources: vec![SelectSource {
            step: StepNumber::from(from),
            alias: SourceAlias::Unwritten,
        }],
        columns,
        condition,
        probe: ProbeMark::Unmarked,
        count: CountMark::Unmarked,
    })
}

fn glob_expr(column: &str, pattern: &str) -> PlanExpression {
    PlanExpression::Call(FunctionCall {
        function: Function::GlobAny,
        arguments: vec![
            PlanExpression::Column(ExpressionColumn {
                column: col(column),
                alias: SourceAlias::Unwritten,
            }),
            PlanExpression::Literal(PlanConstant::Text(LiteralText::from(pattern.to_owned()))),
        ],
    })
}

fn b3_operators() -> (OperatorCall, OperatorCall, OperatorCall, OperatorCall) {
    let base_call = OperatorCall::Base(RelationInput::from(0_u32));
    let reorder_select = select_op(
        0,
        SelectedColumns::Items(
            vec![
                SelectItem {
                    value: PlanExpression::Column(ExpressionColumn {
                        column: col("id"),
                        alias: SourceAlias::Unwritten,
                    }),
                    name: col("id"),
                },
                SelectItem {
                    value: PlanExpression::Column(ExpressionColumn {
                        column: col("span"),
                        alias: SourceAlias::Unwritten,
                    }),
                    name: col("span"),
                },
                SelectItem {
                    value: PlanExpression::Column(ExpressionColumn {
                        column: col("file"),
                        alias: SourceAlias::Unwritten,
                    }),
                    name: col("file"),
                },
            ]
            .into(),
        ),
        RowCondition::Tested(glob_expr("text", "target_fn").into()),
    );
    let lower_call = select_op(
        0,
        SelectedColumns::Items(
            vec![SelectItem {
                value: PlanExpression::Call(FunctionCall {
                    function: Function::Lower,
                    arguments: vec![PlanExpression::Column(ExpressionColumn {
                        column: col("text"),
                        alias: SourceAlias::Unwritten,
                    })],
                }),
                name: col("ltext"),
            }]
            .into(),
        ),
        RowCondition::Every,
    );
    let derived_glob = select_op(
        2,
        SelectedColumns::All,
        RowCondition::Tested(glob_expr("ltext", "foo").into()),
    );
    (base_call, reorder_select, lower_call, derived_glob)
}

fn build_b3_plan() -> (
    ryo_programs::Programs,
    PreparedProgram,
    ryo_operators::PlanNodeId,
    ryo_operators::PlanNodeId,
) {
    let cols: Vec<ColumnNumber> = (0_u32..5_u32).map(ColumnNumber::from).collect();
    let tree_in = PlanInput::Tree(TreeInput {
        relation: RelationInput::from(0_u32),
        catalog: Relation::SyntaxTree,
        slot: Count::from(0_usize),
        form: TreeForm::Elements,
        columns: &cols,
    });
    let (base_call, reorder_select, lower_call, derived_glob) = b3_operators();
    let mut logical = ryo_operators::prepare::service::logical_program();
    ryo_operators::prepare::service::input(&mut logical, tree_in, syntax_tree_shape());
    let base_in = [tree_in];
    let n0 = ryo_operators::prepare::service::node(
        &mut logical,
        LogicalNode {
            call: &base_call,
            inputs: PlanInputList(&base_in),
            scope: StepScope::PerFile,
        },
    );
    let from_n0 = [PlanInput::Node(n0)];
    let n_reordered = ryo_operators::prepare::service::node(
        &mut logical,
        LogicalNode {
            call: &reorder_select,
            inputs: PlanInputList(&from_n0),
            scope: StepScope::PerFile,
        },
    );
    let n_lower = ryo_operators::prepare::service::node(
        &mut logical,
        LogicalNode {
            call: &lower_call,
            inputs: PlanInputList(&from_n0),
            scope: StepScope::PerFile,
        },
    );
    let from_lower = [PlanInput::Node(n_lower)];
    let n_derived = ryo_operators::prepare::service::node(
        &mut logical,
        LogicalNode {
            call: &derived_glob,
            inputs: PlanInputList(&from_lower),
            scope: StepScope::PerFile,
        },
    );
    let prepare = PrepareService::new(KernelsService::new(CompareService::new(Off), Off), Off);
    let mut dict = ryo_symbols::intern::service::layer(&FrozenDictionary::default());
    let absent = dict.reserve(TextBytes::from(b"".as_slice()));
    let plan = prepare.prepare(&logical, &[], &mut dict).expect("prepare");
    let programs = ryo_programs::programs(
        ryo_symbols::intern::service::freeze(dict),
        absent,
        Vec::new(),
        Vec::<LoadEntry>::new(),
    );
    (programs, plan, n_reordered, n_derived)
}

#[test]
fn b3_reads_input_shape_and_never_attaches_text_domain_to_derived_column() {
    let (programs, plan, n_reordered, n_derived) = build_b3_plan();
    let target = CompileTarget {
        offers: FxHashMap::default(),
    };
    let memo = PatternMemo::default();
    let compare = CompareService::new(Off);
    let mut builder = WitnessBuilder {
        program: WitnessProgram::empty(),
        loaded: &programs,
        plan: &plan,
        target: &target,
        memo: &memo,
        compare: &compare,
        catalog: &CatalogService,
        description: &DescriptionService,
        fact_by_relation: FxHashMap::default(),
        nodes: FxHashMap::default(),
    };

    let w_reordered = builder.compile_node(n_reordered);
    assert!(
        matches!(
            builder.program.as_ref().domains.get(w_reordered.domain.0),
            Some(ScreenDomain::Text(pat)) if pat.0.as_ref() == "target_fn"
        ),
        "B3: reordered output putting File at index 2 must still read input col 2 as source text"
    );
    assert!(
        !builder
            .program
            .as_ref()
            .needs
            .iter()
            .any(|need| matches!(need, ScreenNeed::PathMatches { .. })),
        "B3: must not misclassify input text column as PathMatches due to output shape"
    );

    let w_derived = builder.compile_node(n_derived);
    assert_eq!(
        w_derived.domain, DOMAIN_ANY,
        "B3: derived lower(text) glob must NEVER attach ScreenDomain::Text or TextMatching"
    );
    assert!(
        w_derived.exact.is_none(),
        "B3/B4: derived glob is uncaptured and must invalidate exact provenance"
    );
}
