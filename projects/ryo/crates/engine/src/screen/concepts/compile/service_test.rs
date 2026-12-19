//! Tests for witness algebra compilation, arrangement, compaction, and B3 provenance.
use super::interface::CompileServicePort;
use super::types::{
    CompileInput, CompileState, CompileTarget, ConjunctionKind, DomainId, ExactEligibility,
    FactAvailability, FactScalarTest, FactSlot, FlagTarget, InternedNeed, NeedId, ReachMode,
    ScopeTag, ScreenDomain, ScreenNeed, StepDirection, TargetOffer, WitnessFact, WitnessProgram,
};
use crate::scan::service_test as wiring;
use crate::screen::concepts::clauses::types::ClauseBinding;
use crate::screen::concepts::compile::constants::{DOMAIN_ANY, DOMAIN_EMPTY, NEED_ANY, NEED_EMPTY};
use crate::screen::concepts::cost::interface::CostServicePort as _;
use crate::screen::concepts::cost::types::WitnessFamily;
use crate::screen::concepts::exact::interface::{
    BindingRequirementsServicePort as _, ExactServicePort, RelationFactsServicePort,
};
use crate::screen::concepts::exact::types::Proof;
use crate::screen::concepts::roots::types::AdmittedBinding;
use crate::screen::concepts::word_patterns::types::PatternText;
use crate::screen::concepts::{compact, cost};
use crate::screen::types::{ScreenRequirements, ScreenTarget};
use instrumentation::Off;
use rustc_hash::FxHashMap;
use ryo_language::connection::concepts::source_words::interface::SourceWordsServicePort;
use ryo_language::connection::concepts::vocabulary::types::WordForm;
use ryo_operators::compare::types::AliasName;
use ryo_operators::compare::types::Comparator;
use ryo_operators::compare::types::ExpressionColumn;
use ryo_operators::compare::types::Function;
use ryo_operators::compare::types::FunctionCall;
use ryo_operators::compare::types::LiteralText;
use ryo_operators::compare::types::PlanConstant;
use ryo_operators::compare::types::PlanExpression;
use ryo_operators::compare::types::PlanNumber;
use ryo_operators::compare::types::RowComparison;
use ryo_operators::compare::types::SourceAlias;
use ryo_operators::compare::types::WholeNumber;
use ryo_operators::operands::types::CountMark;
use ryo_operators::operands::types::ProbeMark;
use ryo_operators::operands::types::RowCondition;
use ryo_operators::operands::types::SelectItem;
use ryo_operators::operands::types::SelectSource;
use ryo_operators::operands::types::SelectedColumns;
use ryo_operators::operands::types::SharedItems;
use ryo_operators::operator_catalog::types::OperatorCall;
use ryo_operators::operator_catalog::types::SelectArguments;
use ryo_operators::prepare::concepts::logical_program::interface::LogicalProgramServicePort as _;
use ryo_operators::prepare::interface::PrepareServicePort as _;
use ryo_operators::prepare::types::LogicalNode;

use ryo_plan::partition::types::{CrossingBound, NodeDemand};
use ryo_relations::catalog::types::NodeExtent;

use ryo_operators::prepare::types::LogicalProgram;
use ryo_operators::prepare::types::PlanInput;
use ryo_operators::prepare::types::PlanInputList;
use ryo_operators::prepare::types::PreparedProgram;
use ryo_operators::prepare::types::RuleOrdinal;
use ryo_operators::prepare::types::StepScope;
use ryo_operators::prepare::types::TreeForm;
use ryo_operators::prepare::types::TreeInput;
use ryo_operators::steps::types::PlanNodeId;
use ryo_operators::steps::types::RelationInput;
use ryo_operators::steps::types::StepNumber;
use ryo_programs::bind::types::BoundBindingsView;
use ryo_programs::load::types::LoadEntry;
use ryo_programs::load::types::ProgramParts;
use ryo_programs::load::types::Programs;
use ryo_relations::catalog::interface::CatalogServicePort as _;
use ryo_relations::catalog::types::{Expansions, FactForm, Relation, RowScope};
use ryo_symbols::intern::interface::InternServicePort as _;
use ryo_symbols::lookup::types::{FrozenDictionary, TextBytes};
use ryo_table::table::schema::{ColumnNumber, Shape};
use ryo_table::table::types::{CellKind, ColumnName, Count, NameText, ShapeColumn};
use ryo_tree::tree_read::types::{FieldCode, KindBits, Presence};

