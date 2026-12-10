//! Tests for witness algebra compilation, arrangement, compaction, and B3 provenance.

use super::service::{WitnessCompiler, add_domain_inst, add_need_inst};
use super::types::{
    CompileInput, CompileState, CompileTarget, ConjunctionKind, DOMAIN_ANY, DOMAIN_EMPTY, DomainId,
    ExactEligibility, FactAvailability, FactSlot, NEED_ANY, NEED_EMPTY, NeedId, ReachMode,
    ScreenDomain, ScreenNeed, StepDirection, WitnessFact, WitnessProgram,
};
use crate::screen::concepts::cost::service::default_family_cost;
use crate::screen::concepts::cost::types::WitnessFamily;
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
use ryo_relations::{Catalog as _, CatalogService, DescriptionService, Relation};
use ryo_symbols::{FrozenDictionary, Intern as _, TextBytes};
use ryo_table::{CellKind, ColumnName, ColumnNumber, Count, Shape, ShapeColumn};
use ryo_tree::{KindBits, Presence};

#[test]
fn witness_builder_simplifies_identity_and_empty_combinators() {
    let mut program = WitnessProgram::empty();
    let kind_dom = add_domain_inst(&mut program, ScreenDomain::Kind(KindBits::from(2_u16)));
    assert_eq!(
        add_domain_inst(
            &mut program,
            ScreenDomain::Both {
                left: DOMAIN_ANY,
                right: kind_dom,
            },
        ),
        kind_dom,
        "Both(ANY, d) must simplify to d"
    );
    assert_eq!(
        add_domain_inst(
            &mut program,
            ScreenDomain::Both {
                left: DOMAIN_EMPTY,
                right: kind_dom,
            },
        ),
        DOMAIN_EMPTY,
        "Both(EMPTY, d) must simplify to EMPTY"
    );
    let some_kind = add_need_inst(&mut program, ScreenNeed::Some(kind_dom));
    assert_eq!(
        add_need_inst(
            &mut program,
            ScreenNeed::Either {
                left: NEED_ANY,
                right: some_kind,
            },
        ),
        NEED_ANY,
        "Either(ANY, n) must simplify to ANY"
    );
    assert_eq!(
        add_need_inst(
            &mut program,
            ScreenNeed::Both {
                left: NEED_EMPTY,
                right: some_kind,
            },
        ),
        NEED_EMPTY,
        "Both(EMPTY, n) must simplify to EMPTY"
    );
}

#[test]
fn arrange_by_orders_cheaper_branch_first_and_compacts_unreachable() {
    let mut program = WitnessProgram::empty();
    if let Some(&rel) = CatalogService.all().first() {
        program.facts.push(WitnessFact {
            relation: rel,
            family: WitnessFamily::Fact,
            key_column: None,
            available: FactAvailability::Available,
            absent: Presence::Present,
            exact: ExactEligibility::Ineligible,
        });
    }
    let state = &mut program;
    let fact_dom = DomainId(state.domains.len());
    state.domains.push(ScreenDomain::Fact {
        slot: FactSlot(0_usize),
        filter: None,
    });
    let kind_dom = DomainId(state.domains.len());
    state
        .domains
        .push(ScreenDomain::Kind(KindBits::from(3_u16)));
    state.domains.push(ScreenDomain::HasParent);

    let expensive_need = NeedId(state.needs.len());
    state.needs.push(ScreenNeed::Some(fact_dom));
    let cheap_need = NeedId(state.needs.len());
    state.needs.push(ScreenNeed::Some(kind_dom));
    let both_need = NeedId(state.needs.len());
    state.needs.push(ScreenNeed::Both {
        left: expensive_need,
        right: cheap_need,
    });
    state.roots.push(both_need);

    program.arrange_by(default_family_cost);
    let root_id = program.roots.first().copied().unwrap_or(NeedId(0_usize));
    let ordered = matches!(
        program.needs.get(root_id.0),
        Some(ScreenNeed::Both { left, right })
            if matches!(
                program.needs.get(left.0),
                Some(ScreenNeed::Some(dom))
                    if matches!(program.domains.get(dom.0), Some(ScreenDomain::Kind(_)))
            ) && matches!(
                program.needs.get(right.0),
                Some(ScreenNeed::Some(dom))
                    if matches!(program.domains.get(dom.0), Some(ScreenDomain::Fact { .. }))
            )
    );
    assert!(
        ordered,
        "cheaper Kind check must be scheduled before Fact check"
    );
    assert!(
        !program.domains.contains(&ScreenDomain::HasParent),
        "unreachable domains must be compacted away"
    );
}

