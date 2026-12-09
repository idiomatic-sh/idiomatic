//! Tests for clause interning, requirement caching, B1 gate narrowing, and B2 plain-glob provenance.

use super::schema::{collect_word_clauses, intern_shape_clause, intern_word_clause};
use super::types::{ClauseSpelling, RawClause};
use instrumentation::Off;
use rustc_hash::{FxHashMap, FxHashSet};
use ryo_operators::{
    AntijoinArguments, CompareService, CountMark, ExpressionColumn, Function, FunctionCall,
    KernelsService, LiteralText, LogicalNode, OperatorCall, PlanConstant, PlanExpression,
    PlanInput, PlanInputList, PlanNodeId, PlanNumber, Prepare as _, PrepareService,
    PreparedProgram, ProbeMark, RelationInput, RowCondition, SelectArguments, SelectItem,
    SelectSource, SelectedColumns, SetArguments, SourceAlias, StepInputs, StepNumber, StepScope,
    TreeForm, TreeInput, WholeNumber, WorklistArguments,
};
use ryo_relations::Relation;
use ryo_symbols::FrozenDictionary;
use ryo_table::{CellKind, ColumnName, ColumnNumber, Count, NameText, Shape, ShapeColumn};
use ryo_tree::Presence;
use std::collections::BTreeSet;
use std::sync::Arc;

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

fn call_expr(func: Function, name: &str, lit: &str) -> PlanExpression {
    PlanExpression::Call(FunctionCall {
        function: func,
        arguments: vec![
            PlanExpression::Column(ExpressionColumn {
                column: col(name),
                alias: SourceAlias::Unwritten,
            }),
            PlanExpression::Literal(PlanConstant::Text(LiteralText::from(lit.to_owned()))),
        ],
    })
}

fn select_call(from: usize, columns: SelectedColumns, cond: RowCondition) -> OperatorCall {
    OperatorCall::Select(SelectArguments {
        sources: vec![SelectSource {
            step: StepNumber::from(from),
            alias: SourceAlias::Unwritten,
        }],
        columns,
        condition: cond,
        probe: ProbeMark::Unmarked,
        count: CountMark::Unmarked,
    })
}

fn prepare_chain(
    calls: &[(&OperatorCall, &[usize])],
) -> (PreparedProgram, PlanNodeId, FrozenDictionary) {
    let shape = syntax_tree_shape();
    let cols: Vec<ColumnNumber> = (0_u32..5_u32).map(ColumnNumber::from).collect();
    let tree_in = PlanInput::Tree(TreeInput {
        relation: RelationInput::from(0_u32),
        catalog: Relation::SyntaxTree,
        slot: Count::from(0_usize),
        form: TreeForm::Elements,
        columns: &cols,
    });
    let input_vecs: Vec<Vec<PlanInput<'_>>> = calls
        .iter()
        .map(|&(_, deps)| {
            if deps.is_empty() {
                vec![tree_in]
            } else {
                deps.iter()
                    .map(|&dep| PlanInput::Node(PlanNodeId::from(u32::try_from(dep).unwrap_or(0))))
                    .collect()
            }
        })
        .collect();
    let mut logical = ryo_operators::prepare::service::logical_program();
    ryo_operators::prepare::service::input(&mut logical, tree_in, shape);
    let mut last = PlanNodeId::from(0_u32);
    for (&(call, _), ins) in calls.iter().zip(input_vecs.iter()) {
        last = ryo_operators::prepare::service::node(
            &mut logical,
            LogicalNode {
                call,
                inputs: PlanInputList(ins),
                scope: StepScope::PerFile,
            },
        );
    }
    let prepare = PrepareService::new(KernelsService::new(CompareService::new(Off), Off), Off);
    let mut dict = ryo_symbols::intern::service::layer(&FrozenDictionary::default());
    let prepared = prepare
        .prepare(&logical, &[], &mut dict)
        .expect("prepare graph");
    (prepared, last, ryo_symbols::intern::service::freeze(dict))
}

fn clause_count(calls: &[(&OperatorCall, &[usize])]) -> usize {
    let (plan, root, dict) = prepare_chain(calls);
    collect_word_clauses(
        &plan,
        root,
        &dict,
        &FxHashMap::default(),
        &mut FxHashMap::default(),
        &mut FxHashSet::default(),
    )
    .items
    .len()
}

#[test]
fn shape_and_word_clauses_deduplicate_and_flag_unknown_terms() {
    let mut shapes = Vec::new();
    let mut shape_dedup = FxHashMap::default();
    let (kinds, fields) = ([NameText::from("alpha")], [NameText::from("body")]);
    let known = RawClause(Arc::new(BTreeSet::from([ClauseSpelling(Box::from(
        "k:alpha",
    ))])));
    let id_first = intern_shape_clause(&known, &kinds, &fields, &mut shapes, &mut shape_dedup);
    let id_second = intern_shape_clause(&known, &kinds, &fields, &mut shapes, &mut shape_dedup);
    assert_eq!(
        id_first, id_second,
        "identical shape clauses must share one deduplicated ClauseId"
    );
    let unknown = RawClause(Arc::new(BTreeSet::from([ClauseSpelling(Box::from(
        "k:missing",
    ))])));
    let id_unknown = intern_shape_clause(&unknown, &kinds, &fields, &mut shapes, &mut shape_dedup);
    assert_eq!(
        shapes.get(id_unknown.0).map(|clause| clause.has_unknown),
        Some(Presence::Present)
    );

    let mut dict = ryo_symbols::intern::service::layer(&FrozenDictionary::default());
    let (mut word_clauses, mut word_dedup) = (Vec::new(), FxHashMap::default());
    let raw_word = RawClause(Arc::new(BTreeSet::from([ClauseSpelling(Box::from(
        "token",
    ))])));
    let w1 = intern_word_clause(&raw_word, &mut dict, &mut word_clauses, &mut word_dedup);
    let w2 = intern_word_clause(&raw_word, &mut dict, &mut word_clauses, &mut word_dedup);
    assert_eq!(
        w1, w2,
        "identical word clauses must share one deduplicated ClauseId"
    );
}

