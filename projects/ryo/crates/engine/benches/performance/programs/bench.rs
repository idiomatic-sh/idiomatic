//! engine's programs workload.
use crate::{corpus, screening};
use crate::{prepare, worker};
use instrumentation::Off;
use ryo_operators::compare::types::AliasName;
use ryo_operators::compare::types::Comparator;
use ryo_operators::compare::types::ExpressionColumn;
use ryo_operators::compare::types::Function;
use ryo_operators::compare::types::FunctionCall;
use ryo_operators::compare::types::LiteralText;
use ryo_operators::compare::types::PlanConstant;
use ryo_operators::compare::types::PlanExpression;
use ryo_operators::compare::types::RowComparison;
use ryo_operators::compare::types::SharedExpression;
use ryo_operators::compare::types::SourceAlias;
use ryo_operators::operands::types::CountMark;
use ryo_operators::operands::types::ProbeMark;
use ryo_operators::operands::types::RowCondition;
use ryo_operators::operands::types::SelectItem;
use ryo_operators::operands::types::SelectSource;
use ryo_operators::operands::types::SelectedColumns;
use ryo_operators::operands::types::SharedItems;
use ryo_operators::operator_catalog::types::OperatorCall;
use ryo_operators::operator_catalog::types::ProjectArguments;
use ryo_operators::operator_catalog::types::SelectArguments;
use ryo_operators::prepare::concepts::logical_program::interface::LogicalProgramServicePort as _;
use ryo_operators::prepare::interface::PrepareServicePort;
use ryo_operators::prepare::types::ColumnSet;
use ryo_operators::prepare::types::FrontierPlace;
use ryo_operators::prepare::types::InputNumber;
use ryo_operators::prepare::types::LogicalNode;
use ryo_operators::prepare::types::LogicalProgram;
use ryo_operators::prepare::types::PlanInput;
use ryo_operators::prepare::types::PlanInputList;
use ryo_operators::prepare::types::RuleOrdinal;
use ryo_operators::prepare::types::StepScope;
use ryo_operators::prepare::types::SubjectScope;
use ryo_operators::steps::types::PlanNodeId;
use ryo_operators::steps::types::RelationInput;
use ryo_operators::steps::types::StepNumber;
use ryo_plan::expansion::types::{EmitSubject, PlanEmit, PlanRelation, RelationSource, RuleEmit};
use ryo_plan::lower::interface::LowerServicePort;
use ryo_plan::lower::types::{
    BindingNumber, BindingSlice, LogicalInputs, Plan, PlannedRule, WorkerRule,
};
use ryo_plan::partition::types::{Crossing, CrossingBound, Cut, RuleCut, RuleSlice};
use ryo_programs::load::errors::RuleRefusal;
use ryo_programs::load::types::Admission;
use ryo_programs::load::types::AdmittedRule;
use ryo_programs::load::types::HostFiles;
use ryo_programs::load::types::HostSlicing;
use ryo_programs::load::types::InventoryNeed;
use ryo_programs::load::types::LayoutUse;
use ryo_programs::load::types::LoadEntry;
use ryo_programs::load::types::ProgramBase;
use ryo_programs::load::types::ProgramParts;
use ryo_programs::load::types::Programs;
use ryo_programs::load::types::RuleCoverage;
use ryo_relations::catalog::types::Relation;
use ryo_relations::description::types::RelationName;
use ryo_symbols::intern::interface::InternServicePort as _;
use ryo_symbols::intern::types::Dictionary;
use ryo_symbols::lookup::types::{FrozenDictionary, TextBytes};
use ryo_table::table::schema::ColumnNumber;
use ryo_table::table::types::{ColumnName, Count};

/// Builds a column expression with optional source alias.
fn col_expr(name: &str, alias: Option<&str>) -> PlanExpression {
    let source = alias.map_or(SourceAlias::Unwritten, |tag| {
        SourceAlias::Written(AliasName::from(tag.to_owned()))
    });
    PlanExpression::Column(ExpressionColumn {
        column: ColumnName::from(name.to_owned()),
        alias: source,
    })
}

/// Default benchmark [`Admission`] flags.
const fn bench_admission() -> Admission {
    Admission {
        file_cells: HostFiles::Unkeyed,
        sliced_host: HostSlicing::Unsliced,
        file_inventory: InventoryNeed::Unneeded,
        layout: LayoutUse::Unproved,
    }
}

