//! The source planning control uses three nodes per rule and compares 100 with 400 rules.
#![cfg(test)]
use crate::{
    Comparator, CountMark, ExpressionColumn, LogicalNode, OperatorCall, PlanExpression, PlanInput,
    PlanInputList, Prepare as _, ProbeMark, RowComparison, RowCondition, SelectArguments,
    SelectSource, SelectedColumns, SourceAlias, StepScope, prepare::service, test_worker,
};
use instrumentation::Off;
use ryo_table::{CellKind, Shape, ShapeColumn};
use std::io::Write as _;
use std::time::Duration;

fn select(aliases: &[&str], condition: RowCondition, probe: ProbeMark) -> OperatorCall {
    OperatorCall::Select(SelectArguments {
        sources: aliases
            .iter()
            .enumerate()
            .map(|(index, alias)| SelectSource {
                alias: if alias.is_empty() {
                    SourceAlias::Unwritten
                } else {
                    SourceAlias::Written((*alias).to_owned().into())
                },
                step: index.into(),
            })
            .collect(),
        condition,
        count: CountMark::Unmarked,
        columns: SelectedColumns::All,
        probe,
    })
}

fn fastest(rules: u32) -> Duration {
    let simple = select(&[""], RowCondition::Every, ProbeMark::Unmarked);
    let key = |alias: &str| {
        Box::new(PlanExpression::Column(ExpressionColumn {
            alias: SourceAlias::Written(alias.to_owned().into()),
            column: "id".to_owned().into(),
        }))
    };
    let join = select(
        &["left", "right"],
        RowCondition::Tested(
            PlanExpression::Compare(RowComparison {
                comparator: Comparator::Equal,
                left: key("left"),
                right: key("right"),
            })
            .into(),
        ),
        ProbeMark::Probed(1.into()),
    );
    let source = PlanInput::Relation(0.into());
    let shape = Shape::from(vec![ShapeColumn {
        name: "id".to_owned().into(),
        kind: CellKind::Node,
    }]);
    let inputs = (0..rules)
        .flat_map(|rule| {
            let first = rule * 3;
            [
                vec![source],
                vec![PlanInput::Node(first.into())],
                vec![
                    PlanInput::Node((first + 1).into()),
                    PlanInput::Node(first.into()),
                ],
            ]
        })
        .collect::<Vec<_>>();
    let mut logical = service::logical_program();
    service::input(&mut logical, source, shape);
    for (index, chunk) in inputs.as_chunks::<3>().0.iter().enumerate() {
        let nodes = [&simple, &simple, &join]
            .into_iter()
            .zip(chunk)
            .map(|(call, sources)| {
                service::node(
                    &mut logical,
                    LogicalNode {
                        call,
                        inputs: PlanInputList(sources),
                        scope: StepScope::PerFile,
                    },
                )
            });
        let output = nodes.last().unwrap();
        service::emit(
            &mut logical,
            u32::try_from(index).unwrap().into(),
            output,
            0.into(),
        );
    }
    let mut words = ryo_symbols::intern::service::layer(&ryo_symbols::FrozenDictionary::default());
    let prepare = service::PrepareService::new(test_worker::kernels(Off), Off);
    let mut best = Duration::MAX;
    for _sample in 0_i32..3_i32 {
        let measurement =
            ryo_replay::sample(|| prepare.prepare(&logical, &[], &mut words).unwrap());
        let plan = measurement.output;
        assert_eq!(
            plan.as_ref().nodes.len(),
            usize::try_from(rules * 3).unwrap()
        );
        assert!(service::refused(&plan).is_empty());
        assert_eq!(service::rule_demands(&plan, (rules - 1).into()).len(), 1);
        best = best.min(measurement.elapsed.wall);
    }
    best
}

#[test]
fn succeeds() {
    let small = fastest(100);
    let large = fastest(400);
    writeln!(
        std::io::stderr().lock(),
        "original 100-/400-rule minimum of three (ns): {} / {}",
        small.as_nanos(),
        large.as_nanos()
    )
    .expect("write planning prices");
    crate::cases::check(
        "crates/ryo/crates/operators/src/domain/physical_plan/service_test/growth_test.rs",
        "planning_four_hundred_rules_grows_linearly",
        &true,
        &(large < small.saturating_mul(8)),
    );
}