#[test]
fn arrange_by_groups_associative_chains_and_compiles_lazy_edges() {
    let mut program = WitnessProgram::empty();
    let state = &mut program;
    let kind_a = DomainId(state.domains.len());
    state
        .domains
        .push(ScreenDomain::Kind(KindBits::from(1_u16)));
    let kind_b = DomainId(state.domains.len());
    state
        .domains
        .push(ScreenDomain::Kind(KindBits::from(2_u16)));
    let children_b = DomainId(state.domains.len());
    state.domains.push(ScreenDomain::Children(kind_b));
    let both_dom = DomainId(state.domains.len());
    state.domains.push(ScreenDomain::Both {
        left: kind_a,
        right: children_b,
    });
    let need_a = NeedId(state.needs.len());
    state.needs.push(ScreenNeed::Some(kind_a));
    let need_b = NeedId(state.needs.len());
    state.needs.push(ScreenNeed::Some(kind_b));
    let need_c = NeedId(state.needs.len());
    state.needs.push(ScreenNeed::Some(both_dom));
    let pair_ab = NeedId(state.needs.len());
    state.needs.push(ScreenNeed::Both {
        left: need_a,
        right: need_b,
    });
    let triple = NeedId(state.needs.len());
    state.needs.push(ScreenNeed::Both {
        left: pair_ab,
        right: need_c,
    });
    state.roots.push(triple);

    program.arrange_by(default_family_cost);
    let root_id = program.roots.first().copied().unwrap_or(NeedId(0_usize));
    assert!(
        matches!(
            program.needs.get(root_id.0),
            Some(ScreenNeed::Terms {
                kind: ConjunctionKind::All,
                terms
            }) if terms.len() == 3_usize
        ),
        "three-term single-use Both chain must fold into Need::Terms"
    );
    let has_lazy_edge =
        program.edges.iter().flatten().any(|edge| {
            edge.direction == StepDirection::ToParent && edge.reach == ReachMode::Direct
        });
    assert!(
        has_lazy_edge,
        "Both(Kind, Children(Kind)) must compile a lazy parent edge"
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
        kinds: FxHashMap::default(),
        fields: FxHashMap::default(),
    };
    let compiler = WitnessCompiler::new(
        CompareService::new(Off),
        CatalogService,
        DescriptionService,
        ryo_operators::OperatorCatalogService::new(Off),
    );
    let mut state = CompileState::with_scope(super::types::ScopeTag(1_u64));
    let input = CompileInput {
        loaded: &programs,
        plan: &plan,
        target: &target,
    };

    let w_reordered = compiler.compile_node(&mut state, input, n_reordered);
    assert!(
        matches!(
            state.program.domains.get(w_reordered.domain.0),
            Some(ScreenDomain::Text(pat)) if pat.0.as_ref() == "target_fn"
        ),
        "B3: reordered output putting File at index 2 must still read input col 2 as source text"
    );
    assert!(
        !state
            .program
            .needs
            .iter()
            .any(|need| matches!(need, ScreenNeed::PathMatches { .. })),
        "B3: must not misclassify input text column as PathMatches due to output shape"
    );

    let w_derived = compiler.compile_node(&mut state, input, n_derived);
    assert_eq!(
        w_derived.domain, DOMAIN_ANY,
        "B3: derived lower(text) glob must NEVER attach ScreenDomain::Text or TextMatching"
    );
    assert!(
        w_derived.exact.is_none(),
        "B3/B4: derived glob is uncaptured and must invalidate exact provenance"
    );
}

