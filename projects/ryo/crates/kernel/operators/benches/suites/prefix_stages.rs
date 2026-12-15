//! Compile a structural query over the captured edge tree, observing which stages succeed.
use super::{
    operator_catalog::{self, PrefixInput},
    prefix,
};
use crate::{
    builder,
    fixtures::{self, Oracle, Services},
    tables::{Store, TestTable},
};
use ryo_operators::{
    compare::types::{Comparator, PlanConstant, PlanNumber, SourceAlias},
    kernel_prepare::interface::KernelPrepareServicePort,
    operands::types::{
        CountMark, Direction, ExistsMark, ExtendedValue, ProbeMark, RowCondition, SelectSource,
        SelectedColumns,
    },
    operator_catalog::{
        errors::OperatorFault,
        types::{
            AntijoinArguments, AxisArguments, ExtendArguments, OperatorCall, SelectArguments,
            UnionArguments,
        },
    },
    prepare::{concepts::logical_program::interface::LogicalProgramServicePort, types::PlanInput},
    run::{interface::RunServicePort, types::NodeTable},
};
use ryo_replay::{
    Capture, ComponentKit, OperationId, OracleChecks, Preparation, RecordingKit, ReplayCase,
    ReplayError,
};
use ryo_symbols::intern::interface::InternServicePort;
use ryo_tree::tree_read::interface::TreeReadServicePort;

#[path = "prefix_stages/observed.rs"]
mod observed;

/// The captured edge is retained only if its child has a block parent.
fn require_parent() -> OperatorCall {
    let edge = SourceAlias::Written("e".to_owned().into());
    let axis = SourceAlias::Written("a".to_owned().into());
    let condition = fixtures::cmp_expr(
        Comparator::Equal,
        fixtures::col_expr(edge.clone(), "id"),
        fixtures::col_expr(axis.clone(), "id"),
    );
    OperatorCall::Select(SelectArguments {
        sources: vec![
            SelectSource {
                step: 0.into(),
                alias: edge.clone(),
            },
            SelectSource {
                step: 1.into(),
                alias: axis,
            },
        ],
        columns: SelectedColumns::Items(
            vec![
                fixtures::select_item(edge.clone(), "id", "id"),
                fixtures::select_item(edge, "field", "field"),
            ]
            .into(),
        ),
        condition: RowCondition::Tested(condition.into()),
        count: CountMark::Unmarked,
        probe: ProbeMark::Probed(1.into()),
    })
}

/// Fixed output used to check that the unary stage retains numeric literals.
fn marker() -> ExtendArguments {
    ExtendArguments {
        from: 0.into(),
        values: vec![ExtendedValue {
            name: "marker".to_owned().into(),
            value: PlanConstant::Number(PlanNumber::Whole(7_i64.into())),
        }],
    }
}

/// The edge capture starts with elements, edges, identifiers and the filtered join.
/// Block and wrapper IDs cannot remove the surviving identifier.
pub(super) fn extend_edge(steps: &mut Vec<(OperatorCall, Vec<PlanInput<'_>>)>) {
    let node = |i: u32| PlanInput::Node(i.into());
    let anti = || {
        OperatorCall::Antijoin(AntijoinArguments {
            left: 0.into(),
            right: 1.into(),
            left_on: vec!["id".to_owned().into()],
            right_on: vec!["id".to_owned().into()],
        })
    };
    for kind in ["block", "wrapper"] {
        steps.push((operator_catalog::prefix_call(kind, None), vec![node(0)]));
    }
    steps.push((
        OperatorCall::Axis(AxisArguments {
            from: 0.into(),
            relation: 1.into(),
            domain: 2.into(),
            direction: Direction::Parent,
            exists: ExistsMark::Unmarked,
        }),
        vec![node(2), node(1), node(4)],
    ));
    steps.push((
        OperatorCall::Select(SelectArguments {
            sources: vec![SelectSource {
                step: 0.into(),
                alias: SourceAlias::Unwritten,
            }],
            columns: SelectedColumns::All,
            condition: RowCondition::Every,
            count: CountMark::Unmarked,
            probe: ProbeMark::Unmarked,
        }),
        vec![node(3)],
    ));
    steps.push((OperatorCall::Extend(marker()), vec![node(7)]));
    steps.push((
        OperatorCall::Union(UnionArguments {
            left: 0.into(),
            right: 1.into(),
            extra: Vec::new(),
        }),
        vec![node(4), node(5)],
    ));
    steps.push((anti(), vec![node(8), node(4)]));
    steps.push((anti(), vec![node(10), node(9)]));
    steps.push((require_parent(), vec![node(11), node(6)]));
}

/// Observe one compilation without adding counters to the historical timings.
pub(crate) struct StagesReplay;
impl<
    Bind: FnOnce(ComponentKit, &Tree, Words) -> Services<K, D, G>,
    K: KernelPrepareServicePort + 'static,
    G: LogicalProgramServicePort + 'static,
    D: RunServicePort<Store> + 'static,
    Tree: TreeReadServicePort,
    Words: InternServicePort,
> ReplayCase<RecordingKit, (RecordingKit, Words, (Tree, Bind))> for StagesReplay
{
    const OPERATION: OperationId = OperationId::new("prepare.structural-prefix");
    type Prepared = (
        PrefixInput,
        ComponentKit,
        Words,
        Option<(Tree, Services<K, D, G>)>,
    );
    type Expected = Oracle;
    type Output<'a> = (
        Result<NodeTable<TestTable>, OperatorFault>,
        observed::Counts,
    );
    fn prepare(
        capture: &Capture,
        (kit, words, (mut file, bind)): (RecordingKit, Words, (Tree, Bind)),
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        let (input, expected) = prefix::prefix_fixture(
            capture,
            <Self as ReplayCase<RecordingKit, (RecordingKit, Words, (Tree, Bind))>>::OPERATION,
        )?;
        input.populate(&mut file);
        let kit =
            kit.at_point("ryo_operators::prepare::concepts::prefix::service::compile_program");
        let services = bind(kit.clone(), &file, words.clone());
        Ok(Preparation {
            prepared: (input, kit, words, Some((file, services))),
            expected,
        })
    }
    fn run((input, kit, words, slot): &mut Self::Prepared) -> Self::Output<'_> {
        let counts = observed::Counts::default();
        let result = (|| {
            let file = slot.take().ok_or(OperatorFault::NotRun)?;
            let compiler = observed::compiler(kit.clone(), words.clone(), &counts);
            let mut work =
                prefix::compile_with(file, words.clone(), input, kit.clone(), compiler, true)?;
            prefix::activate_prefix(&mut work);
            builder::execute(&mut work)
        })();
        (result, counts)
    }
    fn verify<'a>(expected: &Oracle, (actual, counts): Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        counts.verify(checks);
        fixtures::verify(expected, actual, checks);
    }
}