/// Builds a pure identity-preserving `OperatorCall::Project` over step 0 (B4 Option A exact path).
fn single_project(cols: &[&str]) -> OperatorCall {
    OperatorCall::Project(ProjectArguments {
        from: StepNumber::from(0),
        columns: cols
            .iter()
            .map(|col| ColumnName::from((*col).to_owned()))
            .collect(),
    })
}

/// Builds a single-source `OperatorCall::Select` over step 0, testing the supplied name expression.
fn single_select(cols: &[&str], name: PlanExpression, word: &str) -> OperatorCall {
    let items: Vec<_> = cols
        .iter()
        .map(|col| SelectItem {
            name: ColumnName::from((*col).to_owned()),
            value: col_expr(col, None),
        })
        .collect();
    let condition = {
        let lit = PlanExpression::Literal(PlanConstant::Text(LiteralText::from(word.to_owned())));
        let call = FunctionCall {
            function: Function::GlobAny,
            arguments: vec![name, PlanExpression::List(vec![lit])],
        };
        RowCondition::Tested(SharedExpression::from(PlanExpression::Call(call)))
    };
    let src = SelectSource {
        step: StepNumber::from(0),
        alias: SourceAlias::Unwritten,
    };
    OperatorCall::Select(SelectArguments {
        sources: vec![src],
        columns: SelectedColumns::Items(SharedItems::from(items)),
        condition,
        probe: ProbeMark::Unmarked,
        count: CountMark::Unmarked,
    })
}

/// Builds the cross-file join `OperatorCall::Select` joining carried `token-link` and `workspace-member`.
fn split_join_call() -> OperatorCall {
    let item = |out: &str, src: &str| SelectItem {
        name: ColumnName::from(out.to_owned()),
        value: col_expr(src, Some("l")),
    };
    let cmp = RowComparison {
        comparator: Comparator::Equal,
        left: Box::new(col_expr("file", Some("l"))),
        right: Box::new(col_expr("package", Some("r"))),
    };
    OperatorCall::Select(SelectArguments {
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
            item("id", "source"),
            item("file", "file"),
            item("span", "span"),
        ])),
        condition: RowCondition::Tested(SharedExpression::from(PlanExpression::Compare(cmp))),
        probe: ProbeMark::Unmarked,
        count: CountMark::Unmarked,
    })
}

/// Builds the prepared [`LoadEntry`] for split Rule 2 over `token-link` frontier + `workspace-member`.
fn build_split_entry(
    prepare: &impl PrepareServicePort,
    dict: &mut Dictionary,
    base_l: &OperatorCall,
    base_w: &OperatorCall,
    join_call: &OperatorCall,
) -> LoadEntry {
    let front_in = PlanInput::Frontier(FrontierPlace {
        rule: RuleOrdinal::from(2),
        input: InputNumber::from(0),
    });
    let ws_in = PlanInput::Catalog {
        input: RelationInput::from(0),
        relation: Relation::WorkspaceMember,
        slot: Count::from(0),
    };
    let logical = ryo_operators::prepare::concepts::logical_program::factory::new(Off);
    let (front_arr, ws_arr, mut log) = ([front_in], [ws_in], LogicalProgram::default());
    logical.input(
        &mut log,
        front_in,
        corpus::relation_shape(Relation::TokenLink),
    );
    logical.input(
        &mut log,
        ws_in,
        corpus::relation_shape(Relation::WorkspaceMember),
    );
    let n0 = logical.node(
        &mut log,
        LogicalNode {
            call: base_l,
            inputs: PlanInputList(&front_arr),
            scope: StepScope::PerFile,
        },
    );
    let n1 = logical.node(
        &mut log,
        LogicalNode {
            call: base_w,
            inputs: PlanInputList(&ws_arr),
            scope: StepScope::CrossFile,
        },
    );
    assert_ne!(n0, n1, "distinct logical nodes must receive distinct ids");
    let join_in = [front_in, PlanInput::Node(n1)];
    let n2 = logical.node(
        &mut log,
        LogicalNode {
            call: join_call,
            inputs: PlanInputList(&join_in),
            scope: StepScope::CrossFile,
        },
    );
    logical.emit(&mut log, RuleOrdinal::from(2), n2, ColumnNumber::from(1));
    let ws_name = RelationName::from("workspace-member".to_owned());
    let cov = RuleCoverage {
        emit: StepScope::CrossFile,
        frontiers: Box::from([StepNumber::from(0)]),
        reads: Box::from([ws_name.clone()]),
        negative_file: Box::new([]),
        negative_project: Box::new([]),
    };
    LoadEntry {
        rule: RuleOrdinal::from(2),
        result: Ok(AdmittedRule {
            plan: prepare.prepare(&log, &[], dict).unwrap_or_default(),
            bases: Box::from([ProgramBase {
                name: ws_name,
                input: RelationInput::from(0),
                node: n1,
            }]),
            hosted: Box::new([]),
            admission: bench_admission(),
            coverage: vec![(BindingSlice::Ordinary, cov)],
        }),
    }
}