#[test]
fn witness_builder_simplifies_identity_and_empty_combinators() {
    let mut program = WitnessProgram::empty();
    let kind_dom = DomainId::from((&mut program, ScreenDomain::Kind(KindBits::from(2_u16))));
    assert_eq!(
        DomainId::from((
            &mut program,
            ScreenDomain::Both {
                left: DOMAIN_ANY,
                right: kind_dom,
            }
        )),
        kind_dom,
        "Both(ANY, d) must simplify to d"
    );
    assert_eq!(
        DomainId::from((
            &mut program,
            ScreenDomain::Both {
                left: DOMAIN_EMPTY,
                right: kind_dom,
            }
        )),
        DOMAIN_EMPTY,
        "Both(EMPTY, d) must simplify to EMPTY"
    );
    let some_kind = InternedNeed::from((&mut program, ScreenNeed::Some(kind_dom))).0;
    assert_eq!(
        InternedNeed::from((
            &mut program,
            ScreenNeed::Either {
                left: NEED_ANY,
                right: some_kind,
            }
        ))
        .0,
        NEED_ANY,
        "Either(ANY, n) must simplify to ANY"
    );
    assert_eq!(
        InternedNeed::from((
            &mut program,
            ScreenNeed::Both {
                left: NEED_EMPTY,
                right: some_kind,
            }
        ))
        .0,
        NEED_EMPTY,
        "Both(EMPTY, n) must simplify to EMPTY"
    );
}