fn build_executable_plan() -> (
    ryo_programs::Programs,
    PreparedProgram,
    ryo_operators::PlanNodeId,
) {
    let shape = Shape::from(vec![
        ShapeColumn {
            name: col("path"),
            kind: CellKind::File,
        },
        ShapeColumn {
            name: col("executable"),
            kind: CellKind::Flag,
        },
    ]);
    let rel_in = PlanInput::Catalog {
        input: RelationInput::from(0_u32),
        relation: Relation::FilesystemExecutable,
        slot: CatalogService.number_of(Relation::FilesystemExecutable),
    };
    let base_call = OperatorCall::Base(RelationInput::from(0_u32));
    let filter_call = select_op(
        0,
        SelectedColumns::Items(
            vec![SelectItem {
                name: col("file"),
                value: PlanExpression::Column(ExpressionColumn {
                    column: col("path"),
                    alias: SourceAlias::Unwritten,
                }),
            }]
            .into(),
        ),
        RowCondition::Tested(glob_expr("executable", "true").into()),
    );
    let mut logical = ryo_operators::prepare::service::logical_program();
    ryo_operators::prepare::service::input(&mut logical, rel_in, shape);
    let base_in = [rel_in];
    let n0 = ryo_operators::prepare::service::node(
        &mut logical,
        LogicalNode {
            call: &base_call,
            inputs: PlanInputList(&base_in),
            scope: StepScope::PerFile,
        },
    );
    let from_n0 = [PlanInput::Node(n0)];
    let n1 = ryo_operators::prepare::service::node(
        &mut logical,
        LogicalNode {
            call: &filter_call,
            inputs: PlanInputList(&from_n0),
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
    (programs, plan, n1)
}

#[test]
fn filesystem_executable_stays_available_and_never_attaches_symbol_pattern_to_flag_column() {
    let (programs, plan, n1) = build_executable_plan();

    let mut offers = FxHashMap::default();
    let _old = offers.insert(
        Relation::FilesystemExecutable,
        super::types::TargetOffer {
            available: FactAvailability::Unavailable,
            expands: ryo_relations::Expansions::Excluded,
            absent: Presence::Absent,
        },
    );
    let target = CompileTarget {
        offers,
        kinds: FxHashMap::default(),
        fields: FxHashMap::default(),
    };
    let compiler = WitnessCompiler::new(
        CompareService::new(Off),
        CatalogService,
        DescriptionService,
        ryo_operators::OperatorCatalogService::new(Off),
    );
    let mut state = CompileState::with_scope(super::types::ScopeTag(2_u64));
    let input = CompileInput {
        loaded: &programs,
        plan: &plan,
        target: &target,
    };

    let witness = compiler.compile_node(&mut state, input, n1);
    assert_ne!(
        witness.need, NEED_EMPTY,
        "engine-supplied filesystem.executable must never compile to NEED_EMPTY"
    );
    assert!(
        !state
            .program
            .needs
            .iter()
            .any(|need| matches!(need, ScreenNeed::FactColumnMatches { .. })),
        "Flag column filter must never attach FactColumnMatches (which probes symbol TextIds)"
    );
    assert!(
        !state
            .program
            .domains
            .iter()
            .any(|dom| matches!(dom, ScreenDomain::FactMatching { .. })),
        "Flag column filter must never attach FactMatching (which probes symbol TextIds)"
    );
}

struct LiteralDomainPlan {
    programs: ryo_programs::Programs,
    plan: PreparedProgram,
    n_known_kinds: ryo_operators::PlanNodeId,
    n_absent_kind: ryo_operators::PlanNodeId,
    n_multi_text: ryo_operators::PlanNodeId,
    n_field: ryo_operators::PlanNodeId,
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

fn glob_many_expr(column: &str, lits: &[&str]) -> PlanExpression {
    let pattern = PlanExpression::List(
        lits.iter()
            .map(|&lit| {
                PlanExpression::Literal(PlanConstant::Text(LiteralText::from(lit.to_owned())))
            })
            .collect(),
    );
    PlanExpression::Call(FunctionCall {
        function: Function::GlobAny,
        arguments: vec![
            PlanExpression::Column(ExpressionColumn {
                column: col(column),
                alias: SourceAlias::Unwritten,
            }),
            pattern,
        ],
    })
}

fn add_per_file_node<'a>(
    logical: &mut ryo_operators::LogicalProgram<'a>,
    call: &'a OperatorCall,
    inputs: &'a [PlanInput<'a>],
) -> ryo_operators::PlanNodeId {
    ryo_operators::prepare::service::node(
        logical,
        LogicalNode {
            call,
            inputs: PlanInputList(inputs),
            scope: StepScope::PerFile,
        },
    )
}

fn build_literal_domain_plan() -> LiteralDomainPlan {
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
    let (base_tree, base_edge) = (
        OperatorCall::Base(RelationInput::from(0_u32)),
        OperatorCall::Base(RelationInput::from(1_u32)),
    );
    let sel_known = select_op(
        0,
        SelectedColumns::All,
        RowCondition::Tested(glob_many_expr("kind", &["fn_def", "class_def"]).into()),
    );
    let sel_absent = select_op(
        0,
        SelectedColumns::All,
        RowCondition::Tested(glob_many_expr("kind", &["never_exists_in_vocab"]).into()),
    );
    let sel_text = select_op(
        0,
        SelectedColumns::All,
        RowCondition::Tested(glob_many_expr("text", &["alpha", "beta"]).into()),
    );
    let sel_field = select_op(
        0,
        SelectedColumns::All,
        RowCondition::Tested(glob_many_expr("field", &["name"]).into()),
    );

    let mut logical = ryo_operators::prepare::service::logical_program();
    ryo_operators::prepare::service::input(&mut logical, tree_in, syntax_tree_shape());
    ryo_operators::prepare::service::input(&mut logical, edge_in, syntax_edge_shape());
    let (base_tree_in, base_edge_in) = ([tree_in], [edge_in]);
    let (n_tree, n_edge) = (
        add_per_file_node(&mut logical, &base_tree, &base_tree_in),
        add_per_file_node(&mut logical, &base_edge, &base_edge_in),
    );
    let (from_tree, from_edge) = ([PlanInput::Node(n_tree)], [PlanInput::Node(n_edge)]);
    let n_known_kinds = add_per_file_node(&mut logical, &sel_known, &from_tree);
    let n_absent_kind = add_per_file_node(&mut logical, &sel_absent, &from_tree);
    let n_multi_text = add_per_file_node(&mut logical, &sel_text, &from_tree);
    let n_field = add_per_file_node(&mut logical, &sel_field, &from_edge);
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
    LiteralDomainPlan {
        programs,
        plan,
        n_known_kinds,
        n_absent_kind,
        n_multi_text,
        n_field,
    }
}

#[test]
fn compile_node_emits_kind_field_and_multi_literal_text_domains() {
    use crate::screen::concepts::patterns::types::PatternText;
    use ryo_tree::FieldCode;

    let built = build_literal_domain_plan();
    let mut kinds = FxHashMap::default();
    let _k1 = kinds.insert(PatternText(Box::from("fn_def")), KindBits::from(1_u16));
    let _k2 = kinds.insert(PatternText(Box::from("class_def")), KindBits::from(2_u16));
    let mut fields = FxHashMap::default();
    let _f1 = fields.insert(PatternText(Box::from("name")), FieldCode::from(3_u16));
    let target = CompileTarget {
        offers: FxHashMap::default(),
        kinds,
        fields,
    };
    let compiler = WitnessCompiler::new(
        CompareService::new(Off),
        CatalogService,
        DescriptionService,
        ryo_operators::OperatorCatalogService::new(Off),
    );
    let mut state = CompileState::with_scope(super::types::ScopeTag(3_u64));
    let input = CompileInput {
        loaded: &built.programs,
        plan: &built.plan,
        target: &target,
    };

    let w_kinds = compiler.compile_node(&mut state, input, built.n_known_kinds);
    assert_ne!(w_kinds.domain, DOMAIN_ANY);
    assert_ne!(w_kinds.domain, DOMAIN_EMPTY);
    assert!(
        state
            .program
            .domains
            .contains(&ScreenDomain::Kind(KindBits::from(1_u16)))
            && state
                .program
                .domains
                .contains(&ScreenDomain::Kind(KindBits::from(2_u16))),
        "multi-literal kind predicate must emit ScreenDomain::Kind for each vocabulary kind"
    );

    let w_absent = compiler.compile_node(&mut state, input, built.n_absent_kind);
    assert_eq!(w_absent.domain, DOMAIN_EMPTY);
    assert_eq!(w_absent.need, NEED_EMPTY);

    let w_field = compiler.compile_node(&mut state, input, built.n_field);
    assert_ne!(w_field.domain, DOMAIN_ANY);
    assert!(
        state
            .program
            .domains
            .contains(&ScreenDomain::Field(FieldCode::from(3_u16))),
        "field predicate must emit ScreenDomain::Field"
    );

    let w_text = compiler.compile_node(&mut state, input, built.n_multi_text);
    assert_ne!(w_text.domain, DOMAIN_ANY);
    assert!(
        state
            .program
            .domains
            .contains(&ScreenDomain::Text(PatternText(Box::from("alpha"))))
            && state
                .program
                .domains
                .contains(&ScreenDomain::Text(PatternText(Box::from("beta")))),
        "multi-literal text predicate must emit ScreenDomain::Text disjunction for LiteralPositions"
    );
}

struct JoinAndScalarPlan {
    programs: ryo_programs::Programs,
    plan: PreparedProgram,
    n_join: ryo_operators::PlanNodeId,
    n_lines_gte: ryo_operators::PlanNodeId,
    n_exec_true: ryo_operators::PlanNodeId,
}

fn join_and_scalar_operators() -> (OperatorCall, OperatorCall, OperatorCall) {
    use ryo_operators::{AliasName, Comparator, PlanNumber, RowComparison, WholeNumber};
    let join_eq_id = OperatorCall::Select(SelectArguments {
        sources: vec![
            SelectSource {
                step: StepNumber::from(0_usize),
                alias: SourceAlias::Written(AliasName::from("l".to_owned())),
            },
            SelectSource {
                step: StepNumber::from(1_usize),
                alias: SourceAlias::Written(AliasName::from("r".to_owned())),
            },
        ],
        columns: SelectedColumns::Items(ryo_operators::SharedItems::from(vec![SelectItem {
            name: col("id"),
            value: PlanExpression::Column(ExpressionColumn {
                column: col("id"),
                alias: SourceAlias::Written(AliasName::from("l".to_owned())),
            }),
        }])),
        condition: RowCondition::Tested(
            PlanExpression::Compare(RowComparison {
                comparator: Comparator::Equal,
                left: Box::new(PlanExpression::Column(ExpressionColumn {
                    column: col("id"),
                    alias: SourceAlias::Written(AliasName::from("l".to_owned())),
                })),
                right: Box::new(PlanExpression::Column(ExpressionColumn {
                    column: col("id"),
                    alias: SourceAlias::Written(AliasName::from("r".to_owned())),
                })),
            })
            .into(),
        ),
        probe: ProbeMark::Unmarked,
        count: CountMark::Unmarked,
    });
    let sel_lines_gte = select_op(
        0,
        SelectedColumns::All,
        RowCondition::Tested(
            PlanExpression::Compare(RowComparison {
                comparator: Comparator::GreaterOrEqual,
                left: Box::new(PlanExpression::Column(ExpressionColumn {
                    column: col("lines"),
                    alias: SourceAlias::Unwritten,
                })),
                right: Box::new(PlanExpression::Number(PlanNumber::Whole(
                    WholeNumber::from(100_i64),
                ))),
            })
            .into(),
        ),
    );
    let sel_exec_true = select_op(
        0,
        SelectedColumns::All,
        RowCondition::Tested(
            PlanExpression::Compare(RowComparison {
                comparator: Comparator::Equal,
                left: Box::new(PlanExpression::Column(ExpressionColumn {
                    column: col("executable"),
                    alias: SourceAlias::Unwritten,
                })),
                right: Box::new(PlanExpression::Literal(PlanConstant::Text(
                    LiteralText::from("true".to_owned()),
                ))),
            })
            .into(),
        ),
    );
    (join_eq_id, sel_lines_gte, sel_exec_true)
}

fn build_join_and_scalar_plan() -> JoinAndScalarPlan {
    let cols: Vec<ColumnNumber> = (0_u32..5_u32).map(ColumnNumber::from).collect();
    let tree_in = PlanInput::Tree(TreeInput {
        relation: RelationInput::from(0_u32),
        catalog: Relation::SyntaxTree,
        slot: Count::from(0_usize),
        form: TreeForm::Elements,
        columns: &cols,
    });
    let line_count_in = PlanInput::Catalog {
        input: RelationInput::from(1_u32),
        relation: Relation::FilesystemLineCount,
        slot: Count::from(1_usize),
    };
    let exec_in = PlanInput::Catalog {
        input: RelationInput::from(2_u32),
        relation: Relation::FilesystemExecutable,
        slot: Count::from(2_usize),
    };
    let line_count_shape = Shape::from(vec![
        ShapeColumn {
            name: col("path"),
            kind: CellKind::File,
        },
        ShapeColumn {
            name: col("lines"),
            kind: CellKind::Number,
        },
    ]);
    let exec_shape = Shape::from(vec![
        ShapeColumn {
            name: col("path"),
            kind: CellKind::File,
        },
        ShapeColumn {
            name: col("executable"),
            kind: CellKind::Flag,
        },
    ]);
    let (base_tree, base_lines, base_exec) = (
        OperatorCall::Base(RelationInput::from(0_u32)),
        OperatorCall::Base(RelationInput::from(1_u32)),
        OperatorCall::Base(RelationInput::from(2_u32)),
    );
    let sel_kind = select_op(
        0,
        SelectedColumns::All,
        RowCondition::Tested(glob_many_expr("kind", &["fn_def"]).into()),
    );
    let sel_text = select_op(
        0,
        SelectedColumns::All,
        RowCondition::Tested(glob_many_expr("text", &["target"]).into()),
    );
    let (join_eq_id, sel_lines_gte, sel_exec_true) = join_and_scalar_operators();
    let mut logical = ryo_operators::prepare::service::logical_program();
    ryo_operators::prepare::service::input(&mut logical, tree_in, syntax_tree_shape());
    ryo_operators::prepare::service::input(&mut logical, line_count_in, line_count_shape);
    ryo_operators::prepare::service::input(&mut logical, exec_in, exec_shape);
    let (tree_inputs, lines_inputs, exec_inputs) = ([tree_in], [line_count_in], [exec_in]);
    let n_tree = add_per_file_node(&mut logical, &base_tree, &tree_inputs);
    let n_lines = add_per_file_node(&mut logical, &base_lines, &lines_inputs);
    let n_exec = add_per_file_node(&mut logical, &base_exec, &exec_inputs);
    let (from_tree, from_lines, from_exec) = (
        [PlanInput::Node(n_tree)],
        [PlanInput::Node(n_lines)],
        [PlanInput::Node(n_exec)],
    );
    let n_kind = add_per_file_node(&mut logical, &sel_kind, &from_tree);
    let n_text = add_per_file_node(&mut logical, &sel_text, &from_tree);
    let join_inputs = [PlanInput::Node(n_kind), PlanInput::Node(n_text)];
    let n_join = add_per_file_node(&mut logical, &join_eq_id, &join_inputs);
    let n_lines_gte = add_per_file_node(&mut logical, &sel_lines_gte, &from_lines);
    let n_exec_true = add_per_file_node(&mut logical, &sel_exec_true, &from_exec);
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
    JoinAndScalarPlan {
        programs,
        plan,
        n_join,
        n_lines_gte,
        n_exec_true,
    }
}

#[test]
fn select_join_on_node_ids_intersects_domains_and_fact_scalar_filters_emit_typed_needs() {
    use super::types::{FactScalarTest, FlagTarget};
    use crate::screen::concepts::patterns::types::PatternText;
    use ryo_operators::Comparator;

    let fixture = build_join_and_scalar_plan();
    let mut kinds = FxHashMap::default();
    let _k = kinds.insert(PatternText(Box::from("fn_def")), KindBits::from(1_u16));
    let target = CompileTarget {
        offers: FxHashMap::default(),
        kinds,
        fields: FxHashMap::default(),
    };
    let compiler = WitnessCompiler::new(
        CompareService::new(Off),
        CatalogService,
        DescriptionService,
        ryo_operators::OperatorCatalogService::new(Off),
    );
    let mut state = CompileState::with_scope(super::types::ScopeTag(7_u64));
    let input = CompileInput {
        loaded: &fixture.programs,
        plan: &fixture.plan,
        target: &target,
    };

    let w_join = compiler.compile_node(&mut state, input, fixture.n_join);
    assert!(
        matches!(
            state.program.domains.get(w_join.domain.0),
            Some(ScreenDomain::Both { .. })
        ),
        "2-source Select joining l.id = r.id must intersect input domains with ScreenDomain::Both, got {:?}",
        state.program.domains.get(w_join.domain.0)
    );

    let _w_lines = compiler.compile_node(&mut state, input, fixture.n_lines_gte);
    assert!(
        state.program.needs.iter().any(|need| matches!(
            need,
            ScreenNeed::FactColumnScalar {
                column,
                test: FactScalarTest::Number {
                    comparator: Comparator::GreaterOrEqual,
                    value,
                },
                ..
            } if *column == ColumnNumber::from(1_u32) && i64::from(*value) == 100_i64
        )),
        "numeric fact comparison must emit FactColumnScalar(Number {{ GreaterOrEqual, 100 }})"
    );

    let _w_exec = compiler.compile_node(&mut state, input, fixture.n_exec_true);
    assert!(
        state.program.needs.iter().any(|need| matches!(
            need,
            ScreenNeed::FactColumnScalar {
                column,
                test: FactScalarTest::Flag(FlagTarget::True),
                ..
            } if *column == ColumnNumber::from(1_u32)
        )),
        "flag fact equality must emit FactColumnScalar(Flag(True)) without touching Symbol pattern matching"
    );
    assert!(
        !state
            .program
            .needs
            .iter()
            .any(|need| matches!(need, ScreenNeed::FactColumnMatches { .. })),
        "flag fact equality must NEVER emit FactColumnMatches (Bug #4 invariant)"
    );
}

fn syntax_child_shape() -> Shape {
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

#[derive(Clone, Copy)]
struct DummyWitnessReader;

#[derive(Clone, Copy)]
struct DummyWitnessCursor;

impl ryo_table::ColumnRead for DummyWitnessCursor {
    fn at(&self, _row: ryo_table::RowNumber) -> ryo_table::CellWord {
        ryo_table::CellWord::from(0_u64)
    }
}

impl ryo_table::StoredRead for DummyWitnessReader {
    fn width(&self) -> Count {
        Count::from(0_usize)
    }
    fn kind(&self, _column: ColumnNumber) -> CellKind {
        CellKind::Number
    }
    fn rows(&self) -> ryo_table::RowCount {
        ryo_table::RowCount::from(0_usize)
    }
    fn cell(&self, _row: ryo_table::RowNumber, _column: ColumnNumber) -> ryo_table::CellWord {
        ryo_table::CellWord::from(0_u64)
    }
}

impl ryo_table::TableColumns for DummyWitnessReader {
    type Cursor<'c> = DummyWitnessCursor;
    fn column(&self, _column: ColumnNumber) -> Self::Cursor<'_> {
        DummyWitnessCursor
    }
}

struct TreeOnlyWitnessFile {
    tree: ryo_tree::FileTree,
}

impl crate::screen::interface::ScreenFile for TreeOnlyWitnessFile {
    type Tree = ryo_tree::FileTree;
    type Reader<'r> = DummyWitnessReader;
    fn tree(&self) -> &Self::Tree {
        &self.tree
    }
    fn source(&self) -> ryo_language::ByteSlice<'_> {
        ryo_language::ByteSlice::from(b"if c {}".as_slice())
    }
    fn path(&self) -> ryo_language::SourcePath<'_> {
        ryo_language::SourcePath::from("crates/ignore/src/pathutil.rs")
    }
    fn parse(&self) -> crate::screen::types::ParseRecovery {
        crate::screen::types::ParseRecovery::Whole
    }
    fn words(&self) -> crate::screen::types::PositionWords<'_> {
        crate::screen::types::PositionWords::NotProjected
    }
    fn complete(&self) -> crate::screen::types::Completeness {
        crate::screen::types::Completeness {
            kinds: crate::screen::types::ProjectionCoverage::Complete,
            fields: crate::screen::types::ProjectionCoverage::Complete,
            words: crate::screen::types::ProjectionCoverage::Complete,
        }
    }
    fn read_in_part(&self) -> &[Relation] {
        &[]
    }
    fn rows_known(&self, _relation: Relation) -> crate::screen::types::RowsKnown {
        crate::screen::types::RowsKnown::Unknown
    }
    fn facts(&self, _relation: Relation) -> crate::screen::types::Facts<Self::Reader<'_>> {
        crate::screen::types::Facts::Rows(DummyWitnessReader)
    }
    fn any_word(
        &self,
        _relation: Relation,
        _column: ColumnNumber,
        _test: impl FnMut(crate::screen::types::ScreenWord<'_>) -> crate::screen::types::WordMatch,
    ) -> crate::screen::types::WordScan {
        crate::screen::types::WordScan::Unknown
    }
    fn test_text(
        &self,
        _word: ryo_symbols::TextId,
        test: impl for<'w> FnOnce(TextBytes<'w>) -> crate::screen::types::WordMatch,
    ) -> crate::screen::types::WordMatch {
        test(TextBytes::from(b"".as_slice()))
    }
    fn field_words(&self) -> &[ryo_table::CellWord] {
        &[]
    }
    fn find(&self, _spelling: TextBytes<'_>) -> ryo_symbols::TextLookup {
        ryo_symbols::TextLookup::Missing
    }
    fn projection_domain(
        &self,
        _binding: ryo_plan::BindingNumber,
        _place: ryo_operators::FrontierPlace,
    ) -> crate::screen::types::DomainDemand {
        crate::screen::types::DomainDemand::Unneeded
    }
}