/// Builds split Rule 2 `(PlannedRule, LoadEntry)`.
fn build_split_rule(
    prepare: &impl PrepareServicePort,
    dict: &mut Dictionary,
) -> (PlannedRule, LoadEntry) {
    let (base_l, base_w, join_call) = (
        OperatorCall::Base(RelationInput::from(2)),
        OperatorCall::Base(RelationInput::from(0)),
        split_join_call(),
    );
    let scopes = vec![
        StepScope::PerFile,
        StepScope::CrossFile,
        StepScope::CrossFile,
    ];
    let cross = Crossing {
        step: StepNumber::from(0),
        columns: ColumnSet(Box::new([0_u32, 1, 2, 3, 4].map(ColumnNumber::from))),
        keys: Vec::new(),
        bound: CrossingBound::All,
        subject: SubjectScope::AllRows,
        shape: corpus::relation_shape(Relation::TokenLink),
    };
    let emit = PlanEmit {
        step: StepNumber::from(2),
        subject: EmitSubject::from("file".to_owned()),
        key: vec![ColumnName::from("file".to_owned())],
        subject_column: ColumnNumber::from(1),
    };
    let entry = build_split_entry(prepare, dict, &base_l, &base_w, &join_call);
    let planned = PlannedRule {
        rule: RuleOrdinal::from(2),
        steps: vec![base_l, base_w, join_call],
        emit: RuleEmit::Written(emit),
        cut: RuleCut::Split(Cut {
            steps: scopes.clone(),
            crossing: vec![cross],
            emit: StepScope::CrossFile,
        }),
        slice: RuleSlice::Unsliced,
        scopes,
    };
    (planned, entry)
}

/// Lowers and admits one file-local rule from `plan`.
fn admit_local_rule(
    lower: &impl LowerServicePort,
    prepare: &impl PrepareServicePort,
    plan: &Plan,
    dict: &mut Dictionary,
    ord: u32,
    base: &str,
) -> LoadEntry {
    let worker = WorkerRule {
        rule: RuleOrdinal::from(ord),
        given: Vec::new(),
        binding: BindingNumber(Count::from(0)),
        slice: BindingSlice::Ordinary,
    };
    let rel_name = RelationName::from(base.to_owned());
    let cov = RuleCoverage {
        emit: StepScope::PerFile,
        frontiers: Box::new([]),
        reads: Box::from([rel_name.clone()]),
        negative_file: Box::new([]),
        negative_project: Box::new([]),
    };
    let logical = lower.logical(plan, &[worker]);
    let inputs = LogicalInputs::from(&logical);
    let prepared = prepare
        .prepare(&lower.program(&inputs), &[], dict)
        .map_err(RuleRefusal::Operator);
    LoadEntry {
        rule: RuleOrdinal::from(ord),
        result: prepared.map(|compiled| AdmittedRule {
            plan: compiled,
            bases: Box::from([ProgramBase {
                name: rel_name,
                input: RelationInput::from(0),
                node: PlanNodeId::from(0),
            }]),
            hosted: Box::new([]),
            admission: bench_admission(),
            coverage: vec![(BindingSlice::Ordinary, cov)],
        }),
    }
}

/// Builds a 3-rule `Programs`: Rule 0 (`function` pure `Project` certifying Option A `ExactCandidate`),
/// Rule 1 (`function` literal-filtering `Select` with guarded exact provenance), and Rule 2 (split
/// `token-link` joined with `workspace-member`).
pub(crate) fn build_engine_programs(present_word: &str) -> Programs {
    programs_with_filter(present_word, col_expr("name", None))
}

/// A derived string expression must execute the local rule instead of certifying a literal input.
pub(crate) fn build_folded_programs(present_word: &str) -> Programs {
    programs_with_filter(
        &present_word.to_ascii_lowercase(),
        PlanExpression::Call(FunctionCall {
            function: Function::Lower,
            arguments: vec![col_expr("name", None)],
        }),
    )
}

