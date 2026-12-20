//! The source planning control uses three nodes per rule and compares 100 with 400 rules.
#![cfg(test)]
use crate::prepare::concepts::logical_program::interface::LogicalProgramServicePort as _;
use crate::prepare::types::LogicalProgram;
use crate::prepare::types::PreparedOverview;
use crate::prepare::types::RuleDemands;
use crate::{
    compare::types::Comparator, compare::types::ExpressionColumn, compare::types::PlanExpression,
    compare::types::RowComparison, compare::types::SourceAlias, operands::types::CountMark,
    operands::types::ProbeMark, operands::types::RowCondition, operands::types::SelectSource,
    operands::types::SelectedColumns, operator_catalog::types::OperatorCall,
    operator_catalog::types::SelectArguments, prepare::interface::PrepareServicePort as _,
    prepare::types::LogicalNode, prepare::types::PlanInput, prepare::types::PlanInputList,
    prepare::types::StepScope, test_worker,
};
use instrumentation::Off;
use ryo_replay::Elapsed;
use ryo_symbols::intern::interface::InternServicePort as _;
use ryo_symbols::lookup::types::FrozenDictionary;
use ryo_table::table::schema::Shape;
use ryo_table::table::types::{CellKind, ShapeColumn};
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

fn trial(rules: u32, repetitions: usize) -> Elapsed {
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
    let builder = crate::prepare::concepts::logical_program::factory::new(Off);
    let mut logical = LogicalProgram::default();
    builder.input(&mut logical, source, shape);
    for (index, chunk) in inputs.as_chunks::<3>().0.iter().enumerate() {
        let nodes = [&simple, &simple, &join]
            .into_iter()
            .zip(chunk)
            .map(|(call, sources)| {
                builder.node(
                    &mut logical,
                    LogicalNode {
                        call,
                        inputs: PlanInputList(sources),
                        scope: StepScope::PerFile,
                    },
                )
            });
        let output = nodes.last().unwrap();
        builder.emit(
            &mut logical,
            u32::try_from(index).unwrap().into(),
            output,
            0.into(),
        );
    }
    let mut words = crate::kernel_fixture::symbols(Off).layer(&FrozenDictionary::default());
    let prepare = crate::run_factory::planner(
        test_worker::kernels(crate::kernel_fixture::symbols(Off), Off),
        crate::kernel_fixture::symbols(Off),
        crate::run_factory::relation_catalog(Off),
        crate::run_factory::prefix_compiler(crate::kernel_fixture::symbols(Off), Off),
        Off,
    );
    let mut sum = Elapsed {
        wall: Duration::ZERO,
        cpu: Duration::ZERO,
    };
    for _ in 0..repetitions {
        let measurement =
            ryo_replay::sample(|| prepare.prepare(&logical, &[], &mut words).unwrap());
        let plan = measurement.output;
        assert_eq!(
            plan.as_ref().nodes.len(),
            usize::try_from(rules * 3).unwrap()
        );
        assert!(PreparedOverview::from(&plan).refused.is_empty());
        assert_eq!(RuleDemands::from((&plan, (rules - 1).into())).0.len(), 1);
        sum.wall += measurement.elapsed.wall;
        sum.cpu += measurement.elapsed.cpu;
    }
    sum
}

fn within_limit(four_small: Duration, large: Duration) -> bool {
    // Keep the original strict 8x limit per preparation without rounding.
    large.as_nanos() * 4 < four_small.as_nanos() * 8
}

#[test]
fn rejects_growth_at_or_above_eight_times_the_per_plan_cost() {
    let four = Duration::from_nanos(40);
    assert!(within_limit(four, Duration::from_nanos(79)));
    assert!(!within_limit(four, Duration::from_nanos(80)));
    assert!(!within_limit(four, Duration::from_nanos(81)));
    assert!(within_limit(
        Duration::from_nanos(41),
        Duration::from_nanos(81)
    ));
}

#[test]
fn succeeds() {
    // Compare equal amounts of work under similar scheduling pressure.
    // Accumulate preparation only, excluding plan destruction and checks.
    // Scale repetitions so each trial spans well above coarse OS thread-CPU
    // timer quanta (such as Windows's 15.625 ms GetThreadTimes tick).
    let mut scale = 1_usize;
    while scale < 256 && trial(100, 4 * scale).cpu < Duration::from_millis(160) {
        scale *= 2;
    }
    let mut best = [Elapsed {
        wall: Duration::MAX,
        cpu: Duration::MAX,
    }; 2];
    for round in 0_u8..3 {
        let pair = if round == 1 {
            let big = trial(400, scale);
            [trial(100, 4 * scale), big]
        } else {
            [trial(100, 4 * scale), trial(400, scale)]
        };
        for (minimum, measured) in best.iter_mut().zip(pair) {
            minimum.wall = minimum.wall.min(measured.wall);
            minimum.cpu = minimum.cpu.min(measured.cpu);
        }
    }
    let [four, one] = best;
    let scale_u128 = u128::try_from(scale).expect("scale fits u128");
    writeln!(
        std::io::stderr().lock(),
        "planning 100-/400-rule minimum of three (ns, scale={scale}): {} / {} (thread CPU {} / {})",
        four.wall.as_nanos() / (4 * scale_u128),
        one.wall.as_nanos() / scale_u128,
        four.cpu.as_nanos() / (4 * scale_u128),
        one.cpu.as_nanos() / scale_u128
    )
    .expect("write planning prices");
    crate::cases::check(
        "crates/ryo/crates/operators/src/domain/physical_plan/service_test/growth_test.rs",
        "planning_four_hundred_rules_grows_linearly",
        &true,
        &(within_limit(four.wall, one.wall) && within_limit(four.cpu, one.cpu)),
    );
}
