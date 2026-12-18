//! Prepare a file predicate with a provider that refuses any attempted fill.
use crate::run_factory;
use crate::tables::Store;
use instrumentation::Off;
use ryo_operators::compare::types::{
    Comparator, ExpressionColumn, PlanConstant, PlanExpression, RowComparison, SourceAlias,
};
use ryo_operators::frame_owner::interface::FrameOwnerServicePort as _;
use ryo_operators::operands::types::{
    CountMark, ProbeMark, RowCondition, SelectSource, SelectedColumns,
};
use ryo_operators::operator_catalog::types::{OperatorCall, SelectArguments};
use ryo_operators::prepare::types::PlanInput;
use ryo_operators::scalar_selection;
use ryo_operators::stop_file::interface::StopFileServicePort as _;
use ryo_operators::stops::types::StopAnswer;
use ryo_relations::catalog::types::Relation;
use ryo_table::table::schema::Shape;
use ryo_table::table::types::{CellKind, ShapeColumn};

/// Probe a single-file catalog relation before or after the file stream closes.
pub(crate) fn new(path: &str) -> impl FnMut(bool) -> StopAnswer + use<> {
    let tree = run_factory::empty_tree();
    let stops = ryo_operators::stops::factory::new(
        ryo_operators::stops::concepts::decision::factory::new(
            run_factory::evaluation(scalar_selection::factory::new(Off), &Off),
            ryo_operators::stops::concepts::sets::factory::new(Off),
            Off,
        ),
        run_factory::prefix(Off, &tree),
        &Off,
    );
    let mut buffers = ryo_operators::frame_owner::factory::new(
        Store::<false>::default(),
        Off,
        ryo_operators::write_policy::factory::new,
    );
    let predicate = PlanExpression::Compare(RowComparison {
        comparator: Comparator::Equal,
        left: Box::new(PlanExpression::Column(ExpressionColumn {
            alias: SourceAlias::Unwritten,
            column: "file".to_owned().into(),
        })),
        right: Box::new(PlanExpression::Literal(PlanConstant::Text(
            path.to_owned().into(),
        ))),
    });
    let select = OperatorCall::Select(SelectArguments {
        sources: vec![SelectSource {
            alias: SourceAlias::Unwritten,
            step: 0.into(),
        }],
        columns: SelectedColumns::All,
        condition: RowCondition::Tested(predicate.into()),
        count: CountMark::Unmarked,
        probe: ProbeMark::Unmarked,
    });
    let source = PlanInput::Catalog {
        input: 0.into(),
        relation: Relation::SyntaxTree,
        slot: 0.into(),
    };
    let shape = Shape::from(vec![ShapeColumn {
        name: "file".to_owned().into(),
        kind: CellKind::File,
    }]);
    let mut work = run_factory::restore(
        tree,
        crate::kernel_fixture::symbols(Off),
        &select,
        [source],
        &[shape],
        Vec::new(),
        Off,
    )
    .expect("prepare file predicate");
    work.input.fail_next_fill = true;
    move |closed| {
        work.input.closed = closed;
        let decision =
            crate::file_loans::new(&stops, buffers.lend(), &work.input, &mut work.context)
                .stopped(&work.plan, work.node);
        assert!(work.input.fail_next_fill);
        decision
    }
}
