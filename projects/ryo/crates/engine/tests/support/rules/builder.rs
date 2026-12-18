//! Contract-only expression, projection, and split cross-file rule builders.
use crate::program_builder;
use crate::program_builder::{base, col_glob_any, select_where};
use crate::workers;
use instrumentation::Off;
use ryo_operators::compare::types::AliasName;
use ryo_operators::compare::types::Comparator;
use ryo_operators::compare::types::ExpressionColumn;
use ryo_operators::compare::types::ExpressionPair;
use ryo_operators::compare::types::Function;
use ryo_operators::compare::types::FunctionCall;
use ryo_operators::compare::types::LiteralText;
use ryo_operators::compare::types::PlanConstant;
use ryo_operators::compare::types::PlanExpression;
use ryo_operators::compare::types::RowComparison;
use ryo_operators::compare::types::SourceAlias;
use ryo_operators::operands::types::CountMark;
use ryo_operators::operands::types::ProbeMark;
use ryo_operators::operands::types::RowCondition;
use ryo_operators::operands::types::SelectItem;
use ryo_operators::operands::types::SelectSource;
use ryo_operators::operands::types::SelectedColumns;
use ryo_operators::operands::types::SharedItems;
use ryo_operators::operator_catalog::types::AntijoinArguments;
use ryo_operators::operator_catalog::types::OperatorCall;
use ryo_operators::operator_catalog::types::ProjectArguments;
use ryo_operators::operator_catalog::types::SelectArguments;
use ryo_operators::prepare::concepts::logical_program::interface::LogicalProgramServicePort as _;
use ryo_operators::prepare::interface::PrepareServicePort as _;
use ryo_operators::prepare::types::ColumnSet;
use ryo_operators::prepare::types::FrontierPlace;
use ryo_operators::prepare::types::HostedNumber;
use ryo_operators::prepare::types::InputNumber;
use ryo_operators::prepare::types::LogicalNode;
use ryo_operators::prepare::types::LogicalProgram;
use ryo_operators::prepare::types::PlanInput;
use ryo_operators::prepare::types::PlanInputList;
use ryo_operators::prepare::types::PreparedProgram;
use ryo_operators::prepare::types::RuleOrdinal;
use ryo_operators::prepare::types::StepScope;
use ryo_operators::prepare::types::SubjectScope;
use ryo_operators::steps::types::PlanNodeId;
use ryo_operators::steps::types::RelationInput;
use ryo_operators::steps::types::StepNumber;
use ryo_plan::expansion::types::{EmitSubject, PlanEmit, PlanRelation, RelationSource, RuleEmit};
use ryo_plan::lower::interface::LowerServicePort as _;
use ryo_plan::lower::types::{
    BindingNumber, BindingSlice, LogicalInputs, Plan, PlannedRule, WorkerRule,
};
use ryo_plan::partition::types::{
    Crossing, CrossingBound, CrossingKey, Cut, KeyBytes, NodeDemand, RuleCut, RuleSlice,
};
use ryo_programs::load::types::ProgramParts;
use ryo_programs::load::types::Programs;
use ryo_relations::catalog::types::Relation;
use ryo_relations::description::types::RelationName;
use ryo_symbols::intern::interface::InternServicePort as _;
use ryo_symbols::intern::types::Dictionary;
use ryo_symbols::lookup::types::{FrozenDictionary, TextBytes};
use ryo_table::table::schema::{ColumnNumber, Shape};
use ryo_table::table::types::{CellKind, CellWord, ColumnName, Count, ShapeColumn};

/// Builds a `Project` operator call over `step` keeping `columns`.
pub(crate) fn project_cols(step: usize, columns: &[&str]) -> OperatorCall {
    OperatorCall::Project(ProjectArguments {
        from: StepNumber::from(step),
        columns: columns
            .iter()
            .map(|name| ColumnName::from((*name).to_owned()))
            .collect(),
    })
}

/// Builds an `Antijoin` operator call subtracting `right` from `left` on matching `column`.
pub(crate) fn antijoin_on(left: usize, right: usize, column: &str) -> OperatorCall {
    OperatorCall::Antijoin(AntijoinArguments {
        left: StepNumber::from(left),
        right: StepNumber::from(right),
        left_on: vec![ColumnName::from(column.to_owned())],
        right_on: vec![ColumnName::from(column.to_owned())],
    })
}