fn aliased_col(alias: &str, name: &str) -> PlanExpression {
    use ryo_operators::AliasName;
    PlanExpression::Column(ExpressionColumn {
        column: col(name),
        alias: SourceAlias::Written(AliasName::from(alias.to_owned())),
    })
}

fn build_if_then_branch_plan() -> (
    ryo_programs::Programs,
    PreparedProgram,
    ryo_operators::PlanNodeId,
) {
    use ryo_operators::{AliasName, Comparator, RowComparison, SharedItems};

    let cols: Vec<ColumnNumber> = (0_u32..5_u32).map(ColumnNumber::from).collect();
    let tree_in = PlanInput::Tree(TreeInput {
        relation: RelationInput::from(0_u32),
        catalog: Relation::SyntaxTree,
        slot: Count::from(0_usize),
        form: TreeForm::Elements,
        columns: &cols,
    });
    let child_in = PlanInput::Tree(TreeInput {
        relation: RelationInput::from(1_u32),
        catalog: Relation::SyntaxChild,
        slot: Count::from(1_usize),
        form: TreeForm::Edges,
        columns: &cols,
    });
    let base_tree = OperatorCall::Base(RelationInput::from(0_u32));
    let base_child = OperatorCall::Base(RelationInput::from(1_u32));
    let sel_ifs = select_op(
        0,
        SelectedColumns::All,
        RowCondition::Tested(glob_expr("kind", "if-expr").into()),
    );
    let join_roles = OperatorCall::Select(SelectArguments {
        sources: vec![
            SelectSource {
                step: StepNumber::from(0),
                alias: SourceAlias::Written(AliasName::from("l".to_owned())),
            },
            SelectSource {
                step: StepNumber::from(1),
                alias: SourceAlias::Written(AliasName::from("r".to_owned())),
            },
        ],
        columns: SelectedColumns::Items(SharedItems::from(vec![
            SelectItem {
                name: col("parent"),
                value: aliased_col("l", "parent"),
            },
            SelectItem {
                name: col("child"),
                value: aliased_col("l", "child"),
            },
            SelectItem {
                name: col("field"),
                value: aliased_col("l", "field"),
            },
        ])),
        condition: RowCondition::Tested(
            PlanExpression::Compare(RowComparison {
                comparator: Comparator::Equal,
                left: Box::new(aliased_col("l", "parent")),
                right: Box::new(aliased_col("r", "id")),
            })
            .into(),
        ),
        probe: ProbeMark::Unmarked,
        count: CountMark::Unmarked,
    });
    let sel_thens = select_op(
        0,
        SelectedColumns::All,
        RowCondition::Tested(glob_expr("field", "then-branch").into()),
    );

    let mut logical = ryo_operators::prepare::service::logical_program();
    ryo_operators::prepare::service::input(&mut logical, tree_in, syntax_tree_shape());
    ryo_operators::prepare::service::input(&mut logical, child_in, syntax_child_shape());
    let (tree_inputs, child_inputs) = ([tree_in], [child_in]);
    let n_tree = add_per_file_node(&mut logical, &base_tree, &tree_inputs);
    let n_child = add_per_file_node(&mut logical, &base_child, &child_inputs);
    let from_tree = [PlanInput::Node(n_tree)];
    let n_ifs = add_per_file_node(&mut logical, &sel_ifs, &from_tree);
    let roles_inputs = [PlanInput::Node(n_child), PlanInput::Node(n_ifs)];
    let n_roles = add_per_file_node(&mut logical, &join_roles, &roles_inputs);
    let from_roles = [PlanInput::Node(n_roles)];
    let n_thens = add_per_file_node(&mut logical, &sel_thens, &from_roles);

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
    (programs, plan, n_thens)
}

