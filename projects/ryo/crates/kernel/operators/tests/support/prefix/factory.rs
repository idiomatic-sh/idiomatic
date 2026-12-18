//! Compile one kind filter and rescan the same file with reusable buffers.
use crate::run_factory;
use crate::run_factory::{Context, Inputs};
use crate::tables::{Store, TestTable};
use instrumentation::Off;
use ryo_operators as ops;
use ryo_operators::file_run::interface::FileSessionServicePort as _;
use ryo_operators::prefix::interface::PrefixSelectionServicePort as _;
use ryo_operators::prefix::interface::PrefixServicePort as _;
use ryo_operators::prefix_pass::interface::PrefixPassServicePort as _;
use ryo_operators::prepare::concepts::logical_program::interface::LogicalProgramServicePort as _;
use ryo_operators::prepare::types::LogicalProgram;
use ryo_operators::run::interface::RunServicePort as _;
use ryo_operators::scalar_bindings::interface::ScalarBindingsServicePort as _;
use ryo_operators::worker_frame::interface::WorkerFrameServicePort as _;
use ryo_operators::{
    compare::types::Comparator, compare::types::ExpressionColumn, compare::types::PlanConstant,
    compare::types::PlanExpression, compare::types::RowComparison, compare::types::SourceAlias,
    operands::types::CountMark, operands::types::ProbeMark, operands::types::RowCondition,
    operands::types::SelectedColumns, operator_catalog::types::OperatorCall,
    operator_catalog::types::SelectArguments, prepare::interface::PrepareServicePort as _,
    prepare::types::LogicalNode, prepare::types::PlanInput, prepare::types::PlanInputList,
    prepare::types::PreparedProgram, prepare::types::StepScope, prepare::types::TreeForm,
    prepare::types::TreeInput, run::types::NativeExtent, run::types::PrefixPassInput,
    steps::types::PlanNodeId,
};
use ryo_relations::catalog::types::Relation;
use ryo_symbols::intern::interface::InternServicePort;
use ryo_symbols::lookup::types::FrozenDictionary;
use ryo_table::table::schema::Shape;
use ryo_table::table::types::{CellKind, Count, ShapeColumn};
use ryo_tree::tree_events::interface::TreeEventsServicePort as _;
use ryo_tree::tree_read::interface::TreeReadServicePort as _;
use ryo_tree::tree_read::types::Presence;
use std::collections::BTreeMap;

fn select() -> OperatorCall {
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
    OperatorCall::Select(SelectArguments {
        sources: vec![ops::operands::types::SelectSource {
            step: 0.into(),
            alias: SourceAlias::Unwritten,
        }],
        columns: SelectedColumns::All,
        condition: RowCondition::Tested(condition.into()),
        count: CountMark::Unmarked,
        probe: ProbeMark::Unmarked,
    })
}

