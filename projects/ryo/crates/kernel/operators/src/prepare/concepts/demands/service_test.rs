//! Verify physical provider demand collection across rules.
use super::interface::DemandsServicePort;
use crate::compare::types::{
    Comparator, ExpressionColumn, ExpressionPair, Function, PlanConstant, PlanExpression,
    RowComparison, SourceAlias,
};
use crate::operands::types::{CountMark, ProbeMark, RowCondition, SelectSource, SelectedColumns};
use crate::operator_catalog::types::SelectArguments;
use crate::operator_catalog::types::{OperatorCall, UnionArguments};
use crate::prepare::concepts::logical_program::interface::LogicalProgramServicePort as _;
use crate::prepare::types::LogicalProgram;
use crate::prepare::types::{AdmissionFaults, Gate, InputSet, StepScope, StepTest, StepTests};
use crate::prepare::types::{PreparedProgram, Producer};
use crate::prepare::types_test as prepared;
use crate::run::service_test::Calls;
use crate::{operator_catalog::errors::OperatorFault, operator_catalog::types::OperatorName};
use instrumentation::Off;
use instrumentation::recording::Recorder;
use rustc_hash::FxHashMap;
use ryo_symbols::intern::interface::InternServicePort as _;
use ryo_symbols::intern::types::Dictionary;
use ryo_symbols::lookup::types::{FrozenDictionary, TextBytes, TextId};
use ryo_table::table::schema::Shape;
use ryo_table::table::types::{CellKind, ShapeColumn};

#[test]
fn collects_empty_demands_for_empty_program() {
    let logical = LogicalProgram::default();
    let mut prepared = PreparedProgram::default();
    let faults = AdmissionFaults::default();
    let recorder = Recorder::default();
    let observation = super::factory::new(crate::kernel_fixture::symbols(Off), recorder.clone());
    observation
        .collect_demands(&mut prepared, &logical, &faults)
        .expect("empty program collects");
    let snapshot = recorder.snapshot().unwrap();
    let entry = &snapshot.threads[&std::thread::current().id()].points["ryo_operators::prepare::concepts::demands::service::collect_demands"];
    assert_eq!(entry.calls, 1);
    assert!(prepared.as_ref().demands.is_empty());
}

fn test_select_fixture() -> (Shape, SelectArguments) {
    let shape = Shape::from(vec![
        ShapeColumn {
            name: String::from("kind").into(),
            kind: CellKind::Symbol,
        },
        ShapeColumn {
            name: String::from("text").into(),
            kind: CellKind::Symbol,
        },
        ShapeColumn {
            name: String::from("field").into(),
            kind: CellKind::Symbol,
        },
    ]);
    let select = SelectArguments {
        sources: vec![SelectSource {
            step: 0.into(),
            alias: SourceAlias::Unwritten,
        }],
        columns: SelectedColumns::All,
        condition: RowCondition::Every,
        probe: ProbeMark::Unmarked,
        count: CountMark::Unmarked,
    };
    (shape, select)
}

#[test]
fn extracts_wildcard_free_equal_and_in_tests() {
    let words = crate::kernel_fixture::symbols(Off);
    let binder = crate::prepare::concepts::demands::factory::new(words, Off);

    let (shape, select) = test_select_fixture();
    let col = |name: &str| {
        PlanExpression::Column(ExpressionColumn {
            column: name.to_owned().into(),
            alias: SourceAlias::Unwritten,
        })
    };
    let lit = |text: &str| PlanExpression::Literal(PlanConstant::Text(text.to_owned().into()));
    let eq = |left: PlanExpression, right: PlanExpression| {
        PlanExpression::Compare(RowComparison {
            comparator: Comparator::Equal,
            left: Box::new(left),
            right: Box::new(right),
        })
    };
    let in_list = |name: &str, items: &[&str]| {
        PlanExpression::In(ExpressionPair {
            left: Box::new(col(name)),
            right: Box::new(PlanExpression::List(
                items.iter().map(|text| lit(text)).collect(),
            )),
        })
    };
    let mut symbols = crate::kernel_fixture::symbols(Off).layer(&FrozenDictionary::default());
    let expr = PlanExpression::And(ExpressionPair {
        left: Box::new(PlanExpression::And(ExpressionPair {
            left: Box::new(eq(col("kind"), lit("function_definition"))),
            right: Box::new(in_list("field", &["name", "body"])),
        })),
        right: Box::new(PlanExpression::Or(ExpressionPair {
            left: Box::new(eq(lit("foo"), col("text"))),
            right: Box::new(eq(col("text"), lit("bar"))),
        })),
    });
    let mut out = StepTests::default();
    binder.tests(&select, &[&shape], &expr, &mut symbols, &mut out);
    assert_eq!(out.0.len(), 3);
    assert_eq!(out.0[0].function, Function::GlobAny);
    assert_eq!(out.0[0].column, 0.into());
    assert_eq!(
        out.0[0]
            .literals
            .iter()
            .map(|id| <&[u8]>::from(TextBytes::from(&symbols[*id])))
            .collect::<Vec<_>>(),
        vec![b"function_definition".as_slice()]
    );
    assert_eq!(out.0[1].function, Function::GlobAny);
    assert_eq!(out.0[1].column, 2.into());
    assert_eq!(
        out.0[1]
            .literals
            .iter()
            .map(|id| <&[u8]>::from(TextBytes::from(&symbols[*id])))
            .collect::<Vec<_>>(),
        vec![b"name".as_slice(), b"body".as_slice()]
    );
    assert_eq!(out.0[2].function, Function::GlobAny);
    assert_eq!(out.0[2].column, 1.into());
    assert_eq!(
        out.0[2]
            .literals
            .iter()
            .map(|id| <&[u8]>::from(TextBytes::from(&symbols[*id])))
            .collect::<Vec<_>>(),
        vec![b"foo".as_slice(), b"bar".as_slice()]
    );
}