#[test]
fn b1_antijoin_difference_and_worklist_ignore_right_and_step_words() {
    let base = OperatorCall::Base(RelationInput::from(0_u32));
    let right_glob = select_call(
        0,
        SelectedColumns::All,
        RowCondition::Tested(call_expr(Function::GlobAny, "text", "right_only").into()),
    );
    let anti = OperatorCall::Antijoin(AntijoinArguments {
        left: StepNumber::from(0),
        right: StepNumber::from(1),
        left_on: vec![col("id")],
        right_on: vec![col("id")],
    });
    let diff = OperatorCall::Difference(SetArguments {
        written_inputs: StepInputs(vec![StepNumber::from(0), StepNumber::from(1)]),
        left: StepNumber::from(0),
        right: StepNumber::from(1),
    });
    assert_eq!(
        clause_count(&[(&base, &[]), (&right_glob, &[0]), (&anti, &[0, 1])]),
        0
    );
    assert_eq!(
        clause_count(&[(&base, &[]), (&right_glob, &[0]), (&diff, &[0, 1])]),
        0
    );

    let edge_sel = select_call(
        1,
        SelectedColumns::Items(
            vec![
                SelectItem {
                    value: PlanExpression::Column(ExpressionColumn {
                        column: col("id"),
                        alias: SourceAlias::Unwritten,
                    }),
                    name: col("src"),
                },
                SelectItem {
                    value: PlanExpression::Column(ExpressionColumn {
                        column: col("id"),
                        alias: SourceAlias::Unwritten,
                    }),
                    name: col("dst"),
                },
                SelectItem {
                    value: PlanExpression::Number(PlanNumber::Whole(WholeNumber::from(0_i64))),
                    name: col("ord"),
                },
                SelectItem {
                    value: PlanExpression::Column(ExpressionColumn {
                        column: col("text"),
                        alias: SourceAlias::Unwritten,
                    }),
                    name: col("st"),
                },
            ]
            .into(),
        ),
        RowCondition::Every,
    );
    let work = OperatorCall::Worklist(WorklistArguments {
        from: StepNumber::from(0),
        edges: StepNumber::from(2),
        lattice: StepNumber::from(2),
        root: col("id"),
        state: col("text"),
        source: col("src"),
        destination: col("dst"),
        order: col("ord"),
        before: col("st"),
        output: col("reached"),
        after: col("st"),
        lower: col("st"),
        upper: col("st"),
        root_keys: Vec::new(),
        edge_keys: Vec::new(),
        written_inputs: StepInputs(vec![
            StepNumber::from(0),
            StepNumber::from(2),
            StepNumber::from(2),
        ]),
    });
    assert_eq!(
        clause_count(&[
            (&base, &[]),
            (&right_glob, &[0]),
            (&edge_sel, &[1]),
            (&work, &[0, 2, 2])
        ]),
        0,
        "B1: Worklist edge/lattice word must never become a required clause"
    );
}

#[test]
fn b2_word_clauses_only_for_wildcard_free_glob_on_proven_source_text() {
    let base = OperatorCall::Base(RelationInput::from(0_u32));
    for (func, col_name, lit) in [
        (Function::StartsWith, "text", "get"),
        (Function::EndsWith, "text", "Fn"),
        (Function::Matches, "text", "foo"),
        (Function::GlobAny, "text", "get*"),
        (Function::GlobAny, "kind", "function"),
    ] {
        let sel = select_call(
            0,
            SelectedColumns::All,
            RowCondition::Tested(call_expr(func, col_name, lit).into()),
        );
        assert_eq!(
            clause_count(&[(&base, &[]), (&sel, &[0])]),
            0,
            "B2: {func:?}({col_name}, {lit}) must not emit a whole-word prerequisite clause"
        );
    }

    let lower_call = select_call(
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
    let derived_glob = select_call(
        1,
        SelectedColumns::All,
        RowCondition::Tested(call_expr(Function::GlobAny, "ltext", "foo").into()),
    );
    assert_eq!(
        clause_count(&[(&base, &[]), (&lower_call, &[0]), (&derived_glob, &[1])]),
        0,
        "B2: derived lower(text) glob must not emit a whole-word prerequisite clause"
    );

    let plain_glob = select_call(
        0,
        SelectedColumns::All,
        RowCondition::Tested(call_expr(Function::GlobAny, "text", "target_fn").into()),
    );
    assert_eq!(
        clause_count(&[(&base, &[]), (&plain_glob, &[0])]),
        1,
        "B2: wildcard-free GlobAny on unmodified SyntaxTree.text must emit one word clause"
    );
}
