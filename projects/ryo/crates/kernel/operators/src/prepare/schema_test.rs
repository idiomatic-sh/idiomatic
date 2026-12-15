//! Source-bound prechecks cannot turn a disjunction across two columns into a rejection.
use crate::prepare::concepts::demands::interface::DemandsServicePort as _;
use crate::{
    compare::types::ExpressionColumn, compare::types::ExpressionPair, compare::types::Function,
    compare::types::FunctionCall, compare::types::PlanConstant, compare::types::PlanExpression,
    compare::types::SourceAlias, operands::types::CountMark, operands::types::ProbeMark,
    operands::types::RowCondition, operands::types::SelectSource, operands::types::SelectedColumns,
    operator_catalog::interface::OperatorCatalogServicePort as _,
    operator_catalog::types::AntijoinArguments, operator_catalog::types::OperatorCall,
    operator_catalog::types::OperatorItems, operator_catalog::types::ProjectArguments,
    operator_catalog::types::SelectArguments, operator_catalog::types::UnionArguments,
    prepare::service::PrepareService, prepare::types::ColumnOrigin, prepare::types::Gate,
    prepare::types::StepScope,
};
use instrumentation::Off;
use ryo_symbols::intern::interface::InternServicePort as _;
use ryo_symbols::lookup::types::{FrozenDictionary, TextBytes};
use ryo_table::table::schema::Shape;
use ryo_table::table::types::{CellKind, ShapeColumn};

fn glob(column: &str, pattern: &str) -> PlanExpression {
    PlanExpression::Call(FunctionCall {
        function: Function::GlobAny,
        arguments: vec![
            PlanExpression::Column(ExpressionColumn {
                column: column.to_owned().into(),
                alias: SourceAlias::Unwritten,
            }),
            PlanExpression::Literal(PlanConstant::Text(pattern.to_owned().into())),
        ],
    })
}
#[test]
fn same_column_glob_disjunction_retains_the_original_literals() {
    let dictionaries = ryo_symbols::factory::new(Off);
    let binder = PrepareService::new(
        crate::test_worker::kernels(dictionaries.clone(), Off),
        dictionaries.clone(),
        crate::builder::relation_catalog(Off),
        crate::builder::prefix_compiler(dictionaries, Off),
        Off,
    );
    let shape = Shape::from(
        ["file", "name"]
            .map(|name| ShapeColumn {
                name: name.to_owned().into(),
                kind: CellKind::Symbol,
            })
            .to_vec(),
    );
    for (rhs, pattern, expected) in [
        ("file", "*.pyi".to_owned(), true),
        ("name", "*.pyi".to_owned(), false),
        ("file", "x".repeat(16 * 1024), false),
    ] {
        let select = OperatorCall::Select(SelectArguments {
            sources: vec![SelectSource {
                alias: SourceAlias::Unwritten,
                step: 0.into(),
            }],
            columns: SelectedColumns::All,
            condition: RowCondition::Tested(
                PlanExpression::Or(ExpressionPair {
                    left: Box::new(glob("file", "*.py")),
                    right: Box::new(glob(rhs, &pattern)),
                })
                .into(),
            ),
            probe: ProbeMark::Unmarked,
            count: CountMark::Unmarked,
        });
        let mut symbols = ryo_symbols::factory::new(Off).layer(&FrozenDictionary::default());
        let summary = binder.describe(&select, &[&shape], &shape, StepScope::PerFile, &mut symbols);
        if expected {
            let [test] = &*summary.tests else {
                panic!("expected one scoped disjunction")
            };
            assert_eq!(usize::from(test.input), 0);
            assert_eq!(u32::from(test.column), 0);
            assert_eq!(test.function, Function::GlobAny);
            let reads = test
                .literals
                .iter()
                .map(|id| <&[u8]>::from(TextBytes::from(&symbols[*id])))
                .collect::<Vec<_>>();
            assert_eq!(reads, [b"*.py".as_slice(), b"*.pyi".as_slice()]);
        } else {
            assert!(summary.tests.is_empty());
        }
    }
}

#[test]
fn projection_and_exclusion_keep_only_proven_column_origins() {
    let dictionaries = ryo_symbols::factory::new(Off);
    let binder = PrepareService::new(
        crate::test_worker::kernels(dictionaries.clone(), Off),
        dictionaries.clone(),
        crate::builder::relation_catalog(Off),
        crate::builder::prefix_compiler(dictionaries, Off),
        Off,
    );
    let shape = Shape::from(
        ["first", "second"]
            .map(|name| ShapeColumn {
                name: name.to_owned().into(),
                kind: CellKind::Number,
            })
            .to_vec(),
    );
    let catalog = crate::operator_catalog::factory::new(OperatorItems, Off);
    let mut words = ryo_symbols::factory::new(Off).layer(&FrozenDictionary::default());
    let project = OperatorCall::Project(ProjectArguments {
        from: 0.into(),
        columns: vec!["second".to_owned().into(), "first".to_owned().into()],
    });
    let output = catalog.shape(&project, &[&shape]).unwrap();
    let fact = binder.describe(&project, &[&shape], &output, StepScope::PerFile, &mut words);
    assert!(
        matches!(&*fact.columns,[ColumnOrigin::Input{input,column},ColumnOrigin::Input{input:next,column:last}] if usize::from(*input)==0 && u32::from(*column)==1 && usize::from(*next)==0 && u32::from(*last)==0)
    );
    let inter = OperatorCall::Antijoin(AntijoinArguments {
        left: 0.into(),
        right: 1.into(),
        left_on: vec![],
        right_on: vec![],
    });
    let exclusion = binder.describe(
        &inter,
        &[&shape, &shape],
        &shape,
        StepScope::PerFile,
        &mut words,
    );
    assert!(
        matches!(exclusion.gate,Gate::AllOf(required) if required.0.iter().map(|input|usize::from(*input)).eq([0]))
    );
    let union = OperatorCall::Union(UnionArguments {
        left: 0.into(),
        right: 1.into(),
        extra: Vec::new(),
    });
    let union = binder.describe(
        &union,
        &[&shape, &shape],
        &shape,
        StepScope::PerFile,
        &mut words,
    );
    assert!(
        union
            .columns
            .iter()
            .all(|column| matches!(column, ColumnOrigin::Made))
    );
    assert!(
        matches!(union.gate,Gate::AnyOf(required) if required.0.iter().map(|input|usize::from(*input)).eq([0,1]))
    );
}