#[test]
fn skips_wildcard_literals_in_equal_and_in() {
    let words = crate::kernel_fixture::symbols(Off);
    let binder = crate::prepare::concepts::demands::factory::new(words, Off);

    let (shape, select) = test_select_fixture();
    let col = |name: &str| {
        PlanExpression::Column(ExpressionColumn {
            column: name.to_owned().into(),
            alias: SourceAlias::Unwritten,
        })
    };
    let lit = |text: &str| PlanExpression::Literal(PlanConstant::Text(text.to_owned().into()));
    let eq = |left: PlanExpression, right: PlanExpression| {
        PlanExpression::Compare(RowComparison {
            comparator: Comparator::Equal,
            left: Box::new(left),
            right: Box::new(right),
        })
    };
    let in_list = |name: &str, items: &[&str]| {
        PlanExpression::In(ExpressionPair {
            left: Box::new(col(name)),
            right: Box::new(PlanExpression::List(
                items.iter().map(|text| lit(text)).collect(),
            )),
        })
    };
    let mut symbols = crate::kernel_fixture::symbols(Off).layer(&FrozenDictionary::default());
    for wildcard in ["a*b", "a?b", "a[0]", "a]b", "{a,b}", "a\\b"] {
        let mut rejected = StepTests::default();
        binder.tests(
            &select,
            &[&shape],
            &eq(col("text"), lit(wildcard)),
            &mut symbols,
            &mut rejected,
        );
        assert!(rejected.0.is_empty(), "wildcard {wildcard} must not emit");
        binder.tests(
            &select,
            &[&shape],
            &in_list("text", &["plain", wildcard]),
            &mut symbols,
            &mut rejected,
        );
        assert!(
            rejected.0.is_empty(),
            "In list containing {wildcard} must not emit"
        );
    }
}

#[test]
fn collect_demands_rejects_missing_graph_inputs_and_retains_admission_faults() {
    let kit = Recorder::default();
    let planner = super::factory::new(crate::kernel_fixture::symbols(Off), kit.clone());
    let mut work = crate::test_operations::workload(OperatorName::Words, 2, Off).unwrap();
    let builder = crate::prepare::concepts::logical_program::factory::new(Off);
    let mut logical = LogicalProgram::default();
    let missing = u32::MAX.into();
    builder.emit(&mut logical, 0.into(), work.node, 0.into());
    let faults = AdmissionFaults::default();
    assert_eq!(
        planner.collect_demands(&mut PreparedProgram::default(), &logical, &faults),
        Err(OperatorFault::MissingInput)
    );
    let refused = AdmissionFaults(FxHashMap::from_iter([(
        work.node,
        OperatorFault::ShapeMismatch,
    )]));
    planner
        .collect_demands(&mut work.plan, &logical, &refused)
        .unwrap();
    assert_eq!(work.plan.as_ref().refused.len(), 1);
    assert_eq!(
        work.plan.as_ref().refused[0].fault,
        OperatorFault::ShapeMismatch
    );
    assert!(work.plan.as_ref().demands.is_empty());
    prepared::edit_graph(&mut work.plan).nodes[0].producers[0] = Producer::Node(missing);
    assert_eq!(
        planner.collect_demands(&mut work.plan, &logical, &faults),
        Err(OperatorFault::MissingInput)
    );
    prepared::edit_graph(&mut work.plan).nodes[0].producers[0] = Producer::Relation(0.into());
    prepared::edit_graph(&mut work.plan).nodes[0]
        .sources
        .clear();
    assert_eq!(
        planner.collect_demands(&mut work.plan, &logical, &faults),
        Err(OperatorFault::MissingInput)
    );
    prepared::edit_graph(&mut work.plan).nodes[0]
        .source_shapes
        .clear();
    assert_eq!(
        planner.collect_demands(&mut work.plan, &logical, &faults),
        Err(OperatorFault::MissingInput)
    );
    let snapshot = kit
        .snapshot()
        .expect("all demand collection attempts closed");
    let points = &snapshot.threads[&std::thread::current().id()].points;
    let measured = &points["ryo_operators::prepare::concepts::demands::service::collect_demands"];
    assert_eq!(measured.calls, 5);
    assert_eq!(measured.outcomes["Failed"], 4);
    assert_eq!(measured.outcomes["Succeeded"], 1);
}

