//! Tests for exact-certificate derivation.
use super::interface::{
    ExactRowsServicePort as _, ExactServicePort, RelationFactsServicePort as _,
    SourceMetadataServicePort as _,
};
use super::types::{
    ExactColumn, ExactField, ExactOutputColumn, FactKeyColumn, LocationColumn, Proof,
    RowDerivation, TreeDepth,
};
use crate::scan::service_test as wiring;
use crate::screen::concepts::clauses::types::RawClause;
use crate::screen::concepts::column_mapping::interface::{
    ClassifyFieldServicePort as _, ColumnMappingServicePort,
};
use crate::screen::concepts::compile::constants::{DOMAIN_ANY, NEED_EMPTY};
use crate::screen::concepts::compile::types::{
    ClauseCollectionInput, DomainId, ExactRowState, RootCertificate, RootIndex, ScreenDomain,
    WitnessProgram,
};
use crate::screen::concepts::rule_clauses::interface::{
    RuleClausesServicePort, WordClausesServicePort as _,
};
use instrumentation::Off;
use rustc_hash::{FxHashMap, FxHashSet};
use ryo_language::connection::concepts::vocabulary::types::SegmentSeparator;
use ryo_language::connection::concepts::vocabulary::types::Spelling;
use ryo_operators::compare::types::ExpressionColumn;
use ryo_operators::compare::types::ExpressionPair;
use ryo_operators::compare::types::Function;
use ryo_operators::compare::types::FunctionCall;
use ryo_operators::compare::types::LiteralText;
use ryo_operators::compare::types::PlanConstant;
use ryo_operators::compare::types::PlanExpression;
use ryo_operators::compare::types::SourceAlias;
use ryo_operators::operands::types::CountMark;
use ryo_operators::operands::types::ProbeMark;
use ryo_operators::operands::types::RowCondition;
use ryo_operators::operands::types::SelectSource;
use ryo_operators::operands::types::SelectedColumns;
use ryo_operators::operands::types::StepInputs;
use ryo_operators::operator_catalog::types::AntijoinArguments;
use ryo_operators::operator_catalog::types::OperatorCall;
use ryo_operators::operator_catalog::types::ProjectArguments;
use ryo_operators::operator_catalog::types::SelectArguments;
use ryo_operators::operator_catalog::types::SetArguments;
use ryo_operators::prepare::concepts::logical_program::interface::LogicalProgramServicePort as _;
use ryo_operators::prepare::interface::PrepareServicePort as _;
use ryo_operators::prepare::types::LogicalNode;
use ryo_operators::prepare::types::LogicalProgram;
use ryo_operators::prepare::types::PlanInput;
use ryo_operators::prepare::types::PlanInputList;
use ryo_operators::prepare::types::PreparedProgram;
use ryo_operators::prepare::types::StepScope;
use ryo_operators::prepare::types::TreeForm;
use ryo_operators::prepare::types::TreeInput;
use ryo_operators::steps::types::PlanNodeId;
use ryo_operators::steps::types::RelationInput;
use ryo_operators::steps::types::StepNumber;
use ryo_relations::catalog::types::Relation;
use ryo_symbols::intern::interface::InternServicePort as _;
use ryo_symbols::lookup::types::{FrozenDictionary, TextBytes};
use ryo_table::table::schema::{ColumnNumber, Shape};
use ryo_table::table::types::{CellKind, ColumnName, Count, ShapeColumn};
use ryo_tree::tree_read::types::KindBits;
use ryo_tree::tree_read::types::Presence;

/// Bind the test catalogs for exact-analysis cases.
fn exact_service() -> impl ExactServicePort + ColumnMappingServicePort + RuleClausesServicePort {
    super::factory::new(
        wiring::relations(Off),
        crate::scan::service_test::test_catalog(),
        Off,
    )
}