/// Bind the local projection, filtered projection and split join together.
fn programs_with_filter(present_word: &str, filter_name: PlanExpression) -> Programs {
    let lower = screening::build_lower();
    let prepare = prepare::preparation(worker::dictionaries(Off), Off);
    let dict_service = worker::dictionaries(Off);
    let mut dict = dict_service.layer(&FrozenDictionary::default());
    let absent = dict_service.reserve(&mut dict, TextBytes::from(b"".as_slice()));
    let (split_rule, split_entry) = build_split_rule(&prepare, &mut dict);
    let mk_local = |ord: u32, rel_in: u32, op: OperatorCall, subj: &str| PlannedRule {
        rule: RuleOrdinal::from(ord),
        steps: vec![OperatorCall::Base(RelationInput::from(rel_in)), op],
        emit: RuleEmit::Written(PlanEmit {
            step: StepNumber::from(1),
            subject: EmitSubject::from(subj.to_owned()),
            key: vec![ColumnName::from("span".to_owned())],
            subject_column: ColumnNumber::from(0),
        }),
        cut: RuleCut::FileLocal,
        slice: RuleSlice::Unsliced,
        scopes: vec![StepScope::PerFile, StepScope::PerFile],
    };
    let mk_rel = |name: &str, rel: Relation| PlanRelation {
        name: RelationName::from(name.to_owned()),
        source: RelationSource::Catalog(rel),
        shape: corpus::relation_shape(rel),
    };
    let plan = Plan {
        relations: vec![
            mk_rel("workspace-member", Relation::WorkspaceMember),
            mk_rel("function", Relation::Function),
            mk_rel("token-link", Relation::TokenLink),
        ],
        rules: vec![
            mk_local(0, 1, single_project(&["id", "file", "span"]), "id"),
            mk_local(
                1,
                1,
                single_select(&["id", "file", "span"], filter_name, present_word),
                "id",
            ),
            split_rule,
        ],
        unplanned: Vec::new(),
        indices: (0_u32..3)
            .map(|ord| {
                (
                    RuleOrdinal::from(ord),
                    Count::from(usize::try_from(ord).unwrap_or(0)),
                )
            })
            .collect(),
    };
    let entries = vec![
        admit_local_rule(&lower, &prepare, &plan, &mut dict, 0, "function"),
        admit_local_rule(&lower, &prepare, &plan, &mut dict, 1, "function"),
        split_entry,
    ];
    Programs::from(ProgramParts {
        symbols: dict_service.freeze(dict),
        absent,
        catalogs: vec![plan],
        rules: entries,
    })
}

/// Prepare a file-keyed module identity rule for the project slice replay.
pub(crate) fn identity_program() -> Programs {
    let rule = RuleOrdinal::from(0);
    let plan = Plan {
        relations: vec![PlanRelation {
            name: RelationName::from("module-identity".to_owned()),
            source: RelationSource::Catalog(Relation::ModuleIdentity),
            shape: corpus::relation_shape(Relation::ModuleIdentity),
        }],
        rules: vec![PlannedRule {
            rule,
            steps: vec![OperatorCall::Base(RelationInput::from(0_u32))],
            emit: RuleEmit::Written(PlanEmit {
                step: StepNumber::from(0),
                subject: EmitSubject::from("file".to_owned()),
                key: vec![ColumnName::from("file".to_owned())],
                subject_column: ColumnNumber::from(0),
            }),
            cut: RuleCut::FileLocal,
            slice: RuleSlice::Unsliced,
            scopes: vec![StepScope::PerFile],
        }],
        unplanned: Vec::new(),
        indices: [(rule, Count::from(0_usize))].into_iter().collect(),
    };
    let words = worker::dictionaries(Off);
    let mut dict = words.layer(&FrozenDictionary::default());
    let absent = words.reserve(&mut dict, TextBytes::from(b"".as_slice()));
    let entry = admit_local_rule(
        &screening::build_lower(),
        &prepare::preparation(worker::dictionaries(Off), Off),
        &plan,
        &mut dict,
        0,
        "module-identity",
    );
    Programs::from(ProgramParts {
        symbols: words.freeze(dict),
        absent,
        catalogs: vec![plan],
        rules: vec![entry],
    })
}