#[test]
fn demanded_inputs_and_tests_follow_the_declared_operation() {
    let words = crate::kernel_fixture::symbols(Off);
    let mut reference = words.layer(&FrozenDictionary::default());
    let first = words.intern(&mut reference, b"ident".as_slice().into());
    let mut fresh = words.layer(&FrozenDictionary::default());
    check(
        &super::factory::new(words.clone(), Off),
        &mut fresh,
        first,
        None,
    );

    let mut seeded = words.layer(&FrozenDictionary::default());
    let prior = words.intern(&mut seeded, b"unrelated".as_slice().into());
    let ident = words.intern(&mut seeded, b"ident".as_slice().into());
    assert_ne!(prior, ident);
    assert_ne!(first, ident);
    let kit = Recorder::default();
    check(
        &super::factory::new(words, kit.clone()),
        &mut seeded,
        ident,
        Some(prior),
    );
    assert_eq!(
        kit,
        Calls(
            "ryo_operators::prepare::concepts::demands::service::collect_demands",
            2
        )
    );
}

fn check(
    service: &impl DemandsServicePort,
    dictionary: &mut Dictionary,
    literal: TextId,
    prior: Option<TextId>,
) {
    let mut graph = PreparedProgram::default();
    let mut program = LogicalProgram::default();
    let faults = AdmissionFaults::default();
    assert_eq!(
        service.collect_demands(&mut graph, &program, &faults),
        Ok(())
    );
    let builder = crate::prepare::concepts::logical_program::factory::new(Off);
    builder.emit(&mut program, 0.into(), 0.into(), 0.into());
    assert_eq!(
        service.collect_demands(&mut graph, &program, &faults),
        Err(OperatorFault::MissingInput)
    );

    let (shape, select) = test_select_fixture();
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
    let earlier = prior.map(|word| StepTest {
        input: 0.into(),
        column: 1.into(),
        function: Function::StartsWith,
        literals: Box::new([word]),
    });
    let mut available = StepTests(earlier.iter().cloned().collect());
    let appended = StepTest {
        input: 0.into(),
        column: 0.into(),
        function: Function::GlobAny,
        literals: Box::new([literal]),
    };
    let expected = StepTests(match earlier {
        Some(first) => vec![first, appended],
        None => vec![appended],
    });
    let mut tests = StepTests::default();
    // The same comparison cannot screen rows until its source shape is known.
    service.tests(&select, &[], &condition, dictionary, &mut tests);
    assert_eq!(tests.0.len(), 0);
    // Appending a second test must preserve the earlier predicate.
    assert_ne!(available, expected);
    service.tests(&select, &[&shape], &condition, dictionary, &mut available);
    assert_eq!(available, expected);
    let actual = available.0.last().expect("appended test").literals[0];
    assert_eq!(
        <&[u8]>::from(TextBytes::from(&dictionary[actual])),
        b"ident"
    );

    let base = OperatorCall::Base(0.into());
    let union = OperatorCall::Union(UnionArguments {
        left: 0.into(),
        right: 1.into(),
        extra: Vec::new(),
    });
    let required = Gate::AllOf(InputSet(Box::new([0.into()])));
    let alternatives = Gate::AnyOf(InputSet(Box::new([0.into(), 1.into()])));
    assert_eq!(
        service
            .describe(&base, &[&shape], &shape, StepScope::PerFile, dictionary)
            .gate,
        required
    );
    assert_eq!(
        service
            .describe(
                &union,
                &[&shape, &shape],
                &shape,
                StepScope::PerFile,
                dictionary
            )
            .gate,
        alternatives
    );
}