#[test]
fn field_from_kind_maps_location_columns_and_rejects_scalars() {
    let analyzer = exact_service();
    assert_eq!(
        analyzer.field_from_kind(CellKind::File),
        ExactField::Location(LocationColumn::File),
        "File kind maps to LocationColumn::File"
    );
    assert_eq!(
        analyzer.field_from_kind(CellKind::Node),
        ExactField::Location(LocationColumn::Node),
        "Node kind maps to LocationColumn::Node"
    );
    assert_eq!(
        analyzer.field_from_kind(CellKind::Span),
        ExactField::Location(LocationColumn::Span),
        "Span kind maps to LocationColumn::Span"
    );
    assert_eq!(
        analyzer.field_from_kind(CellKind::Symbol),
        ExactField::Other,
        "Symbol kind is not a location column"
    );
}

#[test]
fn build_certificate_requires_non_any_domain_pure_row_and_file_and_span() {
    check(&super::factory::new(
        wiring::relations(Off),
        crate::scan::service_test::test_catalog(),
        Off,
    ));
}

fn check(analyzer: &impl ExactServicePort) {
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
        distinct: Presence::Absent,
    };
    assert!(
        matches!(
            analyzer.build_certificate(&program, RootIndex(0_usize), &uncertified_any),
            Proof::Unproven
        ),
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
        distinct: Presence::Absent,
    };
    let expected = Proof::Proven(RootCertificate {
        root: RootIndex(0_usize),
        nodes: kind_dom,
        guard: NEED_EMPTY,
        facts: Box::new([]),
        columns: vec![
            ExactOutputColumn::Location(LocationColumn::File),
            ExactOutputColumn::Location(LocationColumn::Node),
            ExactOutputColumn::Location(LocationColumn::Span),
        ]
        .into_boxed_slice(),
        location_columns: Some(
            vec![
                LocationColumn::File,
                LocationColumn::Node,
                LocationColumn::Span,
            ]
            .into_boxed_slice(),
        ),
        distinct: Presence::Absent,
    });
    assert_eq!(
        analyzer.build_certificate(&program, RootIndex(0_usize), &certified),
        expected,
        "pure depth-zero File/Node/Span row over a constrained domain must preserve root, guard and projection order"
    );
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
    PreparedProgram,
    PlanNodeId,
    PlanNodeId,
    PlanNodeId,
    PlanNodeId,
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
    let graph = ryo_operators::prepare::concepts::logical_program::factory::new(Off);
    let mut logical = LogicalProgram::default();
    graph.input(&mut logical, tree_in, b4_tree_shape());
    let base_in = [tree_in];
    let n0 = graph.node(
        &mut logical,
        LogicalNode {
            call: &base_call,
            inputs: PlanInputList(&base_in),
            scope: StepScope::PerFile,
        },
    );
    let one_n0 = [PlanInput::Node(n0)];
    let two_n0 = [PlanInput::Node(n0), PlanInput::Node(n0)];
    let n_proj = graph.node(
        &mut logical,
        LogicalNode {
            call: &project_call,
            inputs: PlanInputList(&one_n0),
            scope: StepScope::PerFile,
        },
    );
    let n_anti = graph.node(
        &mut logical,
        LogicalNode {
            call: &antijoin_call,
            inputs: PlanInputList(&two_n0),
            scope: StepScope::PerFile,
        },
    );
    let n_diff = graph.node(
        &mut logical,
        LogicalNode {
            call: &diff_call,
            inputs: PlanInputList(&two_n0),
            scope: StepScope::PerFile,
        },
    );
    let n_sel = graph.node(
        &mut logical,
        LogicalNode {
            call: &select_call,
            inputs: PlanInputList(&one_n0),
            scope: StepScope::PerFile,
        },
    );
    let prepare = crate::scan::service_test::test_prepare();
    let mut dict = wiring::dictionaries(Off).layer(&FrozenDictionary::default());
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
        distinct: Presence::Absent,
    };

    let analyzer = exact_service();
    let propagated = analyzer.propagate_exact_row(&plan, n_proj, DomainId(2_usize), &[&parent_row]);
    assert!(
        matches!(propagated, Proof::Proven(_)),
        "B4: Project must propagate exact row provenance"
    );
    assert_eq!(
        Option::<ExactRowState>::from(propagated).map(|row| row.derivation),
        Some(RowDerivation::Pure)
    );

    assert!(
        matches!(
            analyzer.propagate_exact_row(
                &plan,
                n_anti,
                DomainId(2_usize),
                &[&parent_row, &parent_row]
            ),
            Proof::Unproven
        ),
        "B4: Antijoin must NEVER propagate exact certificates"
    );
    assert!(
        matches!(
            analyzer.propagate_exact_row(
                &plan,
                n_diff,
                DomainId(2_usize),
                &[&parent_row, &parent_row]
            ),
            Proof::Unproven
        ),
        "B4: Difference must NEVER propagate exact certificates"
    );
    assert!(
        matches!(
            analyzer.propagate_exact_row(&plan, n_sel, DomainId(2_usize), &[&parent_row]),
            Proof::Unproven
        ),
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

fn build_clause_extraction_plan() -> (PreparedProgram, FrozenDictionary, PlanNodeId, PlanNodeId) {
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
            PlanExpression::And(ExpressionPair {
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
    let mut logical = LogicalProgram::default();
    ryo_operators::prepare::concepts::logical_program::factory::new(Off).input(
        &mut logical,
        tree_in,
        b4_tree_shape(),
    );
    ryo_operators::prepare::concepts::logical_program::factory::new(Off).input(
        &mut logical,
        edge_in,
        syntax_edge_shape(),
    );
    let (tree_list, edge_list) = ([tree_in], [edge_in]);
    let n_tree = ryo_operators::prepare::concepts::logical_program::factory::new(Off).node(
        &mut logical,
        LogicalNode {
            call: &base_tree,
            inputs: PlanInputList(&tree_list),
            scope: StepScope::PerFile,
        },
    );
    let n_edge = ryo_operators::prepare::concepts::logical_program::factory::new(Off).node(
        &mut logical,
        LogicalNode {
            call: &base_edge,
            inputs: PlanInputList(&edge_list),
            scope: StepScope::PerFile,
        },
    );
    let (from_tree, from_edge) = ([PlanInput::Node(n_tree)], [PlanInput::Node(n_edge)]);
    let n_kt = ryo_operators::prepare::concepts::logical_program::factory::new(Off).node(
        &mut logical,
        LogicalNode {
            call: &sel_kt,
            inputs: PlanInputList(&from_tree),
            scope: StepScope::PerFile,
        },
    );
    let n_field = ryo_operators::prepare::concepts::logical_program::factory::new(Off).node(
        &mut logical,
        LogicalNode {
            call: &sel_field,
            inputs: PlanInputList(&from_edge),
            scope: StepScope::PerFile,
        },
    );
    let prepare = crate::scan::service_test::test_prepare();
    let dict_service = wiring::dictionaries(Off);
    let mut dict = dict_service.layer(&FrozenDictionary::default());
    let _absent = dict_service.reserve(&mut dict, TextBytes::from(b"".as_slice()));
    let plan = prepare.prepare(&logical, &[], &mut dict).expect("prepare");
    (plan, dict_service.freeze(dict), n_kt, n_field)
}

#[test]
fn collect_rule_clauses_extracts_kind_field_and_text_clauses() {
    let (plan, frozen, n_kt, n_field) = build_clause_extraction_plan();
    let analyzer = exact_service();
    let offers = FxHashMap::default();
    let ctx = ClauseCollectionInput {
        plan: &plan,
        symbols: &frozen,
        offers: &offers,
        word_columns: &[],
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
    let analyzer = exact_service();
    let dict_service = wiring::dictionaries(Off);
    let mut dict = dict_service.layer(&FrozenDictionary::default());
    let _absent = dict_service.reserve(&mut dict, TextBytes::from(b"".as_slice()));
    let pat_star_dot = dict_service.reserve(&mut dict, TextBytes::from(b"*.system".as_slice()));
    let pat_star_colon = dict_service.reserve(&mut dict, TextBytes::from(b"*::unwrap".as_slice()));
    let pat_ends_dot = dict_service.reserve(&mut dict, TextBytes::from(b".popen".as_slice()));
    let pat_ends_colon = dict_service.reserve(&mut dict, TextBytes::from(b"::expect".as_slice()));
    let pat_wildcard_last = dict_service.reserve(&mut dict, TextBytes::from(b"os.*".as_slice()));
    let pat_braces = dict_service.reserve(&mut dict, TextBytes::from(b"{a.b,c}".as_slice()));
    let frozen = dict_service.freeze(dict);

    let dot = SegmentSeparator::DOT;
    let colon = SegmentSeparator::COLON;

    assert_eq!(
        Option::<RawClause>::from(analyzer.plain_spelled_clause(
            &frozen,
            &[pat_star_dot],
            Spelling::LastSegment(dot)
        ))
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
        Option::<RawClause>::from(analyzer.plain_spelled_clause(
            &frozen,
            &[pat_star_colon],
            Spelling::LastSegment(colon)
        ))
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
        Option::<RawClause>::from(analyzer.plain_spelled_clause(
            &frozen,
            &[pat_wildcard_last],
            Spelling::LastSegment(dot)
        ))
        .is_none(),
        "wildcard in final segment must not produce a word clause"
    );
    assert!(
        Option::<RawClause>::from(analyzer.plain_spelled_clause(
            &frozen,
            &[pat_braces],
            Spelling::LastSegment(dot)
        ))
        .is_none(),
        "brace alternation in prefix must not produce a word clause"
    );
    assert_eq!(
        Option::<RawClause>::from(analyzer.ends_with_last_segment_clause(
            &frozen,
            &[pat_ends_dot],
            dot
        ))
        .map(|clause| {
            clause
                .0
                .iter()
                .map(|word| word.0.to_string())
                .collect::<Vec<_>>()
        }),
        Some(vec!["popen".to_owned()])
    );
    assert_eq!(
        Option::<RawClause>::from(analyzer.ends_with_last_segment_clause(
            &frozen,
            &[pat_ends_colon],
            colon
        ))
        .map(|clause| {
            clause
                .0
                .iter()
                .map(|word| word.0.to_string())
                .collect::<Vec<_>>()
        }),
        Some(vec!["expect".to_owned()])
    );
}

#[test]
fn fact_key_resolves_physical_column_only_for_indexed_relations() {
    let analyzer = exact_service();
    let key = |relation| analyzer.key_column_for(relation, analyzer.fact_form(relation));
    assert_eq!(
        key(Relation::CallArgument),
        FactKeyColumn::Indexed(ColumnNumber::from(2_u32))
    );
    assert_eq!(
        key(Relation::FilesystemExecutable),
        FactKeyColumn::Unindexed
    );
    assert_eq!(key(Relation::SyntaxTree), FactKeyColumn::Unindexed);
}

mod relations;

mod metadata;

mod fields;

mod ordinals;

mod columns;

mod words;

mod requirements;

fn projection_row(fields: &[ExactField]) -> ExactRowState {
    ExactRowState {
        nodes: super::super::compile::constants::DOMAIN_EMPTY,
        guard: NEED_EMPTY,
        extra_facts: Box::new([]),
        columns: fields
            .iter()
            .map(|field| ExactColumn {
                depth: TreeDepth(0_u8),
                field: field.clone(),
            })
            .collect(),
        derivation: if fields.contains(&ExactField::Other) {
            RowDerivation::HasDerived
        } else {
            RowDerivation::Pure
        },
        distinct: Presence::Absent,
    }
}

mod projections;

mod rows;

mod bindings;