/// Builds `col == text` expression.
pub(crate) fn col_eq_text(col: &str, literal: &str) -> PlanExpression {
    PlanExpression::Compare(RowComparison {
        comparator: Comparator::Equal,
        left: Box::new(PlanExpression::Column(ExpressionColumn {
            column: ColumnName::from(col.to_owned()),
            alias: SourceAlias::Unwritten,
        })),
        right: Box::new(PlanExpression::Literal(PlanConstant::Text(
            LiteralText::from(literal.to_owned()),
        ))),
    })
}

/// Builds `col != text` expression.
pub(crate) fn col_ne_text(col: &str, literal: &str) -> PlanExpression {
    PlanExpression::Compare(RowComparison {
        comparator: Comparator::NotEqual,
        left: Box::new(PlanExpression::Column(ExpressionColumn {
            column: ColumnName::from(col.to_owned()),
            alias: SourceAlias::Unwritten,
        })),
        right: Box::new(PlanExpression::Literal(PlanConstant::Text(
            LiteralText::from(literal.to_owned()),
        ))),
    })
}

/// Builds `matches(col, pattern)` expression.
pub(crate) fn col_matches(col: &str, pattern: &str) -> PlanExpression {
    PlanExpression::Call(FunctionCall {
        function: Function::Matches,
        arguments: vec![
            PlanExpression::Column(ExpressionColumn {
                column: ColumnName::from(col.to_owned()),
                alias: SourceAlias::Unwritten,
            }),
            PlanExpression::Literal(PlanConstant::Text(LiteralText::from(pattern.to_owned()))),
        ],
    })
}

/// Builds `left AND right` expression.
pub(crate) fn expr_and(left: PlanExpression, right: PlanExpression) -> PlanExpression {
    PlanExpression::And(ExpressionPair {
        left: Box::new(left),
        right: Box::new(right),
    })
}

/// Emit specification for [`split_planned_rule`].
#[derive(Clone, Copy)]
pub(crate) struct SplitEmit<'a> {
    /// Step ordinal emitted by the rule.
    pub(crate) step: usize,
    /// Emit subject label.
    pub(crate) subject: &'a str,
    /// Emit subject column ordinal.
    pub(crate) subject_col: u32,
    /// Emit key column names.
    pub(crate) key_cols: &'a [&'a str],
}

/// Builds a split cross-file `PlannedRule` carrying `crossing_steps` with `crossing_shape`.
pub(crate) fn split_planned_rule(
    rule: u32,
    steps: Vec<OperatorCall>,
    local_steps: &[usize],
    crossing_steps: &[usize],
    crossing_shape: &Shape,
    emit: SplitEmit<'_>,
) -> PlannedRule {
    let mut scopes = vec![StepScope::CrossFile; steps.len()];
    for &idx in local_steps {
        if let Some(slot) = scopes.get_mut(idx) {
            *slot = StepScope::PerFile;
        }
    }
    let width = Shape::as_ref(crossing_shape).len();
    let all_cols: Box<[ColumnNumber]> = (0..width)
        .map(|col_idx| ColumnNumber::from(u32::try_from(col_idx).unwrap_or(u32::MAX)))
        .collect();
    let crossing: Vec<Crossing> = crossing_steps
        .iter()
        .map(|&idx| Crossing {
            step: StepNumber::from(idx),
            columns: ColumnSet(all_cols.clone()),
            keys: Vec::new(),
            bound: CrossingBound::Reachable(NodeDemand::Column {
                step: StepNumber::from(idx),
                column: ColumnNumber::from(0_u32),
                keys: Vec::new(),
            }),
            subject: SubjectScope::AllRows,
            shape: crossing_shape.clone(),
        })
        .collect();
    PlannedRule {
        rule: RuleOrdinal::from(rule),
        steps,
        emit: RuleEmit::Written(PlanEmit {
            step: StepNumber::from(emit.step),
            subject: EmitSubject::from(emit.subject.to_owned()),
            key: emit
                .key_cols
                .iter()
                .map(|name| ColumnName::from((*name).to_owned()))
                .collect(),
            subject_column: ColumnNumber::from(emit.subject_col),
        }),
        cut: RuleCut::Split(Cut {
            steps: scopes.clone(),
            crossing,
            emit: StepScope::CrossFile,
        }),
        slice: RuleSlice::Unsliced,
        scopes,
    }
}

