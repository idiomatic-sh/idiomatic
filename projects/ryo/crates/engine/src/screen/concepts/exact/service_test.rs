//! Tests for exact-certificate derivation.

use super::service::{ExactAnalyzer, build_certificate, field_from_kind};
use super::types::{
    ExactColumn, ExactField, ExactOutputColumn, LocationColumn, RowDerivation, TreeDepth,
};
use crate::screen::concepts::compile::types::{
    DOMAIN_ANY, DomainId, ExactRowState, NEED_EMPTY, RootIndex, ScreenDomain, WitnessProgram,
};
use instrumentation::Off;
use ryo_operators::{
    AntijoinArguments, CompareService, CountMark, ExpressionColumn, Function, FunctionCall,
    KernelsService, LiteralText, LogicalNode, OperatorCall, OperatorCatalogService, PlanConstant,
    PlanExpression, PlanInput, PlanInputList, Prepare as _, PrepareService, ProbeMark,
    ProjectArguments, RelationInput, RowCondition, SelectArguments, SelectSource, SelectedColumns,
    SetArguments, SourceAlias, StepInputs, StepNumber, StepScope, TreeForm, TreeInput,
};
use ryo_relations::{CatalogService, Relation};
use ryo_symbols::FrozenDictionary;
use ryo_table::{CellKind, ColumnName, ColumnNumber, Count, Shape, ShapeColumn};
use ryo_tree::KindBits;

#[test]
fn field_from_kind_maps_location_columns_and_rejects_scalars() {
    assert_eq!(
        field_from_kind(CellKind::File),
        ExactField::Location(LocationColumn::File),
        "File kind maps to LocationColumn::File"
    );
    assert_eq!(
        field_from_kind(CellKind::Node),
        ExactField::Location(LocationColumn::Node),
        "Node kind maps to LocationColumn::Node"
    );
    assert_eq!(
        field_from_kind(CellKind::Span),
        ExactField::Location(LocationColumn::Span),
        "Span kind maps to LocationColumn::Span"
    );
    assert_eq!(
        field_from_kind(CellKind::Symbol),
        ExactField::Other,
        "Symbol kind is not a location column"
    );
}

#[test]
fn build_certificate_requires_non_any_domain_pure_row_and_file_and_span() {
    let mut program = WitnessProgram::empty();
    let kind_dom = DomainId(program.domains.len());
    program
        .domains
        .push(ScreenDomain::Kind(KindBits::from(2_u16)));
    let uncertified_any = ExactRowState {
        nodes: DOMAIN_ANY,
        guard: NEED_EMPTY,
        extra_facts: Box::new([]),
        columns: vec![
            ExactColumn {
                depth: TreeDepth(0_u8),
                field: ExactField::Location(LocationColumn::File),
            },
            ExactColumn {
                depth: TreeDepth(0_u8),
                field: ExactField::Location(LocationColumn::Span),
            },
        ]
        .into(),
        derivation: RowDerivation::Pure,
        distinct: ryo_tree::Presence::Absent,
    };
    assert!(
        build_certificate(&program, RootIndex(0_usize), &uncertified_any).is_none(),
        "DOMAIN_ANY must not certify an exact output"
    );

    let certified = ExactRowState {
        nodes: kind_dom,
        guard: NEED_EMPTY,
        extra_facts: Box::new([]),
        columns: vec![
            ExactColumn {
                depth: TreeDepth(0_u8),
                field: ExactField::Location(LocationColumn::File),
            },
            ExactColumn {
                depth: TreeDepth(0_u8),
                field: ExactField::Location(LocationColumn::Node),
            },
            ExactColumn {
                depth: TreeDepth(0_u8),
                field: ExactField::Location(LocationColumn::Span),
            },
        ]
        .into(),
        derivation: RowDerivation::Pure,
        distinct: ryo_tree::Presence::Absent,
    };
    let cert = build_certificate(&program, RootIndex(0_usize), &certified);
    assert!(
        cert.is_some(),
        "pure depth-zero File/Node/Span row over a constrained domain must certify"
    );
    if let Some(proof) = cert {
        assert_eq!(
            proof.columns.as_ref(),
            &[
                ExactOutputColumn::Location(LocationColumn::File),
                ExactOutputColumn::Location(LocationColumn::Node),
                ExactOutputColumn::Location(LocationColumn::Span)
            ],
            "certificate must preserve exact column order"
        );
    }
}