#[test]
fn arrange_by_orders_cheaper_branch_first_and_compacts_unreachable() {
    let mut program = WitnessProgram::empty();
    if let Some(&rel) = wiring::relations(Off).all().first() {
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

    cost::factory::new(compact::factory::new(Off), Count::from, Off).arrange(&mut program);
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

    cost::factory::new(compact::factory::new(Off), Count::from, Off).arrange(&mut program);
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

fn build_b3_plan() -> (Programs, PreparedProgram, PlanNodeId, PlanNodeId) {
    let cols: Vec<ColumnNumber> = (0_u32..5_u32).map(ColumnNumber::from).collect();
    let tree_in = PlanInput::Tree(TreeInput {
        relation: RelationInput::from(0_u32),
        catalog: Relation::SyntaxTree,
        slot: Count::from(0_usize),
        form: TreeForm::Elements,
        columns: &cols,
    });
    let (base_call, reorder_select, lower_call, derived_glob) = b3_operators();
    let mut logical = LogicalProgram::default();
    ryo_operators::prepare::concepts::logical_program::factory::new(Off).input(
        &mut logical,
        tree_in,
        syntax_tree_shape(),
    );
    let base_in = [tree_in];
    let n0 = ryo_operators::prepare::concepts::logical_program::factory::new(Off).node(
        &mut logical,
        LogicalNode {
            call: &base_call,
            inputs: PlanInputList(&base_in),
            scope: StepScope::PerFile,
        },
    );
    let from_n0 = [PlanInput::Node(n0)];
    let n_reordered = ryo_operators::prepare::concepts::logical_program::factory::new(Off).node(
        &mut logical,
        LogicalNode {
            call: &reorder_select,
            inputs: PlanInputList(&from_n0),
            scope: StepScope::PerFile,
        },
    );
    let n_lower = ryo_operators::prepare::concepts::logical_program::factory::new(Off).node(
        &mut logical,
        LogicalNode {
            call: &lower_call,
            inputs: PlanInputList(&from_n0),
            scope: StepScope::PerFile,
        },
    );
    let from_lower = [PlanInput::Node(n_lower)];
    let n_derived = ryo_operators::prepare::concepts::logical_program::factory::new(Off).node(
        &mut logical,
        LogicalNode {
            call: &derived_glob,
            inputs: PlanInputList(&from_lower),
            scope: StepScope::PerFile,
        },
    );
    let prepare = crate::scan::service_test::test_prepare();
    let dict_service = wiring::dictionaries(Off);
    let mut dict = dict_service.layer(&FrozenDictionary::default());
    let absent = dict_service.reserve(&mut dict, TextBytes::from(b"".as_slice()));
    let plan = prepare.prepare(&logical, &[], &mut dict).expect("prepare");
    let programs = Programs::from(ProgramParts {
        symbols: dict_service.freeze(dict),
        absent,
        catalogs: Vec::new(),
        rules: Vec::<LoadEntry>::new(),
    });
    (programs, plan, n_reordered, n_derived)
}

#[test]
fn b3_reads_input_shape_and_never_attaches_text_domain_to_derived_column() {
    let (programs, plan, n_reordered, n_derived) = build_b3_plan();
    let target = CompileTarget {
        offers: FxHashMap::default(),
        kinds: std::collections::BTreeMap::new(),
        fields: std::collections::BTreeMap::new(),
    };
    let compiler = super::factory::new(
        crate::screen::concepts::word_patterns::factory::new(wiring::compare(Off), Off),
        crate::screen::concepts::exact::factory::new(
            wiring::relations(Off),
            crate::scan::service_test::test_catalog(),
            Off,
        ),
        ryo_relations::description::factory::new(Off),
        Off,
    );
    let mut state = CompileState::with_scope(ScopeTag(1_u64));
    let input = CompileInput {
        loaded: &programs,
        plan: &plan,
        target: &target,
    };

    let w_reordered = compiler.compile_node(&mut state, input, n_reordered);
    assert!(
        w_reordered.exact.is_some(),
        "a captured literal filter preserving id, span and file retains exact provenance"
    );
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

fn build_executable_plan() -> (Programs, PreparedProgram, PlanNodeId) {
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
        slot: wiring::relations(Off).number_of(Relation::FilesystemExecutable),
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
    let mut logical = LogicalProgram::default();
    ryo_operators::prepare::concepts::logical_program::factory::new(Off).input(
        &mut logical,
        rel_in,
        shape,
    );
    let base_in = [rel_in];
    let n0 = ryo_operators::prepare::concepts::logical_program::factory::new(Off).node(
        &mut logical,
        LogicalNode {
            call: &base_call,
            inputs: PlanInputList(&base_in),
            scope: StepScope::PerFile,
        },
    );
    let from_n0 = [PlanInput::Node(n0)];
    let n1 = ryo_operators::prepare::concepts::logical_program::factory::new(Off).node(
        &mut logical,
        LogicalNode {
            call: &filter_call,
            inputs: PlanInputList(&from_n0),
            scope: StepScope::PerFile,
        },
    );
    let prepare = crate::scan::service_test::test_prepare();
    let dict_service = wiring::dictionaries(Off);
    let mut dict = dict_service.layer(&FrozenDictionary::default());
    let absent = dict_service.reserve(&mut dict, TextBytes::from(b"".as_slice()));
    let plan = prepare.prepare(&logical, &[], &mut dict).expect("prepare");
    let programs = Programs::from(ProgramParts {
        symbols: dict_service.freeze(dict),
        absent,
        catalogs: Vec::new(),
        rules: Vec::<LoadEntry>::new(),
    });
    (programs, plan, n1)
}

#[test]
fn filesystem_executable_stays_available_and_never_attaches_symbol_pattern_to_flag_column() {
    let (programs, plan, n1) = build_executable_plan();

    let mut offers = FxHashMap::default();
    let _old = offers.insert(
        Relation::FilesystemExecutable,
        TargetOffer {
            available: FactAvailability::Unavailable,
            expands: Expansions::Excluded,
            absent: Presence::Absent,
        },
    );
    let target = CompileTarget {
        offers,
        kinds: std::collections::BTreeMap::new(),
        fields: std::collections::BTreeMap::new(),
    };
    let compiler = super::factory::new(
        crate::screen::concepts::word_patterns::factory::new(wiring::compare(Off), Off),
        crate::screen::concepts::exact::factory::new(
            wiring::relations(Off),
            crate::scan::service_test::test_catalog(),
            Off,
        ),
        ryo_relations::description::factory::new(Off),
        Off,
    );
    let mut state = CompileState::with_scope(ScopeTag(2_u64));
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
    programs: Programs,
    plan: PreparedProgram,
    n_known_kinds: PlanNodeId,
    n_absent_kind: PlanNodeId,
    n_multi_text: PlanNodeId,
    n_field: PlanNodeId,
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
    logical: &mut LogicalProgram<'a>,
    call: &'a OperatorCall,
    inputs: &'a [PlanInput<'a>],
) -> PlanNodeId {
    ryo_operators::prepare::concepts::logical_program::factory::new(Off).node(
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

    let mut logical = LogicalProgram::default();
    ryo_operators::prepare::concepts::logical_program::factory::new(Off).input(
        &mut logical,
        tree_in,
        syntax_tree_shape(),
    );
    ryo_operators::prepare::concepts::logical_program::factory::new(Off).input(
        &mut logical,
        edge_in,
        syntax_edge_shape(),
    );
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
    let prepare = crate::scan::service_test::test_prepare();
    let dict_service = wiring::dictionaries(Off);
    let mut dict = dict_service.layer(&FrozenDictionary::default());
    let absent = dict_service.reserve(&mut dict, TextBytes::from(b"".as_slice()));
    let plan = prepare.prepare(&logical, &[], &mut dict).expect("prepare");
    let programs = Programs::from(ProgramParts {
        symbols: dict_service.freeze(dict),
        absent,
        catalogs: Vec::new(),
        rules: Vec::<LoadEntry>::new(),
    });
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
    let built = build_literal_domain_plan();
    let mut kinds = std::collections::BTreeMap::new();
    let _k1 = kinds.insert(PatternText(Box::from("fn_def")), KindBits::from(1_u16));
    let _k2 = kinds.insert(PatternText(Box::from("class_def")), KindBits::from(2_u16));
    let mut fields = std::collections::BTreeMap::new();
    let _f1 = fields.insert(PatternText(Box::from("name")), FieldCode::from(3_u16));
    let target = CompileTarget {
        offers: FxHashMap::default(),
        kinds,
        fields,
    };
    let compiler = super::factory::new(
        crate::screen::concepts::word_patterns::factory::new(wiring::compare(Off), Off),
        crate::screen::concepts::exact::factory::new(
            wiring::relations(Off),
            crate::scan::service_test::test_catalog(),
            Off,
        ),
        ryo_relations::description::factory::new(Off),
        Off,
    );
    let mut state = CompileState::with_scope(ScopeTag(3_u64));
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
        "multi-literal text predicate must emit ScreenDomain::Text disjunction for LiteralPositionsServicePort"
    );
}

struct JoinAndScalarPlan {
    programs: Programs,
    plan: PreparedProgram,
    n_join: PlanNodeId,
    n_lines_gte: PlanNodeId,
    n_exec_true: PlanNodeId,
}

fn join_and_scalar_operators() -> (OperatorCall, OperatorCall, OperatorCall) {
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
        columns: SelectedColumns::Items(SharedItems::from(vec![SelectItem {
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
    let graph = ryo_operators::prepare::concepts::logical_program::factory::new(Off);
    let mut logical = LogicalProgram::default();
    graph.input(&mut logical, tree_in, syntax_tree_shape());
    graph.input(&mut logical, line_count_in, line_count_shape);
    graph.input(&mut logical, exec_in, exec_shape);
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
    let prepare = crate::scan::service_test::test_prepare();
    let dict_service = wiring::dictionaries(Off);
    let mut dict = dict_service.layer(&FrozenDictionary::default());
    let absent = dict_service.reserve(&mut dict, TextBytes::from(b"".as_slice()));
    let plan = prepare.prepare(&logical, &[], &mut dict).expect("prepare");
    let programs = Programs::from(ProgramParts {
        symbols: dict_service.freeze(dict),
        absent,
        catalogs: Vec::new(),
        rules: Vec::<LoadEntry>::new(),
    });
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
    let fixture = build_join_and_scalar_plan();
    let mut kinds = std::collections::BTreeMap::new();
    let _k = kinds.insert(PatternText(Box::from("fn_def")), KindBits::from(1_u16));
    let target = CompileTarget {
        offers: FxHashMap::default(),
        kinds,
        fields: std::collections::BTreeMap::new(),
    };
    let compiler = super::factory::new(
        crate::screen::concepts::word_patterns::factory::new(wiring::compare(Off), Off),
        crate::screen::concepts::exact::factory::new(
            wiring::relations(Off),
            crate::scan::service_test::test_catalog(),
            Off,
        ),
        ryo_relations::description::factory::new(Off),
        Off,
    );
    let mut state = CompileState::with_scope(ScopeTag(7_u64));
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

/// Treat one file relation as project-scoped to distinguish the injected metadata from the catalog.
struct ProjectFacts(Relation);

impl RelationFactsServicePort for ProjectFacts {
    fn scope_of(&self, relation: Relation) -> RowScope {
        if relation == self.0 {
            RowScope::Project
        } else {
            wiring::relations(Off).scope_of(relation)
        }
    }

    fn fact_form(&self, relation: Relation) -> FactForm {
        wiring::relations(Off).fact_form(relation)
    }
}

#[test]
fn compiler_uses_injected_scope_for_provider_fills() {
    let relation = Relation::CallArgument;
    let exact = crate::screen::concepts::exact::factory::new(
        wiring::relations(Off),
        crate::scan::service_test::test_catalog(),
        Off,
    );
    let compare =
        || crate::screen::concepts::word_patterns::factory::new(wiring::compare(Off), Off);
    let file = super::factory::new(
        compare(),
        exact,
        ryo_relations::description::factory::new(Off),
        Off,
    );
    let project = super::factory::new(
        compare(),
        ProjectFacts(relation),
        ryo_relations::description::factory::new(Off),
        Off,
    );
    assert_eq!(
        file.is_provider_filled_for_file(relation),
        Presence::Present
    );
    assert_eq!(
        project.is_provider_filled_for_file(relation),
        Presence::Absent
    );
}

#[test]
fn compiler_contract() {
    check(&super::factory::new(
        crate::screen::concepts::word_patterns::factory::new(wiring::compare(Off), Off),
        crate::screen::concepts::exact::factory::new(
            wiring::relations(Off),
            crate::scan::service_test::test_catalog(),
            Off,
        ),
        ryo_relations::description::factory::new(Off),
        Off,
    ));
}
struct NoWords;
impl SourceWordsServicePort for NoWords {
    fn classify(&self, _texts: &[NameText<'_>], _out: &mut [WordForm]) {}
}
fn check<C>(service: &C)
where
    C: CompileServicePort<Analysis: ExactServicePort>,
{
    let (programs, bound, _, _) = crate::screen::service_test::parity_programs();
    let rule = RuleOrdinal::from(0_u32);
    let binding = *BoundBindingsView::from((&bound, rule))
        .0
        .first()
        .expect("first rule is bound");
    let admitted = [AdmittedBinding { rule, binding }];
    let requirements = ScreenRequirements::for_programs(&programs);
    assert_eq!(
        service.is_provider_filled_for_file(Relation::CallArgument),
        Presence::Present
    );
    assert_eq!(
        C::Requirements::from((service, &NoWords))
            .derive_binding_requirements(
                &programs,
                &requirements,
                &bound,
                &[ClauseBinding { rule, binding }],
                ScreenTarget::Unclaimed
            )
            .insertions,
        Count::from(1_usize)
    );
    let target = CompileTarget {
        offers: FxHashMap::default(),
        kinds: std::collections::BTreeMap::new(),
        fields: std::collections::BTreeMap::new(),
    };
    let scope = ScopeTag(8_u64);
    let built = build_literal_domain_plan();
    let mut state = CompileState::with_scope(scope);
    let input = CompileInput {
        loaded: &built.programs,
        plan: &built.plan,
        target: &target,
    };
    // The target declared no kind vocabulary, so even an absent spelling cannot be pruned.
    assert_eq!(
        service
            .compile_node(&mut state, input, built.n_absent_kind)
            .domain,
        DOMAIN_ANY
    );
    assert_eq!(
        service
            .compile_witness_roots(&programs, &bound, &admitted, &target, ScopeTag(7_u64))
            .scope_tag,
        ScopeTag(7_u64)
    );
    let program = service.compile_witness_roots(&programs, &bound, &admitted, &target, scope);
    assert_eq!(program.scope_tag, scope);
    assert!(program.by_binding.contains_key(&binding));
    assert_eq!(
        service.collect_asked_first(&program, &bound, &admitted),
        Box::<[Relation]>::default()
    );
}

#[test]
fn single_domain_step_extracts_unique_origin_and_ignores_ancestor_bound() {
    let keyed = CrossingBound::KeyedBy {
        column: ColumnNumber::from(0_u32),
        nodes: NodeDemand::Column {
            step: StepNumber::from(4_usize),
            column: ColumnNumber::from(0_u32),
            keys: Vec::new(),
        },
    };
    assert_eq!(
        Option::<StepNumber>::from(Proof::from(&keyed)),
        Some(StepNumber::from(4_usize)),
        "KeyedBy over a single step must resolve that step"
    );

    let union_two = CrossingBound::Reachable(NodeDemand::Union(vec![
        NodeDemand::Column {
            step: StepNumber::from(1_usize),
            column: ColumnNumber::from(0_u32),
            keys: Vec::new(),
        },
        NodeDemand::Below(
            Box::new(NodeDemand::Column {
                step: StepNumber::from(2_usize),
                column: ColumnNumber::from(0_u32),
                keys: Vec::new(),
            }),
            NodeExtent::Own,
        ),
    ]));
    assert_eq!(
        Option::<StepNumber>::from(Proof::from(&union_two)),
        None,
        "Reachable spanning two distinct steps must return None"
    );

    let ancestor = CrossingBound::BelowAncestorDomain(StepNumber::from(3_usize));
    assert_eq!(
        Option::<StepNumber>::from(Proof::from(&ancestor)),
        None,
        "BelowAncestorDomain must yield no domain step"
    );
}

#[test]
fn source_match_witness_unanchors_extracts_named_captures_and_rejects_unsafe_patterns() {
    use super::service::source_match::derive_source_bytes_witness;
    use ryo_operators::operands::types::OptionalColumn::{Unwritten, Written};
    use ryo_operators::operator_catalog::types::SourceMatchesArguments;

    let make_args = |pattern: &str, capture: Option<&str>| SourceMatchesArguments {
        from: StepNumber::from(0_usize),
        span: col("span"),
        base_line: Unwritten,
        pattern: LiteralText::from(pattern.to_owned()),
        output: col("out"),
        line_output: Unwritten,
        capture: match capture {
            Some(name) => Written(col(name)),
            None => Unwritten,
        },
        capture_output: match capture {
            Some(_) => Written(col("cap_span")),
            None => Unwritten,
        },
        capture_text_output: Unwritten,
        capture_line_output: Unwritten,
        capture_texts: Vec::new(),
    };

    let anchored = derive_source_bytes_witness(&make_args(r"\Afoo\bbar\z", None));
    assert_eq!(
        anchored.as_ref().map(|item| item.0.as_ref()),
        Some("(?:)foo(?:)bar(?:)"),
        "anchors outside character classes must be replaced by (?:)"
    );

    let captured = derive_source_bytes_witness(&make_args(
        r"(?P<octal>\\0[0-7]{1,2})|\\[\s\S]",
        Some("octal"),
    ));
    assert_eq!(
        captured.as_ref().map(|item| item.0.as_ref()),
        Some(r"\\0[0-7]{1,2}"),
        "named capture body must be extracted cleanly for monotone file-bytes matching"
    );

    assert!(
        derive_source_bytes_witness(&make_args(r"\A", None)).is_none(),
        "empty-matching pattern must be rejected"
    );
    assert!(
        derive_source_bytes_witness(&make_args("(?x)foo # comment", None)).is_none(),
        "extended-mode (?x) pattern must be rejected conservatively"
    );
    assert!(
        derive_source_bytes_witness(&make_args("(?P<a>foo)", Some("missing"))).is_none(),
        "missing capture name must be rejected"
    );
}