/// Builds a local rule joining `SyntaxChild` (`parent = r.id`) with `SyntaxTree` (`kind = "function"`),
/// then filtering the projected child `field = "name"` — verifying child-field filters never intersect
/// with parent-node kind domains.
pub(crate) fn build_parent_edge_child_field_rule() -> PlannedRule {
    let aliased = |alias: &str, name: &str| {
        PlanExpression::Column(ExpressionColumn {
            column: ColumnName::from(name.to_owned()),
            alias: SourceAlias::Written(AliasName::from(alias.to_owned())),
        })
    };
    let join_roles = OperatorCall::Select(SelectArguments {
        sources: vec![
            SelectSource {
                step: StepNumber::from(1_usize),
                alias: SourceAlias::Written(AliasName::from("l".to_owned())),
            },
            SelectSource {
                step: StepNumber::from(2_usize),
                alias: SourceAlias::Written(AliasName::from("r".to_owned())),
            },
        ],
        columns: SelectedColumns::Items(SharedItems::from(vec![
            SelectItem {
                name: ColumnName::from("parent".to_owned()),
                value: aliased("l", "parent"),
            },
            SelectItem {
                name: ColumnName::from("child".to_owned()),
                value: aliased("l", "child"),
            },
            SelectItem {
                name: ColumnName::from("field".to_owned()),
                value: aliased("l", "field"),
            },
            SelectItem {
                name: ColumnName::from("file".to_owned()),
                value: aliased("l", "file"),
            },
        ])),
        condition: RowCondition::Tested(
            PlanExpression::Compare(RowComparison {
                comparator: Comparator::Equal,
                left: Box::new(aliased("l", "parent")),
                right: Box::new(aliased("r", "id")),
            })
            .into(),
        ),
        probe: ProbeMark::Unmarked,
        count: CountMark::Unmarked,
    });
    let steps = vec![
        base(0_u32),
        base(1_u32),
        select_where(0_usize, col_glob_any("kind", "function")),
        join_roles,
        select_where(3_usize, col_glob_any("field", "name")),
    ];
    let scopes = vec![StepScope::PerFile; steps.len()];
    PlannedRule {
        rule: RuleOrdinal::from(0_u32),
        steps,
        emit: RuleEmit::Written(PlanEmit {
            step: StepNumber::from(4_usize),
            subject: EmitSubject::from("file".to_owned()),
            key: vec![ColumnName::from("child".to_owned())],
            subject_column: ColumnNumber::from(3_u32),
        }),
        cut: RuleCut::FileLocal,
        slice: RuleSlice::Unsliced,
        scopes,
    }
}

/// Builds a split rule over `Relation::Function` whose crossing 0 projects columns in reversed order
/// `["span", "file", "name", "id"]` with a `CrossingKey` on crossing output column 2 (`name`, raw col 1).
pub(crate) fn build_reordered_fact_keyed_split_rule() -> PlannedRule {
    let _raw_shape = program_builder::catalog_shape(Relation::Function);
    let reversed_shape = Shape::from(vec![
        ShapeColumn {
            name: ColumnName::from("span".to_owned()),
            kind: CellKind::Span,
        },
        ShapeColumn {
            name: ColumnName::from("file".to_owned()),
            kind: CellKind::File,
        },
        ShapeColumn {
            name: ColumnName::from("name".to_owned()),
            kind: CellKind::Symbol,
        },
        ShapeColumn {
            name: ColumnName::from("id".to_owned()),
            kind: CellKind::Node,
        },
    ]);
    let all_cols: Box<[ColumnNumber]> = (0_u32..4_u32).map(ColumnNumber::from).collect();
    let steps = vec![
        base(0_u32),
        project_cols(0_usize, &["span", "file", "name", "id"]),
        project_cols(1_usize, &["file", "span"]),
    ];
    let scopes = vec![StepScope::PerFile, StepScope::PerFile, StepScope::CrossFile];
    PlannedRule {
        rule: RuleOrdinal::from(0_u32),
        steps,
        emit: RuleEmit::Written(PlanEmit {
            step: StepNumber::from(2_usize),
            subject: EmitSubject::from("file".to_owned()),
            key: Vec::new(),
            subject_column: ColumnNumber::from(0_u32),
        }),
        cut: RuleCut::Split(Cut {
            steps: scopes.clone(),
            crossing: vec![Crossing {
                step: StepNumber::from(1_usize),
                columns: ColumnSet(all_cols),
                keys: vec![CrossingKey {
                    // Output col 2 is `name`, whose raw catalog column in `Relation::Function` is 1!
                    column: ColumnNumber::from(2_u32),
                    text: KeyBytes::from(TextBytes::from(b"target_fn".as_slice())),
                }],
                bound: CrossingBound::All,
                subject: SubjectScope::AllRows,
                shape: reversed_shape,
            }],
            emit: StepScope::CrossFile,
        }),
        slice: RuleSlice::Unsliced,
        scopes,
    }
}