fn program<Words>(context: &mut Context<Words>, kinds: &TestTable) -> (PreparedProgram, PlanNodeId)
where
    Words: InternServicePort,
{
    let columns = [0.into(), 1.into(), 2.into(), 3.into(), 4.into()];
    let source = PlanInput::Tree(TreeInput {
        relation: 0.into(),
        catalog: Relation::SyntaxTree,
        slot: 0.into(),
        form: TreeForm::Elements,
        columns: &columns,
    });
    let shape = Shape::from(
        [
            ("id", CellKind::Node),
            ("kind", CellKind::Symbol),
            ("text", CellKind::Symbol),
            ("file", CellKind::File),
            ("span", CellKind::Span),
        ]
        .map(|(name, kind)| ShapeColumn {
            name: name.to_owned().into(),
            kind,
        })
        .to_vec(),
    );
    let builder = ryo_operators::prepare::concepts::logical_program::factory::new(Off);
    let mut logical = LogicalProgram::default();
    builder.input(&mut logical, source, shape);
    let base = OperatorCall::Base(0.into());
    let first = [source];
    let root = builder.node(
        &mut logical,
        LogicalNode {
            call: &base,
            inputs: PlanInputList(&first),
            scope: StepScope::PerFile,
        },
    );
    let filter = select();
    let second = [PlanInput::Node(root)];
    let node = builder.node(
        &mut logical,
        LogicalNode {
            call: &filter,
            inputs: PlanInputList(&second),
            scope: StepScope::PerFile,
        },
    );
    builder.emit(&mut logical, 0.into(), node, 0.into());
    let words = context.dictionaries.clone();
    let plan = run_factory::planner(
        run_factory::kernels(words.clone(), Off),
        words.clone(),
        run_factory::relation_catalog(Off),
        run_factory::prefix_compiler(words, Off),
        Off,
    )
    .prepare(&logical, kinds.vocabulary_words(), &mut context.dictionary)
    .expect("valid element query");
    (plan, node)
}
/// Prepare the two-node kind selection and its matching vocabulary.
pub(crate) fn kind_filter() -> (
    Context<impl InternServicePort>,
    TestTable,
    PreparedProgram,
    PlanNodeId,
) {
    let words = crate::kernel_fixture::symbols(Off);
    let mut dictionary = words.layer(&FrozenDictionary::default());
    let kinds = TestTable::vocabulary(["root", "ident", "number"].map(|name| {
        u64::from(u32::from(
            words.intern(&mut dictionary, name.as_bytes().into()),
        ))
        .into()
    }));
    let mut context = Context {
        dictionaries: words,
        rendered: BTreeMap::new(),
        dictionary,
        bytes: b"x".to_vec(),
    };
    let (plan, node) = program(&mut context, &kinds);
    (context, kinds, plan, node)
}

/// Scan a file whose only token is either an identifier or a number.
pub(crate) fn scan(kind: u16) -> impl FnMut() -> (Count, Presence) {
    let (mut context, kinds, plan, node) = kind_filter();
    let mut tree = run_factory::empty_tree();
    let writer = tree.writer(2.into());
    writer.enter_node(0.into(), 0.into(), 0.into());
    writer.token(kind.into(), 0.into(), 0.into(), 1.into());
    writer.leave_node(1.into());
    let _root = writer.finished();
    let prefix = run_factory::prefix(Off, &tree);
    let kernels = run_factory::kernels(context.dictionaries.clone(), Off);
    let selection = kernels.selected_functions().clone();
    let mut worker = ops::run::factory::new(
        ops::run_driver::factory::new(
            kernels,
            ryo_operators::stops::factory::new(
                ryo_operators::stops::concepts::decision::factory::new(
                    run_factory::evaluation(selection, &Off),
                    ryo_operators::stops::concepts::sets::factory::new(Off),
                    Off,
                ),
                prefix,
                &Off,
            ),
            ops::run::concepts::node_publication::factory::new(
                Off,
                ops::run::concepts::worker_recipe::factory::new(
                    Off,
                    ops::run::concepts::writers::factory::new(Off),
                ),
            ),
            ops::fact_selection::factory::new(Off, ryo_operators::write_policy::factory::new),
            Off,
        ),
        ops::frame_owner::factory::new(
            Store::<false>::default(),
            Off,
            ryo_operators::write_policy::factory::new,
        ),
        ops::file_run::factory::new,
    );
    let mut inputs = Inputs::<_, false> {
        tables: Vec::new(),
        hosted: Vec::new(),
        closed: false,
        file: 7.into(),
        fail_next_fill: false,
        tree,
        grammar_kinds: kinds,
        grammar_fields: TestTable::vocabulary([]),
        text_policy: vec![ops::run::types::TextCarriage::Omitted; 3],
        extent: NativeExtent::Own,
    };
    move || {
        worker.clear_file_memo();
        let mut active_selection = worker.selection()(|_| NativeExtent::Own);
        active_selection.activate_nodes(&plan, &[node]);
        active_selection.execute_active_pass(
            &plan,
            &PrefixPassInput {
                tree: inputs.tree.as_ref(),
                source: context.bytes.as_slice().into(),
                kind_words: inputs.grammar_kinds.vocabulary_words(),
                field_words: &[],
                text_kinds: &inputs.text_policy,
            },
        );
        (
            worker.prefix().compiled_matcher_count(&plan),
            worker.file()(&mut inputs, &mut context).is_known_empty(&plan, node),
        )
    }
}