fn col(name: &str) -> ColumnName {
    ColumnName::from(name.to_owned())
}

fn b4_tree_shape() -> Shape {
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

fn build_b4_propagation_plan() -> (
    ryo_operators::PreparedProgram,
    ryo_operators::PlanNodeId,
    ryo_operators::PlanNodeId,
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
    let base_call = OperatorCall::Base(RelationInput::from(0_u32));
    let project_call = OperatorCall::Project(ProjectArguments {
        from: StepNumber::from(0_usize),
        columns: vec![col("file"), col("span"), col("id")],
    });
    let antijoin_call = OperatorCall::Antijoin(AntijoinArguments {
        left: StepNumber::from(0_usize),
        right: StepNumber::from(0_usize),
        left_on: vec![col("id")],
        right_on: vec![col("id")],
    });
    let diff_call = OperatorCall::Difference(SetArguments {
        written_inputs: StepInputs(vec![StepNumber::from(0_usize), StepNumber::from(0_usize)]),
        left: StepNumber::from(0_usize),
        right: StepNumber::from(0_usize),
    });
    let select_call = OperatorCall::Select(SelectArguments {
        sources: vec![SelectSource {
            step: StepNumber::from(0_usize),
            alias: SourceAlias::Unwritten,
        }],
        columns: SelectedColumns::All,
        condition: RowCondition::Tested(
            PlanExpression::Call(FunctionCall {
                function: Function::GlobAny,
                arguments: vec![
                    PlanExpression::Column(ExpressionColumn {
                        column: col("text"),
                        alias: SourceAlias::Unwritten,
                    }),
                    PlanExpression::Literal(PlanConstant::Text(LiteralText::from(
                        "foo".to_owned(),
                    ))),
                ],
            })
            .into(),
        ),
        probe: ProbeMark::Unmarked,
        count: CountMark::Unmarked,
    });
    let mut logical = ryo_operators::prepare::service::logical_program();
    ryo_operators::prepare::service::input(&mut logical, tree_in, b4_tree_shape());
    let base_in = [tree_in];
    let n0 = ryo_operators::prepare::service::node(
        &mut logical,
        LogicalNode {
            call: &base_call,
            inputs: PlanInputList(&base_in),
            scope: StepScope::PerFile,
        },
    );
    let one_n0 = [PlanInput::Node(n0)];
    let two_n0 = [PlanInput::Node(n0), PlanInput::Node(n0)];
    let n_proj = ryo_operators::prepare::service::node(
        &mut logical,
        LogicalNode {
            call: &project_call,
            inputs: PlanInputList(&one_n0),
            scope: StepScope::PerFile,
        },
    );
    let n_anti = ryo_operators::prepare::service::node(
        &mut logical,
        LogicalNode {
            call: &antijoin_call,
            inputs: PlanInputList(&two_n0),
            scope: StepScope::PerFile,
        },
    );
    let n_diff = ryo_operators::prepare::service::node(
        &mut logical,
        LogicalNode {
            call: &diff_call,
            inputs: PlanInputList(&two_n0),
            scope: StepScope::PerFile,
        },
    );
    let n_sel = ryo_operators::prepare::service::node(
        &mut logical,
        LogicalNode {
            call: &select_call,
            inputs: PlanInputList(&one_n0),
            scope: StepScope::PerFile,
        },
    );
    let prepare = PrepareService::new(KernelsService::new(CompareService::new(Off), Off), Off);
    let mut dict = ryo_symbols::intern::service::layer(&FrozenDictionary::default());
    let plan = prepare.prepare(&logical, &[], &mut dict).expect("prepare");
    (plan, n_proj, n_anti, n_diff, n_sel)
}

#[test]
fn b4_propagate_exact_allows_project_and_rejects_antijoin_difference_and_select() {
    let (plan, n_proj, n_anti, n_diff, n_sel) = build_b4_propagation_plan();
    let parent_row = ExactRowState {
        nodes: DomainId(2_usize),
        guard: NEED_EMPTY,
        extra_facts: Box::new([]),
        columns: vec![
            ExactColumn {
                depth: TreeDepth(0_u8),
                field: ExactField::Location(LocationColumn::Node),
            },
            ExactColumn {
                depth: TreeDepth(0_u8),
                field: ExactField::Other,
            },
            ExactColumn {
                depth: TreeDepth(0_u8),
                field: ExactField::Other,
            },
            ExactColumn {
                depth: TreeDepth(0_u8),
                field: ExactField::Location(LocationColumn::File),
            },
            ExactColumn {
                depth: TreeDepth(0_u8),
                field: ExactField::Location(LocationColumn::Span),
            },
        ]
        .into(),
        derivation: RowDerivation::HasDerived,
        distinct: ryo_tree::Presence::Absent,
    };

    let analyzer = ExactAnalyzer::new(
        CompareService::new(Off),
        CatalogService,
        OperatorCatalogService::new(Off),
    );
    let propagated =
        analyzer.propagate_exact_row(&plan, n_proj, DomainId(2_usize), &[Some(&parent_row)]);
    assert!(
        propagated.is_some(),
        "B4: Project must propagate exact row provenance"
    );
    assert_eq!(
        propagated.map(|row| row.derivation),
        Some(RowDerivation::Pure)
    );

    assert!(
        analyzer
            .propagate_exact_row(
                &plan,
                n_anti,
                DomainId(2_usize),
                &[Some(&parent_row), Some(&parent_row)]
            )
            .is_none(),
        "B4: Antijoin must NEVER propagate exact certificates"
    );
    assert!(
        analyzer
            .propagate_exact_row(
                &plan,
                n_diff,
                DomainId(2_usize),
                &[Some(&parent_row), Some(&parent_row)]
            )
            .is_none(),
        "B4: Difference must NEVER propagate exact certificates"
    );
    assert!(
        analyzer
            .propagate_exact_row(&plan, n_sel, DomainId(2_usize), &[Some(&parent_row)])
            .is_none(),
        "B4: filtering Select must NEVER propagate exact certificates"
    );
}

fn syntax_edge_shape() -> Shape {
    Shape::from(vec![
        ShapeColumn {
            name: col("parent"),
            kind: CellKind::Node,
        },
        ShapeColumn {
            name: col("child"),
            kind: CellKind::Node,
        },
        ShapeColumn {
            name: col("ordinal"),
            kind: CellKind::Number,
        },
        ShapeColumn {
            name: col("field"),
            kind: CellKind::Symbol,
        },
        ShapeColumn {
            name: col("file"),
            kind: CellKind::File,
        },
    ])
}

fn glob_single_expr(column: &str, lit: &str) -> PlanExpression {
    PlanExpression::Call(FunctionCall {
        function: Function::GlobAny,
        arguments: vec![
            PlanExpression::Column(ExpressionColumn {
                column: col(column),
                alias: SourceAlias::Unwritten,
            }),
            PlanExpression::Literal(PlanConstant::Text(LiteralText::from(lit.to_owned()))),
        ],
    })
}

fn build_clause_extraction_plan() -> (
    ryo_operators::PreparedProgram,
    FrozenDictionary,
    ryo_operators::PlanNodeId,
    ryo_operators::PlanNodeId,
) {
    use ryo_symbols::Intern as _;

    let cols: Vec<ColumnNumber> = (0_u32..5_u32).map(ColumnNumber::from).collect();
    let tree_in = PlanInput::Tree(TreeInput {
        relation: RelationInput::from(0_u32),
        catalog: Relation::SyntaxTree,
        slot: Count::from(0_usize),
        form: TreeForm::Elements,
        columns: &cols,
    });
    let edge_in = PlanInput::Tree(TreeInput {
        relation: RelationInput::from(1_u32),
        catalog: Relation::SyntaxChild,
        slot: Count::from(1_usize),
        form: TreeForm::Edges,
        columns: &cols,
    });
    let sel_kt = OperatorCall::Select(SelectArguments {
        sources: vec![SelectSource {
            step: StepNumber::from(0_usize),
            alias: SourceAlias::Unwritten,
        }],
        columns: SelectedColumns::All,
        condition: RowCondition::Tested(
            PlanExpression::And(ryo_operators::ExpressionPair {
                left: Box::new(glob_single_expr("kind", "function_definition")),
                right: Box::new(glob_single_expr("text", "eval")),
            })
            .into(),
        ),
        probe: ProbeMark::Unmarked,
        count: CountMark::Unmarked,
    });
    let sel_field = OperatorCall::Select(SelectArguments {
        sources: vec![SelectSource {
            step: StepNumber::from(0_usize),
            alias: SourceAlias::Unwritten,
        }],
        columns: SelectedColumns::All,
        condition: RowCondition::Tested(glob_single_expr("field", "name").into()),
        probe: ProbeMark::Unmarked,
        count: CountMark::Unmarked,
    });
    let (base_tree, base_edge) = (
        OperatorCall::Base(RelationInput::from(0_u32)),
        OperatorCall::Base(RelationInput::from(1_u32)),
    );
    let mut logical = ryo_operators::prepare::service::logical_program();
    ryo_operators::prepare::service::input(&mut logical, tree_in, b4_tree_shape());
    ryo_operators::prepare::service::input(&mut logical, edge_in, syntax_edge_shape());
    let (tree_list, edge_list) = ([tree_in], [edge_in]);
    let n_tree = ryo_operators::prepare::service::node(
        &mut logical,
        LogicalNode {
            call: &base_tree,
            inputs: PlanInputList(&tree_list),
            scope: StepScope::PerFile,
        },
    );
    let n_edge = ryo_operators::prepare::service::node(
        &mut logical,
        LogicalNode {
            call: &base_edge,
            inputs: PlanInputList(&edge_list),
            scope: StepScope::PerFile,
        },
    );
    let (from_tree, from_edge) = ([PlanInput::Node(n_tree)], [PlanInput::Node(n_edge)]);
    let n_kt = ryo_operators::prepare::service::node(
        &mut logical,
        LogicalNode {
            call: &sel_kt,
            inputs: PlanInputList(&from_tree),
            scope: StepScope::PerFile,
        },
    );
    let n_field = ryo_operators::prepare::service::node(
        &mut logical,
        LogicalNode {
            call: &sel_field,
            inputs: PlanInputList(&from_edge),
            scope: StepScope::PerFile,
        },
    );
    let prepare = PrepareService::new(KernelsService::new(CompareService::new(Off), Off), Off);
    let mut dict = ryo_symbols::intern::service::layer(&FrozenDictionary::default());
    let _absent = dict.reserve(ryo_symbols::TextBytes::from(b"".as_slice()));
    let plan = prepare.prepare(&logical, &[], &mut dict).expect("prepare");
    (
        plan,
        ryo_symbols::intern::service::freeze(dict),
        n_kt,
        n_field,
    )
}

#[test]
fn collect_rule_clauses_extracts_kind_field_and_text_clauses() {
    use rustc_hash::{FxHashMap, FxHashSet};
    use ryo_language::SourceWords;

    let (plan, frozen, n_kt, n_field) = build_clause_extraction_plan();
    let analyzer = ExactAnalyzer::new(
        CompareService::new(Off),
        CatalogService,
        OperatorCatalogService::new(Off),
    );
    let offers = FxHashMap::default();
    let ctx = super::service::ClauseCollectionInput {
        plan: &plan,
        symbols: &frozen,
        offers: &offers,
        source_words: SourceWords::Undeclared,
        kinds: &[],
        fields: &[],
    };
    let kt_clauses = analyzer.collect_rule_clauses(
        ctx,
        n_kt,
        &mut FxHashMap::default(),
        &mut FxHashSet::default(),
    );
    let kt_shapes: Vec<Vec<String>> = kt_clauses
        .shape
        .items
        .iter()
        .map(|clause| clause.0.iter().map(|word| word.0.to_string()).collect())
        .collect();
    let kt_words: Vec<Vec<String>> = kt_clauses
        .words
        .items
        .iter()
        .map(|clause| clause.0.iter().map(|word| word.0.to_string()).collect())
        .collect();
    assert_eq!(kt_shapes, vec![vec!["k:function_definition".to_owned()]]);
    assert_eq!(kt_words, vec![vec!["eval".to_owned()]]);

    let field_clauses = analyzer.collect_rule_clauses(
        ctx,
        n_field,
        &mut FxHashMap::default(),
        &mut FxHashSet::default(),
    );
    let f_shapes: Vec<Vec<String>> = field_clauses
        .shape
        .items
        .iter()
        .map(|clause| clause.0.iter().map(|word| word.0.to_string()).collect())
        .collect();
    assert_eq!(f_shapes, vec![vec!["f:name".to_owned()]]);
}

#[test]
fn collect_rule_clauses_extracts_last_segment_from_glob_and_ends_with() {
    use ryo_language::{SegmentSeparator, Spelling};
    use ryo_symbols::Intern as _;

    let mut dict = ryo_symbols::intern::service::layer(&FrozenDictionary::default());
    let _absent = dict.reserve(ryo_symbols::TextBytes::from(b"".as_slice()));
    let pat_star_dot = dict.reserve(ryo_symbols::TextBytes::from(b"*.system".as_slice()));
    let pat_star_colon = dict.reserve(ryo_symbols::TextBytes::from(b"*::unwrap".as_slice()));
    let pat_ends_dot = dict.reserve(ryo_symbols::TextBytes::from(b".popen".as_slice()));
    let pat_ends_colon = dict.reserve(ryo_symbols::TextBytes::from(b"::expect".as_slice()));
    let pat_wildcard_last = dict.reserve(ryo_symbols::TextBytes::from(b"os.*".as_slice()));
    let pat_braces = dict.reserve(ryo_symbols::TextBytes::from(b"{a.b,c}".as_slice()));
    let pat_wildcard_braces = dict.reserve(ryo_symbols::TextBytes::from(b"*{a,b}.c".as_slice()));
    let frozen = ryo_symbols::intern::service::freeze(dict);

    let dot = SegmentSeparator::DOT;
    let colon = SegmentSeparator::COLON;

    assert_eq!(
        super::service::plain_spelled_clause(&[pat_star_dot], &frozen, Spelling::LastSegment(dot))
            .map(|clause| {
                clause
                    .0
                    .iter()
                    .map(|word| word.0.to_string())
                    .collect::<Vec<_>>()
            }),
        Some(vec!["system".to_owned()])
    );
    assert_eq!(
        super::service::plain_spelled_clause(
            &[pat_star_colon],
            &frozen,
            Spelling::LastSegment(colon)
        )
        .map(|clause| {
            clause
                .0
                .iter()
                .map(|word| word.0.to_string())
                .collect::<Vec<_>>()
        }),
        Some(vec!["unwrap".to_owned()])
    );
    assert!(
        super::service::plain_spelled_clause(
            &[pat_wildcard_last],
            &frozen,
            Spelling::LastSegment(dot)
        )
        .is_none(),
        "wildcard in final segment must not produce a word clause"
    );
    assert_eq!(
        super::service::plain_spelled_clause(&[pat_braces], &frozen, Spelling::LastSegment(dot))
            .map(|clause| {
                clause
                    .0
                    .iter()
                    .map(|word| word.0.to_string())
                    .collect::<Vec<_>>()
            }),
        Some(vec!["b".to_owned(), "c".to_owned()]),
        "plain brace alternation expands to each alternative's last segment"
    );
    assert!(
        super::service::plain_spelled_clause(
            &[pat_wildcard_braces],
            &frozen,
            Spelling::LastSegment(dot)
        )
        .is_none(),
        "wildcard plus brace alternation in prefix must not produce a word clause"
    );
    assert_eq!(
        super::service::ends_with_last_segment_clause(&[pat_ends_dot], &frozen, dot).map(
            |clause| {
                clause
                    .0
                    .iter()
                    .map(|word| word.0.to_string())
                    .collect::<Vec<_>>()
            }
        ),
        Some(vec!["popen".to_owned()])
    );
    assert_eq!(
        super::service::ends_with_last_segment_clause(&[pat_ends_colon], &frozen, colon).map(
            |clause| {
                clause
                    .0
                    .iter()
                    .map(|word| word.0.to_string())
                    .collect::<Vec<_>>()
            }
        ),
        Some(vec!["expect".to_owned()])
    );
}