/// Maps one step of a split rule to its `PlanInput` list on the cross-file side.
fn split_step_inputs<'p>(
    planned: &PlannedRule,
    cut: &Cut,
    relations: &[PlanRelation],
    step_idx: usize,
    call: &OperatorCall,
    logical: &mut LogicalProgram<'p>,
    declared_rels: &mut Vec<RelationInput>,
) -> Vec<PlanInput<'p>> {
    let operations = ryo_operators::prepare::concepts::logical_program::factory::new(Off);
    match call {
        OperatorCall::Base(rel_in) => {
            if let Some(cross_idx) = cut
                .crossing
                .iter()
                .position(|cross| usize::from(cross.step) == step_idx)
            {
                vec![PlanInput::Frontier(FrontierPlace {
                    rule: planned.rule,
                    input: InputNumber::from(cross_idx),
                })]
            } else {
                if !declared_rels.contains(rel_in) {
                    let rel = &relations[usize::try_from(u32::from(*rel_in)).unwrap_or(0)];
                    operations.input(logical, PlanInput::Relation(*rel_in), rel.shape.clone());
                    declared_rels.push(*rel_in);
                }
                vec![PlanInput::Relation(*rel_in)]
            }
        }
        OperatorCall::Project(args) => {
            let from_idx = usize::from(args.from);
            match cut
                .crossing
                .iter()
                .position(|cross| usize::from(cross.step) == from_idx)
            {
                Some(cross_idx) => vec![PlanInput::Frontier(FrontierPlace {
                    rule: planned.rule,
                    input: InputNumber::from(cross_idx),
                })],
                None => vec![PlanInput::Node(PlanNodeId::from(
                    u32::try_from(from_idx).unwrap_or(u32::MAX),
                ))],
            }
        }
        OperatorCall::Select(args) => args
            .sources
            .iter()
            .map(|src| {
                PlanInput::Node(PlanNodeId::from(
                    u32::try_from(usize::from(src.step)).unwrap_or(u32::MAX),
                ))
            })
            .collect(),
        OperatorCall::Antijoin(_)
        | OperatorCall::AsOf(_)
        | OperatorCall::Axis(_)
        | OperatorCall::Capture(_)
        | OperatorCall::Closure(_)
        | OperatorCall::Cycles(_)
        | OperatorCall::Difference(_)
        | OperatorCall::Extend(_)
        | OperatorCall::FitsRendered(_)
        | OperatorCall::Follow(_)
        | OperatorCall::GroupCount(_)
        | OperatorCall::GroupDigest(_)
        | OperatorCall::GroupMax(_)
        | OperatorCall::GroupMin(_)
        | OperatorCall::GroupOrdinal(_)
        | OperatorCall::Intersection(_)
        | OperatorCall::Order(_)
        | OperatorCall::OrderedDfs(_)
        | OperatorCall::OrderedMatch(_)
        | OperatorCall::Prefixes(_)
        | OperatorCall::Rank(_)
        | OperatorCall::RenderSyntax(_)
        | OperatorCall::Replace(_)
        | OperatorCall::Rows(_)
        | OperatorCall::SourceMatches(_)
        | OperatorCall::SpanBetween(_)
        | OperatorCall::SpanBounds(_)
        | OperatorCall::SubtreeClass(_)
        | OperatorCall::Union(_)
        | OperatorCall::Words(_)
        | OperatorCall::Worklist(_) => vec![PlanInput::Node(PlanNodeId::from(0_u32))],
    }
}