fn tree_with_parent_and_child_field(
    parent_kind: KindBits,
    child_kind: KindBits,
    child_field: ryo_tree::FieldCode,
) -> ryo_tree::FileTree {
    use ryo_table::Offset;
    use ryo_tree::{FieldCode, FileTree, TreeWrite as _};

    let mut tree = FileTree::default();
    let mut writer = ryo_tree::tree_write::service::writer(&mut tree, Count::from(8_usize));
    writer.enter_node(parent_kind, FieldCode::from(0_u16), Offset::from(0_u32));
    writer.enter_node(child_kind, child_field, Offset::from(5_u32));
    writer.leave_node(Offset::from(7_u32));
    writer.leave_node(Offset::from(7_u32));
    let _done = ryo_tree::tree_write::service::finished(&mut writer);
    tree
}

#[test]
fn child_field_filter_after_parent_edge_join_never_intersects_child_field_with_parent_kind() {
    use super::types::{BindingWitnessPlan, RootIndex};
    use crate::screen::concepts::clauses::types::ClauseTable;
    use crate::screen::concepts::evaluate::interface::WitnessRun as _;
    use crate::screen::concepts::evaluate::service::WitnessRunService;
    use crate::screen::concepts::patterns::types::PatternText;
    use crate::screen::types::{ScreenScratch, Screens, Verdict};
    use ryo_operators::RuleOrdinal;
    use ryo_plan::BindingNumber;
    use ryo_tree::FieldCode;

    let (programs, plan, n_thens) = build_if_then_branch_plan();
    let if_kind = KindBits::from(1_u16);
    let block_kind = KindBits::from(2_u16);
    let then_field = FieldCode::from(1_u16);
    let other_field = FieldCode::from(2_u16);

    let mut kinds = FxHashMap::default();
    let _k1 = kinds.insert(PatternText(Box::from("if-expr")), if_kind);
    let _k2 = kinds.insert(PatternText(Box::from("block-expr")), block_kind);
    let mut fields = FxHashMap::default();
    let _f1 = fields.insert(PatternText(Box::from("then-branch")), then_field);
    let _f2 = fields.insert(PatternText(Box::from("condition")), other_field);
    let target = CompileTarget {
        offers: FxHashMap::default(),
        kinds,
        fields,
    };

    let compiler = WitnessCompiler::new(
        CompareService::new(Off),
        CatalogService,
        DescriptionService,
        ryo_operators::OperatorCatalogService::new(Off),
    );
    let mut state = CompileState::with_scope(super::types::ScopeTag(11_u64));
    let input = CompileInput {
        loaded: &programs,
        plan: &plan,
        target: &target,
    };
    let w_thens = compiler.compile_node(&mut state, input, n_thens);
    let binding = BindingNumber(Count::from(0_usize));
    let root_idx = RootIndex(state.program.roots.len());
    state.program.roots.push(w_thens.need);
    let _old = state.program.by_binding.insert(
        binding,
        BindingWitnessPlan {
            rule: RuleOrdinal::from(0_u32),
            roots: vec![root_idx].into_boxed_slice(),
            crossing_count: Count::from(0_usize),
            domain_roots: Box::new([]),
            filled_reads: Box::new([]),
            has_late_reads: Presence::Absent,
        },
    );
    state.program.arrange_by(default_family_cost);
    let screens = Screens {
        program: state.program,
        clauses: ClauseTable::default(),
        asked_first: Box::new([]),
        tree_needs: FxHashMap::default(),
        requirement_programs: Count::from(0_usize),
    };

    let runner = WitnessRunService::new(Off);
    let mut scratch = ScreenScratch::default();
    let matching_file = TreeOnlyWitnessFile {
        tree: tree_with_parent_and_child_field(if_kind, block_kind, then_field),
    };
    let mut verdicts = [Verdict::Run];
    runner.checks(
        &screens,
        &[binding],
        &matching_file,
        &mut scratch,
        &mut verdicts,
    );
    assert_eq!(
        verdicts,
        [Verdict::Run],
        "if-expr parent with then-branch block-expr child MUST return Verdict::Run, NEVER Skip"
    );

    let non_matching_file = TreeOnlyWitnessFile {
        tree: tree_with_parent_and_child_field(if_kind, block_kind, other_field),
    };
    let mut verdicts_skip = [Verdict::Run];
    runner.checks(
        &screens,
        &[binding],
        &non_matching_file,
        &mut scratch,
        &mut verdicts_skip,
    );
    assert_eq!(
        verdicts_skip,
        [Verdict::Skip],
        "if-expr without any then-branch child must still be soundly skipped"
    );
}