/// Prepares a single `RuleCut::Split` rule's cross-file `PreparedProgram` with `PlanInput::Frontier`s.
fn prepare_split_rule(
    planned: &PlannedRule,
    cut: &Cut,
    relations: &[PlanRelation],
    kind_words: &[CellWord],
    dict: &mut Dictionary,
) -> PreparedProgram {
    let operations = ryo_operators::prepare::concepts::logical_program::factory::new(Off);
    let mut logical = LogicalProgram::default();
    let mut declared_rels: Vec<RelationInput> = Vec::new();
    for (cross_idx, crossing) in cut.crossing.iter().enumerate() {
        operations.input(
            &mut logical,
            PlanInput::Frontier(FrontierPlace {
                rule: planned.rule,
                input: InputNumber::from(cross_idx),
            }),
            crossing.shape.clone(),
        );
    }
    let input_vecs: Vec<Vec<PlanInput<'_>>> = planned
        .steps
        .iter()
        .enumerate()
        .map(|(step_idx, call)| {
            split_step_inputs(
                planned,
                cut,
                relations,
                step_idx,
                call,
                &mut logical,
                &mut declared_rels,
            )
        })
        .collect();
    for (step_idx, call) in planned.steps.iter().enumerate() {
        let scope = planned
            .scopes
            .get(step_idx)
            .copied()
            .unwrap_or(StepScope::CrossFile);
        let _id = operations.node(
            &mut logical,
            LogicalNode {
                call,
                inputs: PlanInputList(input_vecs[step_idx].as_slice()),
                scope,
            },
        );
    }
    if let RuleEmit::Written(em) = &planned.emit {
        operations.emit(
            &mut logical,
            RuleOrdinal::from(0_u32),
            PlanNodeId::from(u32::try_from(usize::from(em.step)).unwrap_or(u32::MAX)),
            em.subject_column,
        );
    }
    program_builder::prepare_service()
        .prepare(&logical, kind_words, dict)
        .unwrap_or_else(|err| panic!("prepare split rule {:?} failed: {err}", planned.rule))
}

/// Compiles mixed local + split `rules` into real `Programs`.
pub(crate) fn build_mixed_programs(
    relations: &[PlanRelation],
    rules: &[PlannedRule],
    kind_names: &[&str],
) -> Programs {
    let dict_service = workers::dictionaries(Off);
    let mut dict = dict_service.layer(&FrozenDictionary::default());
    let absent = dict_service.reserve(&mut dict, TextBytes::from(&b""[..]));
    let kind_words = program_builder::intern_kind_words(&mut dict, kind_names);
    let plan = Plan {
        indices: rules
            .iter()
            .enumerate()
            .map(|(idx, item)| (item.rule, Count::from(idx)))
            .collect(),
        relations: relations.to_vec(),
        rules: rules.to_vec(),
        unplanned: Vec::new(),
    };
    let lower = program_builder::lower_service(Off);
    let prepare = program_builder::prepare_service();
    let mut entries = Vec::with_capacity(rules.len());
    for planned in rules {
        let (emit_scope, prepared) = match &planned.cut {
            RuleCut::Split(cut) => (
                cut.emit,
                prepare_split_rule(planned, cut, relations, &kind_words, &mut dict),
            ),
            RuleCut::FileLocal | RuleCut::ProjectOnly => {
                let scope = if matches!(planned.cut, RuleCut::ProjectOnly) {
                    StepScope::CrossFile
                } else {
                    StepScope::PerFile
                };
                let worker = [WorkerRule {
                    rule: planned.rule,
                    binding: BindingNumber(Count::from(0_usize)),
                    slice: BindingSlice::Ordinary,
                    given: Vec::new(),
                }];
                let logical = lower.logical(&plan, &worker);
                let inputs = LogicalInputs::from(&logical);
                let prep = prepare
                    .prepare(&lower.program(&inputs), &kind_words, &mut dict)
                    .unwrap_or_else(|err| panic!("prepare rule {:?} failed: {err}", planned.rule));
                (scope, prep)
            }
        };
        entries.push(program_builder::make_load_entry(
            planned.rule,
            prepared,
            relations,
            emit_scope,
        ));
    }
    let frozen = dict_service.freeze(dict);
    Programs::from(ProgramParts {
        symbols: frozen,
        absent,
        catalogs: vec![plan],
        rules: entries,
    })
}

/// Builds a file-local program joining `SyntaxTree.text` against hosted relation 0 column `entry`.
pub(crate) fn build_host_join_programs(host_shape: Shape, kind_names: &[&str]) -> Programs {
    let relations = [
        program_builder::catalog_plan_relation(Relation::SyntaxTree),
        PlanRelation {
            name: RelationName::from("host_entries".to_owned()),
            source: RelationSource::Hosted(HostedNumber::from(0_u32)),
            shape: host_shape,
        },
    ];
    let join_step = OperatorCall::Select(SelectArguments {
        sources: vec![
            SelectSource {
                step: StepNumber::from(0_usize),
                alias: SourceAlias::Written(AliasName::from("s".to_owned())),
            },
            SelectSource {
                step: StepNumber::from(1_usize),
                alias: SourceAlias::Written(AliasName::from("h".to_owned())),
            },
        ],
        columns: SelectedColumns::Items(SharedItems::from(vec![
            SelectItem {
                name: ColumnName::from("file".to_owned()),
                value: PlanExpression::Column(ExpressionColumn {
                    column: ColumnName::from("file".to_owned()),
                    alias: SourceAlias::Written(AliasName::from("s".to_owned())),
                }),
            },
            SelectItem {
                name: ColumnName::from("span".to_owned()),
                value: PlanExpression::Column(ExpressionColumn {
                    column: ColumnName::from("span".to_owned()),
                    alias: SourceAlias::Written(AliasName::from("s".to_owned())),
                }),
            },
            SelectItem {
                name: ColumnName::from("text".to_owned()),
                value: PlanExpression::Column(ExpressionColumn {
                    column: ColumnName::from("text".to_owned()),
                    alias: SourceAlias::Written(AliasName::from("s".to_owned())),
                }),
            },
        ])),
        condition: RowCondition::Tested(
            PlanExpression::Compare(RowComparison {
                comparator: Comparator::Equal,
                left: Box::new(PlanExpression::Column(ExpressionColumn {
                    column: ColumnName::from("text".to_owned()),
                    alias: SourceAlias::Written(AliasName::from("s".to_owned())),
                })),
                right: Box::new(PlanExpression::Column(ExpressionColumn {
                    column: ColumnName::from("entry".to_owned()),
                    alias: SourceAlias::Written(AliasName::from("h".to_owned())),
                })),
            })
            .into(),
        ),
        probe: ProbeMark::Unmarked,
        count: CountMark::Unmarked,
    });
    let rule = program_builder::local_planned_rule(
        0_u32,
        vec![base(0_u32), base(1_u32), join_step],
        2_usize,
        "file",
        0_u32,
        &["span"],
    );
    program_builder::build_programs(&relations, &[rule], kind_names)
}

/// Builds a split rule whose crossing 0 (`SyntaxTree`) is bounded by `KeyedBy` from step 1 (`text = "target_fn"`).
pub(crate) fn build_bounded_split_rule() -> PlannedRule {
    let tree_shape = program_builder::catalog_shape(Relation::SyntaxTree);
    let width = Shape::as_ref(&tree_shape).len();
    let all_cols: Box<[ColumnNumber]> = (0..width)
        .map(|col_idx| ColumnNumber::from(u32::try_from(col_idx).unwrap_or(u32::MAX)))
        .collect();
    let steps = vec![
        base(0_u32),
        select_where(0_usize, col_glob_any("text", "target_fn")),
        project_cols(0_usize, &["file", "span"]),
    ];
    let scopes = vec![StepScope::PerFile, StepScope::PerFile, StepScope::CrossFile];
    PlannedRule {
        rule: RuleOrdinal::from(0_u32),
        steps,
        emit: RuleEmit::Written(PlanEmit {
            step: StepNumber::from(2_usize),
            subject: EmitSubject::from("file".to_owned()),
            key: Vec::new(),
            subject_column: ColumnNumber::from(0_u32),
        }),
        cut: RuleCut::Split(Cut {
            steps: scopes.clone(),
            crossing: vec![
                Crossing {
                    step: StepNumber::from(0_usize),
                    columns: ColumnSet(all_cols.clone()),
                    keys: Vec::new(),
                    bound: CrossingBound::KeyedBy {
                        column: ColumnNumber::from(0_u32),
                        nodes: NodeDemand::Column {
                            step: StepNumber::from(1_usize),
                            column: ColumnNumber::from(0_u32),
                            keys: Vec::new(),
                        },
                    },
                    subject: SubjectScope::AllRows,
                    shape: tree_shape.clone(),
                },
                Crossing {
                    step: StepNumber::from(1_usize),
                    columns: ColumnSet(all_cols),
                    keys: Vec::new(),
                    bound: CrossingBound::All,
                    subject: SubjectScope::AllRows,
                    shape: tree_shape,
                },
            ],
            emit: StepScope::CrossFile,
        }),
        slice: RuleSlice::Unsliced,
        scopes,
    }
}
